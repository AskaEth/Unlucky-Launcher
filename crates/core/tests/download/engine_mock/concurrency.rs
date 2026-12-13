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
//!   4 与 16 两档**各采样 3 次、取最大值**代表该档（M727 去抖动），判据仍是
//!   `fast_max >= slow_max * 2.0`。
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
//!
//! # 为什么「每档取最大值」不会掩盖真回归（M727）
//!
//! 采样只为丢掉**向下抖动**：runner 的 CPU/IO 争用会让某一轮少放行几条连接（或把发送窗口拉长），
//! 有效并行度只会被**压低**，不会被抬高。真回归（许可写死 1 / 并发完全没生效）在**每一轮**都是
//! 1.0，三次最大值仍是 1.0 ⇒ 比值 1.0 < 2.0 ⇒ 仍红。相反，若某一轮能到 16 并发、另一轮只到 8，
//! 那是负载抖动而不是回归；取最大值正是为了不把这种抖动判成红。判据本身（2.0×）没有放宽。
//!
//! 档位可用 `ULL_NETCONC_LEVELS=4,8,16,32` 覆盖（逐档单独跑、逐档取退出码与耗时时用）。4 与 16
//! 各跑 3 轮，其它档只跑 1 轮；不是全量四档时只打印曲线、不判跨档比例。「峰值连接」列仍是近似值
//! （半关闭连接可能多算）。
//!
//! # 抽得住什么 / 抽不住什么
//!
//! * **抽得住**：引擎真的按 `max_concurrency` 同时放行 N 个文件（栅栏）；受限源上 4 → 16 的
//!   有效并行度 ≥2.0×（理想 3.8×）。
//! * **抽不住**：真实镜像的「按 IP 限速 / 按连接数惩罚」、真实 1000M 线路的运营商整形、TLS
//!   握手与 CDN 边缘距离，以及**用户机器上的盘**——端到端墙钟（表里照样打印）不当跨机器判据。
//!
//! 夹具与打印在 [`batch`]，报告用例正文在 [`small_files`]（M727 拆卷，守 400 行硬线）。

#[path = "concurrency/batch.rs"]
mod batch;
#[path = "concurrency/small_files.rs"]
mod small_files;

use std::time::Duration;

use unlucky_core::download::config::DEFAULT_MAX_CONCURRENCY;
use unlucky_core::download::types::ResourceKind;

use batch::{disk_floor, levels, print_header, print_sample, run, Batch, Sample};

/// 产品承诺：安装路径要能**同时**放行 16 个文件（调度器的 `CONCURRENCY`）。
///
/// 这里是字面量而不是读常量：断言的对象就是「出厂值至少够 16」，读常量会让「把常量改小」这件事
/// 自动通过。引擎的许可数仍来自 [`DEFAULT_MAX_CONCURRENCY`]，所以两者不一致时栅栏凑不齐。
const EXPECTED_FILE_PERMITS: usize = 16;

/// 比例判据每档的采样次数：代表值取该档三次有效并行度的最大值（只丢向下抖动）。
const SAMPLE_ROUNDS: usize = 3;

/// 返回一档里有效并行度最大的样本，以及该档全部原始采样（断言消息用）。
fn max_parallelism(samples: &[Sample]) -> (&Sample, Vec<f64>) {
    let raw: Vec<f64> = samples.iter().map(Sample::effective_parallelism).collect();
    let best = samples
        .iter()
        .max_by(|left, right| {
            left.effective_parallelism()
                .total_cmp(&right.effective_parallelism())
        })
        .expect("每档至少一次采样");
    (best, raw)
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
/// 去抖动（M727）：4 与 16 各采样 3 轮，取该档的**最大值**，判据仍是 `fast_max >= slow_max *
/// 2.0`。向下抖动只会压低某一轮的有效并行度；真回归（许可写死 1）每轮都是 1.0，最大值抬不上去。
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
    let mut slow = Vec::new();
    let mut fast = Vec::new();
    for level in levels() {
        let rounds = if level == 4 || level == 16 {
            SAMPLE_ROUNDS
        } else {
            1
        };
        for round in 0..rounds {
            let sample = run(
                level,
                &batch,
                None,
                &format!("netconc-paced-{level}-r{round}"),
            )
            .await;
            print_sample(&sample);
            match level {
                4 => slow.push(sample),
                16 => fast.push(sample),
                _ => {}
            }
        }
    }

    // 只在 4 与 16 两档都跑过时判（`ULL_NETCONC_LEVELS` 逐档跑时没有可比对象）。
    if slow.is_empty() || fast.is_empty() {
        return;
    }
    // 窗口本身要够长：时钟坏掉（恒 0）时比值会退化成「无穷比无穷」，判据就空了。
    for sample in slow.iter().chain(fast.iter()) {
        assert!(
            sample.busy >= Duration::from_millis(100),
            "{} 并发的服务端发送窗口异常短：{:?}",
            sample.concurrency,
            sample.busy
        );
    }
    let (slow_best, slow_raw) = max_parallelism(&slow);
    let (fast_best, fast_raw) = max_parallelism(&fast);
    eprintln!("判据原始采样（有效并行度）：4 并发 {slow_raw:?}，16 并发 {fast_raw:?}");
    let slow_par = slow_best.effective_parallelism();
    let fast_par = fast_best.effective_parallelism();
    assert!(
        fast_par >= slow_par * 2.0,
        "4 → 16 的有效并行度应 ≥2.0×（= 发送窗口吞吐比）：4 并发原始采样 {slow_raw:?}，\
         最大值 {slow_par:.2}（窗口 {:?}，吞吐 {:.2} MiB/s）；16 并发原始采样 {fast_raw:?}，\
         最大值 {fast_par:.2}（窗口 {:?}，吞吐 {:.2} MiB/s）",
        slow_best.busy,
        slow_best.window_mib_per_s(),
        fast_best.busy,
        fast_best.window_mib_per_s()
    );
}

/// **测量报告（不断言）**：128 个 8 KiB 文件在 4/8/16/32 下的墙钟。
///
/// 它要说明的是「小文件批次卡在每文件本地成本」：四档墙钟持平，而单次下载耗时随并发线性变长。
/// 这里**刻意不写任何时间断言**——地板会随机器与同进程其它用例变化，拿它当门禁就是假红。
/// 不限速的批次「窗口吞吐」列没有意义（窗口 ≈ 一次 socket 写入），只看墙钟与单次均。
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn small_files_report_the_per_file_floor() {
    small_files::small_files_report_the_per_file_floor().await;
}
