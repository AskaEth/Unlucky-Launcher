//! 并发/吞吐实测（M584）：**固定总量 + 每连接限速**的夹具，量「吞吐 vs 并发」，给默认值定依据。
//!
//! # 令牌在哪一层
//!
//! ```text
//! 层            值（出厂）                     来源
//! ------------  -----------------------------  ------------------------------------------
//! 调度器        16 个文件在飞                  presenter/host/install.rs 的 `CONCURRENCY`
//!                                              （CLI 与 addon 装载器同为 16，各自一份常量）
//! 引擎许可      `DEFAULT_MAX_CONCURRENCY`       download/config.rs 的同名常量（1..=64）
//!               （出厂 16）                    → `DownloadEngine::new` 建 `Semaphore`
//! 分块连接      4 条/文件（仅 ≥8 MiB 的        download/chunked.rs 的 `DEFAULT_CONNECTIONS`
//!               JavaRuntime / ModFile）        / `DEFAULT_MIN_SIZE`
//! ```
//!
//! 许可拿在**一个文件**上：`DownloadEngine::download` 里只 `acquire` 一次，**跨全部候选源与
//! 重试都占着这一张**（`engine.rs:193`），活到函数返回才还。分块路径的 4 条连接在**同一张许可
//! 之内**，所以 `Semaphore` 只数文件、不数 socket——这也是「最坏 socket ≈ 许可 × 4」成立的前提。
//! 调度器 16 先排队、许可 16 后放行：**两边同时到顶**（M584 之前出厂 8，许可先撞墙，安装路径
//! 最多 8 个文件在飞，`buffer_unordered(16)` 的另外 8 个一直等 `acquire()`）。
//!
//! **单文件不在本文件的判据里**（用户 2026-11-29 裁决：并发只针对多文件，单文件不介入）。
//! 分块连接数 / 分块阈值 / 「大文件单连接」都是**刻意的产品取舍**，不是待办：别拿这张曲线
//! 去给它们定值，也别把「22 MB 还是单连接」当 bug 改。
//!
//! # 三条用例各钉什么（M584 r1 收窄）
//!
//! * **结构（硬判据）** `the_gate_hands_out_sixteen_file_permits_at_once`：服务端装一道栅栏，
//!   16 个连接要**同时在飞**才一起放行正文；只数到齐、**不量时间**，与盘速/负载无关。许可被
//!   写死成 8 时它凑不齐 16 —— 每个等待者 15s 后各自超时（请求 500）⇒ 用例红。
//! * **比例（唯一一条）** `throughput_scales_with_concurrency_on_a_paced_source`：8 → 16 的
//!   网络段 ≥1.5×。这是任务书唯一要求的吞吐下界；其余档位只打印。16→32 **不再断言**——M584 r1
//!   实测 0.75–1.3×（32 路 fsync 互相争），它本就不成立。
//! * **报告（不断言）** `small_files_report_the_per_file_floor`：打印 128×8 KiB 批次在 4/8/16/32
//!   下的墙钟。它是**测量报告**（说明小文件卡在每文件本地成本），墙钟与地板都会随机器/负载变，
//!   拿它当门禁就是 M569 那类假红。
//!
//! # 为什么不拿墙钟当主判据（M584 r1 的教训）
//!
//! 「网络段 = 墙钟 − 文件数 × 每文件本地成本」这个扣减假设「本地成本与并发无关」。真实路径里
//! 同卷 fsync 在 32 路并发时互相争、cache 还会硬链接/拷贝，地板在高并发那一段**系统性低估**；
//! 反过来地板被同进程里别的用例抬高时网络段会饱和到 0，比例断言就**空过**。所以判据的主梁是
//! 上面那道栅栏（结构性），墙钟比例只剩 8→16 一条（实测 2.4–2.85×，余量大）。
//!
//! 档位可用 `ULL_NETCONC_LEVELS=4,8,16,32` 覆盖（逐档单独跑、逐档取退出码与耗时时用）；
//! 不是全量四档时只打印曲线、不判跨档比例。「峰值连接」列在 `write_paced` 尾睡修掉之后（r1）
//! ≈ 真实并发，但仍当近似值看。
//!
//! # 抽得住什么 / 抽不住什么
//!
//! * **抽得住**：引擎真的按 `max_concurrency` 同时放行 N 个文件（栅栏）；8 → 16 总吞吐明显上升。
//!   变异证明：把 `DEFAULT_MAX_CONCURRENCY` 改回 8 ⇒ 栅栏凑不齐 16、用例红（与盘速无关）。
//! * **抽不住**：真实镜像的「按 IP 限速 / 按连接数惩罚」、真实 1000M 线路的运营商整形、TLS
//!   握手与 CDN 边缘距离，以及**用户机器上的盘**——本地地板是本机数字，快盘上小文件曲线的形状
//!   会不一样。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::stream::{self, StreamExt};
use unlucky_core::download::backoff::BackoffPolicy;
use unlucky_core::download::cache::ContentCache;
use unlucky_core::download::chunked::ChunkedConfig;
use unlucky_core::download::config::{EngineConfig, DEFAULT_MAX_CONCURRENCY};
use unlucky_core::download::engine::DownloadEngine;
use unlucky_core::download::health::HealthRegistry;
use unlucky_core::download::mirrors::MirrorTable;
use unlucky_core::download::region::RegionProfile;
use unlucky_core::download::types::{DownloadOutcome, DownloadRequest, ResourceKind};

use super::support::{temp_dir, MockResponse, MockServer};

/// 产品承诺：安装路径要能**同时**放行 16 个文件（调度器的 `CONCURRENCY`）。
///
/// 这里是字面量而不是读常量：断言的对象就是「出厂值至少够 16」，读常量会让「把常量改小」这件事
/// 自动通过。引擎的许可数仍来自 [`DEFAULT_MAX_CONCURRENCY`]，所以两者不一致时栅栏凑不齐。
const EXPECTED_FILE_PERMITS: usize = 16;

/// 一档实测结果。
struct Sample {
    concurrency: usize,
    files: usize,
    bytes: u64,
    elapsed: Duration,
    /// 服务端看到的峰值在飞连接数（近似，见文件头）。
    peak: usize,
    hits: usize,
    avg_download: Duration,
    /// 走过服务端栅栏的连接数（没开栅栏时恒为 0）。
    gate_passed: usize,
}

impl Sample {
    fn total_mib_per_s(&self) -> f64 {
        self.bytes as f64 / self.elapsed.as_secs_f64() / 1024.0 / 1024.0
    }

    /// 扣掉「文件数 × 每文件本地成本」之后的网络段（负数按 0 算）。只用于打印与那一条比例判据。
    fn network(&self, per_file: Duration) -> Duration {
        self.elapsed
            .saturating_sub(per_file.saturating_mul(u32::try_from(self.files).unwrap_or(u32::MAX)))
    }
}

fn levels() -> Vec<usize> {
    let Ok(text) = std::env::var("ULL_NETCONC_LEVELS") else {
        return vec![4, 8, 16, 32];
    };
    text.split(',')
        .filter_map(|part| part.trim().parse().ok())
        .collect()
}

/// 本机「每文件本地成本」：下载路径上每次都要做的 `create_dir_all` + 写元数据 + `sync_all`
/// + `rename`（与 `atomic.rs` 的 `prepare` / `write_atomic` / `commit` 同形）。
///
/// 取 16 个样本的平均值。它只用于**从墙钟里减掉本地地板**（打印与那一条比例判据），不是被测对象。
fn disk_floor() -> Duration {
    const SAMPLES: u32 = 16;
    let dir = temp_dir("netconc-disk-floor");
    let started = Instant::now();
    for index in 0..SAMPLES {
        let target = dir.join(format!("d{index:02}")).join("f.bin");
        std::fs::create_dir_all(target.parent().expect("父目录")).expect("建目录");
        let tmp = target.with_extension("tmp");
        {
            use std::io::Write;
            let mut file = std::fs::File::create(&tmp).expect("建文件");
            file.write_all(b"{\"resume\":true}").expect("写");
            file.flush().expect("flush");
            file.sync_all().expect("sync");
        }
        std::fs::rename(&tmp, &target).expect("改名");
    }
    let per_file = started.elapsed() / SAMPLES;
    std::fs::remove_dir_all(&dir).ok();
    per_file
}

fn print_header() {
    eprintln!(
        "{:>4}  {:>6}  {:>6}  {:>8}  {:>8}  {:>12}  {:>10}  {:>10}",
        "并发",
        "文件数",
        "请求数",
        "峰值连接",
        "墙钟(ms)",
        "总吞吐(MiB/s)",
        "单次均(ms)",
        "网络段(ms)"
    );
}

fn print_sample(sample: &Sample, per_file: Duration) {
    eprintln!(
        "{:>4}  {:>6}  {:>6}  {:>8}  {:>8}  {:>12.2}  {:>10}  {:>10}",
        sample.concurrency,
        sample.files,
        sample.hits,
        sample.peak,
        sample.elapsed.as_millis(),
        sample.total_mib_per_s(),
        sample.avg_download.as_millis(),
        sample.network(per_file).as_millis()
    );
}

/// 一批要下的文件：同尺寸、同限速（夹具按脚本顺序发同一份正文，所以不必按路径分发）。
struct Batch {
    files: usize,
    size: usize,
    pace: Option<(usize, u64)>,
    kind: ResourceKind,
}

/// 用真引擎把 `batch` 按 `concurrency` 个文件在飞跑完，返回这一档的样本。
///
/// 驱动方式与生产一致：`buffer_unordered(concurrency)` 派 `engine.download(..)`，
/// 真正的闸门是引擎里的 `Semaphore`（同 `game/install/execute.rs` 的形状）。
///
/// `barrier` 是服务端的全连接栅栏（见 [`MockServer::start_barrier`]）。临时目录在返回前删掉：
/// 两批 × 四档 × 每档几十个文件，不删会在 `%TEMP%` 里持续累积。
async fn run(concurrency: usize, batch: &Batch, barrier: Option<usize>, tag: &str) -> Sample {
    let body: Vec<u8> = (0..batch.size).map(|index| (index % 251) as u8).collect();
    let script: Vec<MockResponse> = (0..batch.files)
        .map(|_| {
            let response = MockResponse::ok(body.clone());
            match batch.pace {
                Some((piece, rate)) => response.paced(piece, rate),
                None => response,
            }
        })
        .collect();
    let server = match barrier {
        Some(parties) => MockServer::start_barrier(script, parties).await,
        None => MockServer::start(script).await,
    };
    let dir = temp_dir(tag);
    let cfg = EngineConfig {
        max_concurrency: concurrency,
        max_attempts_per_source: 1,
        backoff: BackoffPolicy::none(),
        connect_timeout: Duration::from_secs(5),
        read_timeout: Duration::from_secs(10),
        response_timeout: Duration::from_secs(10),
        chunked: ChunkedConfig::disabled(),
        ..EngineConfig::default()
    };
    let engine = DownloadEngine::new(
        cfg,
        Arc::new(MirrorTable::builtin()),
        Arc::new(RegionProfile::direct(0)),
        Arc::new(HealthRegistry::in_memory()),
        Arc::new(ContentCache::open(dir.join("cache"))),
    );
    let url = server.url("/payload.bin");
    // 每个文件一个子目录：真实布局就是散的（`assets/objects/<xx>/<hash>`），全挤一个目录会把
    // `PartFile` 的目录扫描放大成 O(n²)，量出来的就成了夹具的形状。
    let dests: Vec<PathBuf> = (0..batch.files)
        .map(|index| dir.join(format!("d{index:04}")).join("f.bin"))
        .collect();
    let started = Instant::now();
    let results: Vec<Result<DownloadOutcome, String>> = stream::iter(dests.iter().map(|dest| {
        let request = DownloadRequest::new(batch.kind, url.as_str(), dest.as_path())
            .with_size(batch.size as u64);
        engine.download(request)
    }))
    .buffer_unordered(concurrency)
    .map(|result| result.map_err(|err| err.to_string()))
    .collect()
    .await;
    let elapsed = started.elapsed();
    let mut durations = Vec::with_capacity(batch.files);
    for (index, result) in results.iter().enumerate() {
        match result {
            Ok(outcome) => durations.push(outcome.elapsed),
            Err(message) => panic!("第 {index} 个文件失败：{message}"),
        }
    }
    let total: Duration = durations.iter().sum();
    let sample = Sample {
        concurrency,
        files: batch.files,
        bytes: (batch.files * batch.size) as u64,
        elapsed,
        peak: server.peak_concurrency(),
        hits: server.hits(),
        avg_download: total / u32::try_from(durations.len().max(1)).unwrap_or(u32::MAX),
        gate_passed: server.gate_passed(),
    };
    server.stop();
    assert_eq!(
        sample.hits, batch.files,
        "每个文件恰好一次请求（不许重试/重下）"
    );
    std::fs::remove_dir_all(&dir).ok();
    sample
}

fn find(samples: &[Sample], concurrency: usize) -> Option<&Sample> {
    samples
        .iter()
        .find(|sample| sample.concurrency == concurrency)
}

/// **结构判据**：出厂许可数真的够「同时 16 个文件」。
///
/// 16 个文件一起派出去；服务端收齐 16 条连接才放行正文。许可只有 8 张时永远只有 8 条能到，
/// 余下 8 个在 `acquire()` 上等；先到的 8 个等待者 15s 后各自超时（服务端回 500）⇒ 本用例红。
///
/// 与墙钟无关：它只看「到齐的连接数 == 16」与「每个文件都成功」。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_gate_hands_out_sixteen_file_permits_at_once() {
    let batch = Batch {
        files: EXPECTED_FILE_PERMITS,
        size: 8 * 1024,
        pace: None,
        kind: ResourceKind::Library,
    };
    // 引擎的许可数来自出厂常量（不是这里的 16）：常量被改小，这道栅栏就凑不齐。
    let sample = run(
        DEFAULT_MAX_CONCURRENCY,
        &batch,
        Some(EXPECTED_FILE_PERMITS),
        "netconc-barrier",
    )
    .await;
    assert_eq!(
        sample.gate_passed, EXPECTED_FILE_PERMITS,
        "出厂许可没让 {EXPECTED_FILE_PERMITS} 个文件同时在飞：到齐 {} 条",
        sample.gate_passed
    );
}

/// **唯一一条比例判据**：受限源上 8 → 16 的总吞吐至少快 1.5×（其余档位只打印）。
///
/// 32 个 256 KiB 文件、每连接 2 MiB/s。扣掉本机每文件本地成本后的「网络段」是判据口径；
/// 下界 1.5 远低于实测（2.4–2.85×），留给机器抖动。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn throughput_scales_with_concurrency_on_a_paced_source() {
    let per_file = disk_floor();
    eprintln!("本机每文件本地成本（create+fsync+rename）：{:?}", per_file);
    let batch = Batch {
        files: 32,
        size: 256 * 1024,
        // 每连接 2 MiB/s：每个文件 8 片 × 32 KiB，片间约 15.6ms（Windows 定时器粒度）。
        pace: Some((32 * 1024, 2 * 1024 * 1024)),
        kind: ResourceKind::ClientJar,
    };
    print_header();
    let mut samples = Vec::new();
    for level in levels() {
        let sample = run(level, &batch, None, &format!("netconc-paced-{level}")).await;
        print_sample(&sample, per_file);
        samples.push(sample);
    }

    // 只在 8 与 16 两档都跑过时判（`ULL_NETCONC_LEVELS` 逐档跑时没有可比对象）。
    if let (Some(slow), Some(fast)) = (find(&samples, 8), find(&samples, 16)) {
        let slow = slow.network(per_file).as_secs_f64();
        let fast = fast.network(per_file).as_secs_f64();
        assert!(
            slow >= fast * 1.5,
            "8 → 16 网络段应 ≥1.5×：8 并发 {slow:.3}s，16 并发 {fast:.3}s"
        );
    }
}

/// **测量报告（不断言）**：128 个 8 KiB 文件在 4/8/16/32 下的墙钟。
///
/// 它要说明的是「小文件批次卡在每文件本地成本」：四档墙钟持平，而单次下载耗时随并发线性变长。
/// 这里**刻意不写任何时间断言**——地板会随机器与同进程其它用例变化，拿它当门禁就是假红。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn small_files_report_the_per_file_floor() {
    let per_file = disk_floor();
    eprintln!("本机每文件本地成本（create+fsync+rename）：{:?}", per_file);
    let batch = Batch {
        files: 128,
        size: 8 * 1024,
        // 不限速：小文件批次的瓶颈是每文件固定开销，不是带宽。
        pace: None,
        kind: ResourceKind::Library,
    };
    print_header();
    for level in levels() {
        let sample = run(level, &batch, None, &format!("netconc-small-{level}")).await;
        print_sample(&sample, per_file);
    }
}
