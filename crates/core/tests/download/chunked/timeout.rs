//! 分块作业的两道失速判据（M289 / 台账 P19 的「188MB 落完 + 永久挂住」现场）。
//!
//! `JoinSet::join_next` 此前**没有总期限**：一个分块卡在 #1，`while let Some(...)` 就永远
//! 不结束——文件已经 `set_len(total)` 预分配（NTFS 上真占空间），复审看到的 `.ullpart`
//! 是满大小，看起来像「下完了」。这里钉住两件事，且两者必须**分得开**（错误里靠
//! `StallReason` 区分，而不是一律「下载失败」）：
//!
//! * 无进度：`counter` 连续 `chunk_stall_timeout` 没有新字节 ⇒ `reason = no_progress`；
//! * 总期限：`chunk_job_budget`（按平均吞吐下限反推）用完 ⇒ `reason = deadline`。
//!
//! 变异：把 `await_chunks` 换回 `while let Some(joined) = set.join_next().await`（无期限）
//! ⇒ 两条都靠外层 `GATE` 挂断而红；把 `StallReason` 的分支写成常量 ⇒ 第二条红
//! （它断言的是 `deadline`，而无进度那条断言 `no_progress`）。
//!
//! 拆成子模块：`chunked_test.rs` 已 379 行。
//!
//! **界值与墙钟分开**（M569）：两条用例原先还用 `elapsed < 2s` 兼证「200ms / 300ms 的界生效」。
//! M551 实测同一环境下 300ms 级墙钟能被拖到十几秒 ⇒ 2s 只有 6–10× 余量；而且 2s 通过也证不了
//! 界值。现在界值由 `the_chunked_bounds_are_exact_config_values_not_wall_clock_guesses` 逐值钉住，
//! 行为用例只用外层 `GATE` 兜「完全无界」。
//!
//! **生效上界进现场**（M575）：两条用例还断言逐源文案里的界值（`无进展窗口 200ms` /
//! `总期限 300ms`）。chunk 路径的 `stall.idle` 是**实际**无进展时长（≥ 窗口、随调度抖动），
//! 不能 `==`；把生效值带进 message 之后，「接错字段 / 写死常量」仍判红。

use std::sync::Arc;
use std::time::Duration;

use unlucky_core::download::backoff::BackoffPolicy;
use unlucky_core::download::cache::ContentCache;
use unlucky_core::download::chunked::ChunkedConfig;
use unlucky_core::download::config::EngineConfig;
use unlucky_core::download::engine::DownloadEngine;
use unlucky_core::download::error::DownloadErrorKind;
use unlucky_core::download::health::HealthRegistry;
use unlucky_core::download::mirrors::MirrorTable;
use unlucky_core::download::region::RegionProfile;
use unlucky_core::download::stall::{StallReason, StallStage};
use unlucky_core::download::types::{DownloadRequest, ResourceKind};

use super::support::{temp_dir, MockResponse, MockServer};

/// 外层保险：分块作业若真的无期限，用例在这里挂断并说明「这就是 bug」。
const GATE: Duration = Duration::from_secs(5);

fn config() -> EngineConfig {
    EngineConfig {
        max_attempts_per_source: 1,
        backoff: BackoffPolicy::none(),
        connect_timeout: Duration::from_secs(2),
        response_timeout: Duration::from_secs(2),
        // 读空闲给到 10s：让**整体**判据先响，证明它自己有效（不是靠单块读超时兜底）。
        read_timeout: Duration::from_secs(10),
        chunk_stall_timeout: Duration::from_secs(10),
        chunk_job_floor: Duration::from_secs(10),
        verify_timeout: Duration::from_secs(10),
        chunked: ChunkedConfig {
            enabled: true,
            connections: 4,
            min_size: 1024,
        },
        ..EngineConfig::default()
    }
}

fn harness(tag: &str, cfg: EngineConfig) -> (DownloadEngine, std::path::PathBuf) {
    let dir = temp_dir(tag);
    let cache = Arc::new(ContentCache::open(dir.join("cache")));
    let engine = DownloadEngine::new(
        cfg,
        Arc::new(MirrorTable::builtin()),
        Arc::new(RegionProfile::direct(0)),
        Arc::new(HealthRegistry::in_memory()),
        cache,
    );
    (engine, dir)
}

fn request(url: &str, dest: std::path::PathBuf, size: u64) -> DownloadRequest {
    DownloadRequest::new(ResourceKind::JavaRuntime, url, &dest).with_size(size)
}

/// 无进度用例的界（纯单测与行为用例共用，改一处两处跟）。
fn no_progress_config() -> EngineConfig {
    EngineConfig {
        chunk_stall_timeout: Duration::from_millis(200),
        ..config()
    }
}

/// 总期限用例的界：floor 300ms + 每源 3 次尝试（`hits == 4` 那条断言要它保持 3）。
fn budget_config() -> EngineConfig {
    EngineConfig {
        chunk_job_floor: Duration::from_millis(300),
        max_attempts_per_source: 3,
        ..config()
    }
}

/// 「界值正确」那一半：直接断言分块两道界，**不测墙钟**（M569）。
///
/// `a_chunked_job_with_no_progress_...` 钉的是 `chunk_stall_timeout = 200ms`；
/// `a_chunked_job_that_is_too_slow_...` 钉的是 `chunk_job_floor = 300ms`（16KiB 在 32KiB/s 的
/// 平均吞吐下限上反推 ≈ 0s ⇒ 总期限 = floor）。行为用例已删掉 `elapsed < 2s`：2s 既证不了这两个
/// 值，慢机上又会先红。
///
/// 变异证明：把 `chunk_stall_timeout` 写成 3s ⇒ 第一条红；把 `job_budget` 忽略 floor ⇒ 第二条红。
#[test]
fn the_chunked_bounds_are_exact_config_values_not_wall_clock_guesses() {
    let no_progress = no_progress_config();
    assert_eq!(no_progress.chunk_stall_timeout, Duration::from_millis(200));
    // 10s 的读空闲是「不钉的那一段」：给宽是为了让整体判据先响（见 `config()`）。
    assert_eq!(no_progress.deadlines().read_idle, Duration::from_secs(10));

    let budget = budget_config();
    assert_eq!(budget.chunk_job_floor, Duration::from_millis(300));
    // 16KiB / 32KiB·s⁻¹ = 0s ⇒ max(floor, 0) = floor：用例等的是 300ms，不是 10min 的出厂下限。
    assert_eq!(
        budget.chunk_job_budget(Some(16 * 1024)),
        Duration::from_millis(300)
    );
    assert_eq!(budget.chunk_job_budget(None), Duration::from_millis(300));
    // 改小 / 改大跟着变：floor 与「按吞吐下限反推」两条支路各验一次（不是写死的常量）。
    let raised = EngineConfig {
        chunk_job_floor: Duration::from_secs(5),
        ..budget_config()
    };
    assert_eq!(raised.chunk_job_budget(None), Duration::from_secs(5));
    assert!(
        budget.chunk_job_budget(Some(188 * 1024 * 1024)) > Duration::from_millis(300),
        "大文件按吞吐下限反推的期限必须长于 floor（否则 floor 之外那条支路没生效）"
    );
    // 无界那一半只剩外层 `GATE`：它必须仍是**秒级**。放大到分钟级后，「无界」用例只会挂住，
    // 再也判不出红（cargo test 不会自己给用例设墙钟上限）。
    assert!(
        GATE >= Duration::from_secs(1) && GATE <= Duration::from_secs(10),
        "外层 GATE 必须留在 1–10s：它是这些用例唯一的墙钟判据，放大就不再兜「无界」：{GATE:?}"
    );
}

/// 4 条分块连接全部「回了头、不给字节」：整个作业两分钟不动 ⇒ 「等分块回收 + 没有新字节」。
#[tokio::test]
async fn a_chunked_job_with_no_progress_is_named_await_chunk_join() {
    let payload = vec![1_u8; 16 * 1024];
    let size = payload.len() as u64;
    let stalled = |_| MockResponse::ok(payload.clone()).stalling_after(0);
    let server = MockServer::start((0..4).map(stalled).collect()).await;
    let (engine, dir) = harness("chunked-timeout-stall", no_progress_config());
    let url = server.url("/jdk.zip");

    let error = tokio::time::timeout(
        GATE,
        engine.download(request(&url, dir.join("jdk.zip"), size)),
    )
    .await
    .expect("分块回收必须有期限：外层 GATE 挂断正说明 `join_next` 仍无界")
    .expect_err("4 条连接都不给字节时必须失败");

    assert_eq!(error.kind, DownloadErrorKind::AllSourcesFailed);
    let stall = error.stall.as_deref().expect("分块失速必须带现场");
    assert_eq!(stall.stage, StallStage::AwaitChunkJoin, "{stall}");
    assert_eq!(stall.reason, StallReason::NoProgress, "{stall}");
    assert_eq!(
        stall.received, 0,
        "一个字节都没到（口径是整个作业）：{stall}"
    );
    assert_eq!(stall.expected, Some(size), "{stall}");
    assert!(
        stall.idle >= Duration::from_millis(200),
        "无进展时长必须 ≥ 判定窗口：{stall}"
    );
    assert!(
        error.to_string().contains("等分块回收"),
        "用户那行字要说清卡在哪：{error}"
    );
    // 生效上界投影（M575）：`stall.idle` 是**实际**无进展时长（≥ 窗口，随调度抖动），
    // 所以这里不能 `==`；改由逐源文案带出**配置**的那一界（ms 精度），接错字段/写死常量即红。
    // 逐源文案在 `suppressed` 里（整体失败那行只搬 `StallReport` 的 Display）。
    assert!(
        error
            .suppressed
            .iter()
            .any(|line| line.contains("无进展窗口 200ms")),
        "逐源文案必须带出生效的无进展窗口（`chunk_stall_timeout`）：{:?}",
        error.suppressed
    );
    server.stop();
}

/// 分块作业的**总期限**：一直在动，但平均吞吐低到没意义 ⇒ 「等分块回收 + 期限用完」。
///
/// 与上一条的区别只有 `reason`：这条的 `received > 0`（一直在动），上一条是 0。
/// 另外钉住 r1 p2-2 的第一条要求：预算用完**不重试**（`max_attempts_per_source = 3` 之下
/// 仍然只发一轮分块请求，`hits` 停在 4）。变异：让 `DownloadError::is_retryable()` 忽略
/// `job_budget_exhausted()` ⇒ `hits` 变成 8 / 12，本条红。
#[tokio::test]
async fn a_chunked_job_that_is_too_slow_hits_the_total_budget_without_retrying() {
    let payload = vec![2_u8; 16 * 1024];
    let size = payload.len() as u64;
    // 每条连接每 20ms 滴 1 字节：一直在动（不会触发无进度），但远低于平均吞吐下限。
    let dripping = |_| MockResponse::ok(payload.clone()).dripping(1, Duration::from_millis(20));
    let server = MockServer::start((0..12).map(dripping).collect()).await;
    let (engine, dir) = harness("chunked-timeout-budget", budget_config());
    let url = server.url("/jdk.zip");

    let error = tokio::time::timeout(
        GATE,
        engine.download(request(&url, dir.join("jdk.zip"), size)),
    )
    .await
    .expect("分块作业总期限必须有界（外层 GATE 挂断 = 无界）")
    .expect_err("慢到没意义的作业必须在总期限处失败");

    let stall = error.stall.as_deref().expect("总期限失败也要带现场");
    assert_eq!(stall.stage, StallStage::AwaitChunkJoin, "{stall}");
    assert_eq!(
        stall.reason,
        StallReason::Deadline,
        "总期限要用 deadline，不能与「无进度」混成一句：{stall}"
    );
    assert!(
        stall.received > 0,
        "这条一直在动，已收字节必须 > 0（0 就说明它其实是卡住而不是慢）：{stall}"
    );
    assert_eq!(stall.expected, Some(size), "{stall}");
    // 生效上界投影（M575）：逐源文案里的总期限必须精确是 `chunk_job_budget` 算出的 300ms
    // （16KiB 按 32KiB/s 反推 ≈ 0s ⇒ max(floor 300ms, 0) = 300ms）。
    assert!(
        error
            .suppressed
            .iter()
            .any(|line| line.contains("总期限 300ms")),
        "逐源文案必须带出生效的总期限（`chunk_job_budget`）：{:?}",
        error.suppressed
    );
    assert!(
        !error.is_retryable(),
        "整作业总期限用完是链路级判决，不许重试：{error}"
    );
    assert_eq!(
        server.hits(),
        4,
        "预算用完只许发一轮分块请求（重试会再烧满一整个预算）"
    );
    server.stop();
}

/// 预算耗尽**连候选源都不再换**（r1 p2-2 的「必然失败的形态」）：镜像慢到撞预算，
/// 官方源一次都不该被碰——同一份字节、同一条链路，换源只会再烧一轮。
///
/// 变异：去掉 `engine.rs` 里的 `if exhausted { break; }` ⇒ `official.hits()` 变成 1，红。
#[tokio::test]
async fn a_budget_exhaustion_does_not_try_the_next_source() {
    use unlucky_core::download::mirrors::PrefixRule;

    let payload = vec![8_u8; 16 * 1024];
    let size = payload.len() as u64;
    let official = MockServer::start(vec![MockResponse::ok(payload.clone())]).await;
    let mirror = MockServer::start(
        (0..12)
            .map(|_| MockResponse::ok(payload.clone()).dripping(1, Duration::from_millis(20)))
            .collect(),
    )
    .await;
    let mut table = MirrorTable::builtin();
    table.add_custom_rule(PrefixRule::new(
        "mock-mirror",
        format!("http://127.0.0.1:{}", official.port()),
        format!("http://localhost:{}", mirror.port()),
    ));
    let dir = temp_dir("chunked-timeout-no-failover");
    let engine = DownloadEngine::new(
        budget_config(),
        Arc::new(table),
        Arc::new(RegionProfile::mirror_first(0)),
        Arc::new(HealthRegistry::in_memory()),
        Arc::new(ContentCache::open(dir.join("cache"))),
    );
    let url = official.url("/jdk.zip");

    let error = tokio::time::timeout(
        GATE,
        engine.download(request(&url, dir.join("jdk.zip"), size)),
    )
    .await
    .expect("预算耗尽必须有界返回")
    .expect_err("慢到没意义的镜像必须让整次下载失败");
    assert_eq!(
        official.hits(),
        0,
        "预算用完不该再换源（同一链路再烧一轮 100 分钟没有意义）"
    );
    assert!(error.job_budget_exhausted(), "{error}");
    official.stop();
    mirror.stop();
}
