//! 并发/吞吐实测（M584；M652 换判据口径）：**固定总量 + 每连接限速**的夹具，量「吞吐 vs 并发」。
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
//! # 三条用例各钉什么（M652 之后）
//!
//! * **结构（硬判据）** `the_gate_hands_out_sixteen_file_permits_at_once`：服务端装一道栅栏，
//!   16 个连接要**同时在飞**才一起放行正文；只数到齐、**不量时间**，与盘速/负载无关。许可被
//!   写死成 8 时它凑不齐 16 —— 每个等待者 15s 后各自超时（请求 500）⇒ 用例红。
//! * **比例（唯一一条）** `throughput_scales_with_concurrency_on_a_paced_source`：**4 → 16**
//!   的**有效并行度** ≥2.0×（= 发送窗口吞吐比，见下节），这是任务书唯一要求的吞吐下界。
//! * **报告（不断言）** `small_files_report_the_per_file_floor`：打印 128×8 KiB 批次在 4/8/16/32
//!   下的墙钟。它是**测量报告**（说明小文件卡在每文件本地成本），墙钟与地板都会随机器/负载变，
//!   拿它当门禁就是 M569 那类假红。
//!
//! # 为什么判据是「有效并行度」而不是墙钟（M652 取证）
//!
//! 墙钟(并发) ≈ ceil(文件数 / 并发) × (单文件发送 + 每文件本地收尾)。发送是夹具定的（本用例
//! 512 KiB @ 1 MiB/s ≈ 480ms；M652 之前是 256 KiB @ 2 MiB/s ≈ 112ms），机器无关；本地收尾
//! （`write_atomic` 的 `sync_all` + `PartFile::commit` 的 `rename`）**两头都随机器变**：绝对
//! 成本随盘/杀软/共享盘，且**随并发度增长**（本机实测每波从 8 路的 ≈14ms 涨到 16 路的 ≈36ms，
//! 同卷 fsync 互相争）。于是 8 → 16 的墙钟比值 = 2·(发送 + l₈)/(发送 + l₁₆) 会逼近 1.5 并跌破。
//!
//! M584 r1 的旧口径「墙钟 − 文件数 × `disk_floor`」同样不行：`disk_floor` 用 15 字节元数据顺序
//! fsync 量，既不含正文本体落盘、也不含并发争用，扣完的残差依旧机器相关。本机地板 ≈17ms
//! ⇒ 32×17 = 547ms 超过旧形状两档墙钟（506/295ms），网络段双双饱和到 0、断言 0 ≥ 0 空过；
//! CI 上地板相对便宜 ⇒ 残差 8 ≈ 残差 16 ⇒ 比值不到 1.5 而红。同一个根：判据里带着随机器变的
//! 本地成本。
//!
//! 现在只用服务端的两项统计（`support/busy.rs`，落盘空档不计）：**有效并行度 = Σ单连接发送
//! 时长 / 发送窗口并集**，即时间加权平均在飞的连接数。限速夹具下每连接速率恒定 ⇒「有效并行度
//! × 单连接速率 = 发送窗口吞吐」，所以它判的就是吞吐；它对**系统级停顿**不敏感：停顿同时抬高
//! 分子（各连接被拖长）与分母（窗口被拖长），比值约掉——只拿窗口并集做吞吐时，本机 20 连跑里
//! 有一次停顿把 16 档窗口从 245ms 抬到 380ms、裸比值掉到 1.42（M652 报告）。
//!
//! 它仍是被客户端驱动的量：服务器能同时发几条，取决于引擎真放行了几张许可——许可写死成 1 时
//! 每档都是 16 个单文件时长、有效并行度 1.0、比值 1.0，用例必红（变异实跑见 M652 报告）。
//! 档位可用 `ULL_NETCONC_LEVELS=4,8,16,32` 覆盖（逐档单独跑、逐档取退出码与耗时时用），不是
//! 全量四档时只打印曲线、不判跨档比例；「峰值连接」列仍是近似值（半关闭连接可能多算）。
//!
//! # 抽得住什么 / 抽不住什么
//!
//! * **抽得住**：引擎真的按 `max_concurrency` 同时放行 N 个文件（栅栏）；受限源上 4 → 16 的
//!   有效并行度 ≥2.0×（理想 3.8×）。
//! * **抽不住**：真实镜像的「按 IP 限速 / 按连接数惩罚」、真实 1000M 线路的运营商整形、TLS
//!   握手与 CDN 边缘距离，以及**用户机器上的盘**——端到端墙钟（表里照样打印）不当跨机器判据。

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
    /// 服务端「至少一条连接在写正文」的墙钟并集（见 `support/busy.rs`）。
    busy: Duration,
    /// 各连接发送时长之和（见 `support/busy.rs`）。
    sending: Duration,
}

impl Sample {
    fn total_mib_per_s(&self) -> f64 {
        self.bytes as f64 / self.elapsed.as_secs_f64() / 1024.0 / 1024.0
    }

    /// 发送窗口吞吐：服务端真在发正文的那段时间里聚合吐了多少字节（报告列）。
    fn window_mib_per_s(&self) -> f64 {
        self.bytes as f64 / self.busy.as_secs_f64().max(1e-9) / 1024.0 / 1024.0
    }

    /// **判据口径**：有效并行度 = Σ单连接发送时长 / 发送窗口并集（时间加权平均在飞连接数）。
    /// 限速夹具下每连接速率恒定 ⇒ 它与发送窗口吞吐只差夹具常数；停顿同时抬高分子与分母，约掉。
    fn effective_parallelism(&self) -> f64 {
        self.sending.as_secs_f64() / self.busy.as_secs_f64().max(1e-9)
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

/// 本机「每文件本地成本」：下载路径上每次都要做的 `create_dir_all` + 写元数据 +
/// `sync_all` + `rename`（与 `atomic.rs` 的 `prepare` / `write_atomic` / `commit` 同形），
/// 取 16 个样本均值。**只用于打印**、不进任何断言：它是顺序、无争用、15 字节的写法，与批次里
/// 几百 KiB + 并发 fsync 的真实成本不是一回事（M652 取证）。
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
        "{:>4}  {:>6}  {:>6}  {:>8}  {:>8}  {:>12}  {:>12}  {:>14}  {:>10}  {:>10}",
        "并发",
        "文件数",
        "请求数",
        "峰值连接",
        "墙钟(ms)",
        "总吞吐(MiB/s)",
        "发送窗口(ms)",
        "窗口吞吐(MiB/s)",
        "有效并行",
        "单次均(ms)"
    );
}

fn print_sample(sample: &Sample) {
    eprintln!(
        "{:>4}  {:>6}  {:>6}  {:>8}  {:>8}  {:>12.2}  {:>12}  {:>14.2}  {:>10.2}  {:>10}",
        sample.concurrency,
        sample.files,
        sample.hits,
        sample.peak,
        sample.elapsed.as_millis(),
        sample.total_mib_per_s(),
        sample.busy.as_millis(),
        sample.window_mib_per_s(),
        sample.effective_parallelism(),
        sample.avg_download.as_millis()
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
    let (busy, sending) = server.send_stats();
    let sample = Sample {
        concurrency,
        files: batch.files,
        bytes: (batch.files * batch.size) as u64,
        elapsed,
        peak: server.peak_concurrency(),
        hits: server.hits(),
        avg_download: total / u32::try_from(durations.len().max(1)).unwrap_or(u32::MAX),
        gate_passed: server.gate_passed(),
        busy,
        sending,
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

/// **唯一一条比例判据**：受限源上 **4 → 16** 的**有效并行度**（= 发送窗口吞吐比）至少 2.0×。
///
/// 16 个 512 KiB 文件、每连接 1 MiB/s（每文件 ≈480ms 发送，与机器无关）。4 并发 4 波、
/// 16 并发 1 波 ⇒ 理想 3.8×，下界 2.0 只留给调度抖动。取 4 → 16 而不是 8 → 16：停顿是
/// 加性的，落在短档上会把比值压到 1.5 附近（M652 实测编译负载下 8 → 16 掉到 1.46 / 1.52）；
/// 跨 4 倍的档位只被压到 ≈2.9。判据强度没降：理想值更高，而「并发完全没生效」仍是 1.0。
///
/// 变异（M652 实跑）：把引擎许可写死成 1 ⇒ 每档都是 16 个单文件时长、有效并行度 1.0
/// ⇒ 比值 1.0 ⇒ 红。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn throughput_scales_with_concurrency_on_a_paced_source() {
    let per_file = disk_floor();
    eprintln!("本机每文件本地成本（仅参考，不进断言）：{:?}", per_file);
    let batch = Batch {
        files: 16,
        size: 512 * 1024,
        // 每连接 1 MiB/s：每个文件 16 片 × 32 KiB，片间 31.25ms（Windows 定时器粒度 ≈15.6ms 的整数倍）。
        pace: Some((32 * 1024, 1024 * 1024)),
        kind: ResourceKind::ClientJar,
    };
    print_header();
    let mut samples = Vec::new();
    for level in levels() {
        let sample = run(level, &batch, None, &format!("netconc-paced-{level}")).await;
        print_sample(&sample);
        samples.push(sample);
    }

    // 只在 4 与 16 两档都跑过时判（`ULL_NETCONC_LEVELS` 逐档跑时没有可比对象）。
    if let (Some(slow), Some(fast)) = (find(&samples, 4), find(&samples, 16)) {
        // 窗口本身要够长：时钟坏掉（恒 0）时比值会退化成「无穷比无穷」，判据就空了。
        for sample in [slow, fast] {
            assert!(
                sample.busy >= Duration::from_millis(100),
                "{} 并发的服务端发送窗口异常短：{:?}",
                sample.concurrency,
                sample.busy
            );
        }
        let slow_par = slow.effective_parallelism();
        let fast_par = fast.effective_parallelism();
        assert!(
            fast_par >= slow_par * 2.0,
            "4 → 16 的有效并行度应 ≥2.0×（= 发送窗口吞吐比）：4 并发 {slow_par:.2}（窗口 \
             {:?}，吞吐 {:.2} MiB/s），16 并发 {fast_par:.2}（窗口 {:?}，吞吐 {:.2} MiB/s）",
            slow.busy,
            slow.window_mib_per_s(),
            fast.busy,
            fast.window_mib_per_s()
        );
    }
}

/// **测量报告（不断言）**：128 个 8 KiB 文件在 4/8/16/32 下的墙钟。
///
/// 它要说明的是「小文件批次卡在每文件本地成本」：四档墙钟持平，而单次下载耗时随并发线性变长。
/// 这里**刻意不写任何时间断言**——地板会随机器与同进程其它用例变化，拿它当门禁就是假红。
/// 不限速的批次「窗口吞吐」列没有意义（窗口 ≈ 一次 socket 写入），只看墙钟与单次均。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn small_files_report_the_per_file_floor() {
    let per_file = disk_floor();
    eprintln!("本机每文件本地成本（仅参考，不进断言）：{:?}", per_file);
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
        print_sample(&sample);
    }
}
