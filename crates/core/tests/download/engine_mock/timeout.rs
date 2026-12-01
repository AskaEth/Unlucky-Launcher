//! 超时的**可诊断性**与**不误杀**（M289 / 台账 P19 的下半段）。
//!
//! 这条 mission 的价值不在「加了超时」，而在两件别的事：
//!
//! 1. **下次挂住时能一眼看出卡在哪**：每个超时错误都带阶段（连接 / 等响应头 / 等字节 /
//!    等分块回收 / 校验）+ 已收字节 / 预期字节 / 无进展时长三个数，且这几个数真的来自现场
//!    （不是常量）。变异：把 `StallReport` 的 `stage` 字段删掉、或把 `received` 写成 `0`
//!    常量 ⇒ `the_stage_numbers_are_real` 红（下面贴了红原文）。
//! 2. **慢但有效不许被误杀**：单次请求上界只覆盖「响应头到手」，正文靠空闲判定；
//!    所以一条 4 秒才下完 96 字节的滴流必须成功。变异：把等响应头的上界套到整个传输上
//!    ⇒ `a_slow_but_steady_stream_is_not_killed` 红。
//!
//! 还有一条来自复审的纠正：`engine.rs` 的 `_permit` 是 RAII 守卫（future 被 drop 时自己
//! 归还），所以这里**不写**「手动归还」补丁；用例断言的是**行为**——超时之后引擎还能
//! 正常完成一次新下载（`max_concurrency = 1` 时这条才是可观测的）。
//!
//! 拆成子模块：`engine_mock_test.rs` 已 364 行，再加这几条会越 400 行硬线。
//! 全离线（`127.0.0.1` 回环）；行为上界只留外层 `GATE`（无界才红），界值由纯单测钉。
//!
//! **界值与墙钟分开**（M569）：两条「超时发生」用例原先还用 `elapsed < 2s` 兼证「内部
//! 200–300ms 的界生效」。M551 实测同一环境下 300ms 级墙钟能被拖到十几秒 ⇒ 2s 只有 6–10×
//! 余量；而且 2s 通过也证不了界值（可能是 300ms，也可能是 1.9s）。现在界值由
//! `the_deadline_values_are_the_configured_ones_not_wall_clock_guesses` 逐值钉住，行为用例只用
//! 外层 `GATE` 兜「完全无界」——两层各自断言自己真正能断言的东西。

use std::time::Duration;

use unlucky_core::download::config::EngineConfig;
use unlucky_core::download::error::DownloadErrorKind;
use unlucky_core::download::stall::{Deadlines, StallReason, StallStage};
use unlucky_core::download::types::{DownloadRequest, ResourceKind};

use super::harness::{config, engine, silent_responses, GATE};
use super::support::{sha1_hex, MockResponse, MockServer};

fn request(url: &str, dest: std::path::PathBuf, size: Option<u64>) -> DownloadRequest {
    let request = DownloadRequest::new(ResourceKind::ClientJar, url, &dest);
    match size {
        Some(size) => request.with_size(size),
        None => request,
    }
}

/// 「界值正确」那一半：直接断言配置里那两个数，**不测墙钟**（M569）。
///
/// 行为用例里现在每条都取 `response_timeout ≠ read_timeout`（M575），并在错误现场上
/// `assert_eq!(stall.idle, 配置值)`：这样「接反字段」「两段读同一个字段」不只是构造点
/// 纯单测红，消费侧也会红。
///
/// * `a_silent_server_...` 是 `config(700, 300)`（等响应头 700ms 才是判据；读空闲 300ms
///   是「不钉的那一段」，故意取不同值）；
/// * `a_stall_mid_body_...` 是 `config(2_000, 300)`（头界 2s 不钉，读空闲 300ms 才是）；
/// * `download_bytes_against_a_silent_server_...` 是 `config(600, 200)`（另一条用例，
///   同一个构造点）。
///
/// 行为用例已删掉 `elapsed < 2s`：2s 既证不了这些值（300ms 与 1.9s 都能过），慢机上又会假红。
///
/// 变异证明：把 `EngineConfig::deadlines()` 的 `read_idle` 写成常量 3s ⇒ 第一条
/// （`left: Deadlines { response: 700ms, read_idle: 3s }`）红。
#[test]
fn the_deadline_values_are_the_configured_ones_not_wall_clock_guesses() {
    assert_eq!(
        config(700, 300).deadlines(),
        Deadlines {
            response: Duration::from_millis(700),
            read_idle: Duration::from_millis(300),
        }
    );
    // 两段取不同值 ⇒ 把 `response` / `read_idle` 接反、或两段都读同一个字段，这里红。
    assert_eq!(
        config(2_000, 300).deadlines(),
        Deadlines {
            response: Duration::from_secs(2),
            read_idle: Duration::from_millis(300),
        }
    );
    assert_eq!(
        config(600, 200).deadlines().response,
        Duration::from_millis(600)
    );
    // 改小 / 改大跟着变：不是写死的常量，而是直接来自 `response_timeout` / `read_timeout`。
    let custom = EngineConfig {
        response_timeout: Duration::from_millis(150),
        read_timeout: Duration::from_secs(7),
        ..EngineConfig::default()
    };
    assert_eq!(
        custom.deadlines(),
        Deadlines {
            response: Duration::from_millis(150),
            read_idle: Duration::from_secs(7),
        }
    );
    // 无界那一半只剩外层 `GATE`：它必须仍是**秒级**。放大到分钟级后，「无界」用例只会挂住，
    // 再也判不出红（cargo test 不会自己给用例设墙钟上限）。
    assert!(
        GATE >= Duration::from_secs(1) && GATE <= Duration::from_secs(10),
        "外层 GATE 必须留在 1–10s：它是这些用例唯一的墙钟判据，放大就不再兜「无界」：{GATE:?}"
    );
}

/// `silent()`：服务端接了连接、读完请求头、一个字都不回。
///
/// 这就是 P19 记的完全一致现场——`send()` 无界 ⇒ 这个 future 永不结束。
/// 断言四件事：①引擎**自己**在 `GATE` 内返回（外层挂断 = 无界；700ms 这个界值由 `stall.idle`
/// 精确投影 + 纯单测 `the_deadline_values_...` 两处钉，不在墙钟上判）②阶段是「等响应头」
/// ③三个数是真的（已收 0 / 预期 = 文件长度 / 无进展 = 上界）④用户看得见的那行字里
/// 也有阶段与数字（`silent()` 引擎零事件、零日志，只有这一行）。
#[tokio::test]
async fn a_silent_server_times_out_and_names_the_stage_with_numbers() {
    let payload = vec![7_u8; 64 * 1024];
    let size = payload.len() as u64;
    let server = MockServer::start(silent_responses(2)).await;
    let (engine, dir) = engine(config(700, 300), "timeout-silent");
    let url = server.url("/silent.jar");

    let error = tokio::time::timeout(
        GATE,
        engine.download(request(&url, dir.join("silent.jar"), Some(size))),
    )
    .await
    .expect("引擎必须自己超时返回：外层 GATE 挂断正说明内部仍是**无界**的（这就是要修的 bug）")
    .expect_err("silent 服务端必须失败");

    assert_eq!(error.kind, DownloadErrorKind::AllSourcesFailed);
    let stall = error
        .stall
        .as_deref()
        .expect("整体失败必须带最后一次失速现场（否则用户只看到「下载失败」）");
    assert_eq!(stall.stage, StallStage::AwaitHeaders, "{stall}");
    assert_eq!(stall.reason, StallReason::Deadline, "{stall}");
    assert_eq!(stall.received, 0, "一个字节都还没到：{stall}");
    assert_eq!(
        stall.expected,
        Some(size),
        "预期字节是这次请求的可诊断参数：{stall}"
    );
    // 投影断言（M575）：`send_bounded` 用同一个 `budget` 既建 timer 又写现场 ⇒ 现场里的数
    // **就是**生效上界，不是「不小于某个下界」。把 `read_idle`（300ms）误当响应上界、或写死
    // 一个更大的常量，这里红。
    assert_eq!(
        stall.idle,
        Duration::from_millis(700),
        "响应头失速现场必须精确等于 `response_timeout`：{stall}"
    );

    let text = error.to_string();
    for needle in ["等响应头", "await_headers", "已收 0 字节"] {
        assert!(text.contains(needle), "错误文案缺少「{needle}」：{text}");
    }
    assert!(
        text.contains("预期 65536 字节"),
        "错误文案缺少预期字节：{text}"
    );
    server.stop();
}

/// `stall_after`：响应头到手、正文写出一截、然后卡住。
///
/// 阶段必须是「等字节」而不是「等响应头」——两者同样是「没数据」，但修法不同
/// （前者等/换源，后者多半是源坏了）。三个数按**这条连接**的口径：已收 = 真读到的量。
#[tokio::test]
async fn a_stall_mid_body_is_named_await_bytes_with_the_real_byte_count() {
    let payload = vec![9_u8; 32 * 1024];
    let size = payload.len() as u64;
    let server =
        MockServer::start(vec![MockResponse::ok(payload.clone()).stalling_after(64)]).await;
    let (engine, dir) = engine(config(2_000, 300), "timeout-stall-body");
    let url = server.url("/stall.jar");

    let error = tokio::time::timeout(
        GATE,
        engine.download(request(&url, dir.join("stall.jar"), Some(size))),
    )
    .await
    .expect("读取必须有界（外层 GATE 挂断 = 读循环仍无界）")
    .expect_err("中途卡住必须失败");

    let stall = error.stall.as_deref().expect("中途卡住必须带失速现场");
    assert_eq!(stall.stage, StallStage::AwaitBytes, "{stall}");
    assert_eq!(stall.reason, StallReason::NoProgress, "{stall}");
    assert_eq!(
        stall.received, 64,
        "已收字节必须是**真实**读到的量（服务端只发了 64 字节）：{stall}"
    );
    assert_eq!(stall.expected, Some(size), "{stall}");
    // 投影断言（M575）：`read_step` 用同一个 `idle` 既建 timer 又写现场。配置的
    // `response_timeout` 是 2s，若调用点把 `deadlines.response` 传进来，这里立刻红。
    assert_eq!(
        stall.idle,
        Duration::from_millis(300),
        "读空闲失速现场必须精确等于 `read_timeout`：{stall}"
    );
}

/// 阳性对照①：**短包**——头部声称全量、正文只到一半就关连接。
///
/// 必须快速、确定地失败（长度不符），不是挂住、也不是「成功但文件短了」。
/// 「快速」不靠墙钟判（M569）：等读取上界会产生失速现场（下面的 `stall.is_none()` 会红），
/// 真无界则由外层 `GATE` 挂断——墙钟上不再留 `elapsed < 2s`（读上界就是 2s，余量只有 1×）。
#[tokio::test]
async fn a_short_body_fails_definitively_instead_of_hanging() {
    let payload = vec![3_u8; 8 * 1024];
    let size = payload.len() as u64;
    let server = MockServer::start(vec![MockResponse::ok(payload.clone()).short_body(4096)]).await;
    let (engine, dir) = engine(config(2_000, 2_000), "timeout-short-body");
    let url = server.url("/short.jar");

    let error = tokio::time::timeout(
        GATE,
        engine.download(request(&url, dir.join("short.jar"), Some(size))),
    )
    .await
    .expect("短包必须快速失败，不许等读取上界")
    .expect_err("短包必须失败");
    assert_eq!(error.kind, DownloadErrorKind::AllSourcesFailed);
    // reqwest 对「Content-Length 没读满就被关掉」报的是 `error decoding response body`
    // （不是我们的「长度不符」），所以这里不钉它的文案：钉的是**有界 + 有成因 + 坏文件不落盘**。
    assert!(
        !error.suppressed.is_empty(),
        "短包必须留下一条逐源成因，而不是一句「下载失败」"
    );
    assert!(
        !dir.join("short.jar").exists(),
        "短包不许落盘（宁可失败也不能交付半个文件）"
    );
    assert!(error.stall.is_none(), "这不是失速（有明确终点）：{error}");
}

/// 阳性对照②：**超长包**——不发 `Content-Length`、正文之后再多吐一堆字节。
///
/// 客户端按期望长度收，多出来的字节不能悄悄算进文件：必须判长度不符。
#[tokio::test]
async fn an_oversize_body_is_rejected_by_length() {
    let payload = vec![5_u8; 8 * 1024];
    let size = payload.len() as u64;
    let server =
        MockServer::start(vec![MockResponse::ok(payload.clone()).oversize_body(4096)]).await;
    let (engine, dir) = engine(config(2_000, 2_000), "timeout-oversize-body");
    let url = server.url("/oversize.jar");

    let error = tokio::time::timeout(
        GATE,
        engine.download(request(&url, dir.join("oversize.jar"), Some(size))),
    )
    .await
    .expect("超长包必须有界地失败")
    .expect_err("超长包必须失败");
    assert!(
        error
            .suppressed
            .iter()
            .any(|item| item.contains("长度不符")),
        "超长包要报长度不符（多出来的字节不许算进文件）：{:?}",
        error.suppressed
    );
}

/// **慢但有效不许被误杀**（加超时最常见的自杀方式）。
///
/// 服务端每 40ms 滴 8 字节，96 字节要 ≈440ms 才下完；等响应头的上界只有 100ms。
/// 只要上界只覆盖「响应头到手」，这条就成功；一旦有人把它套到整个传输上就红。
#[tokio::test]
async fn a_slow_but_steady_stream_is_not_killed() {
    let payload: Vec<u8> = (0..96).map(|index| (index % 251) as u8).collect();
    let device = MockResponse::ok(payload.clone()).dripping(8, Duration::from_millis(40));
    let server = MockServer::start(vec![device]).await;
    let (engine, dir) = engine(config(100, 1_000), "timeout-slow-steady");
    let url = server.url("/slow.jar");
    let dest = dir.join("slow.jar");

    let outcome = tokio::time::timeout(
        GATE,
        engine.download(
            DownloadRequest::new(ResourceKind::ClientJar, url.as_str(), &dest)
                .with_sha1(sha1_hex(&payload))
                .with_size(payload.len() as u64),
        ),
    )
    .await
    .expect("慢但持续的流被误杀：时间上界被套到了整个传输上")
    .expect("慢但持续的流必须成功");

    assert_eq!(outcome.bytes, payload.len() as u64);
    assert_eq!(std::fs::read(&dest).expect("读回落盘文件失败"), payload);
    server.stop();
}

/// 复审纠正的判据：**超时之后引擎还能正常下载**（`_permit` 是 RAII，问题在无界，不在归还）。
///
/// `max_concurrency = 1` 让「许可有没有回到池里」可观测：第一条被超时打断后，
/// 第二条若拿不到许可就会挂住 ⇒ 外层 `GATE` 挂断并报「许可没还回来」。
#[tokio::test]
async fn after_a_timeout_the_engine_still_downloads_again() {
    let payload = b"second download works".to_vec();
    let silent = MockServer::start(silent_responses(2)).await;
    let good = MockServer::start(vec![MockResponse::ok(payload.clone())]).await;
    let (engine, dir) = engine(
        EngineConfig {
            max_concurrency: 1,
            ..config(200, 200)
        },
        "timeout-permit",
    );

    let first = tokio::time::timeout(
        GATE,
        engine.download(request(
            &silent.url("/dead.jar"),
            dir.join("dead.jar"),
            None,
        )),
    )
    .await
    .expect("第一条必须自己超时（外层挂断 = 无界）")
    .expect_err("silent 服务端必须失败");
    assert_eq!(first.kind, DownloadErrorKind::AllSourcesFailed);
    assert_eq!(
        engine.concurrency_probe(),
        1,
        "超时之后许可必须回到池里（RAII 自还，不许写手动归还补丁）"
    );

    let outcome = tokio::time::timeout(
        GATE,
        engine.download(
            DownloadRequest::new(
                ResourceKind::ClientJar,
                good.url("/ok.jar"),
                dir.join("ok.jar"),
            )
            .with_sha1(sha1_hex(&payload)),
        ),
    )
    .await
    .expect("许可没还回来：第二次下载挂住了")
    .expect("超时之后引擎必须还能完成一次新下载");
    assert_eq!(outcome.bytes, payload.len() as u64);
    silent.stop();
    good.stop();
}

/// 等许可是第五处 `await`（r1 p2-1 的连坐形态）：许可被占住时必须有界，且阶段是「等许可」。
///
/// `max_concurrency = 1` 让第一条下载攥住唯一许可；第二条堵在 `acquire()` 上。
/// 变异：把 `acquire()` 的 `timeout` 去掉 ⇒ 第二条在外层 `GATE` 处挂断而红。
#[tokio::test]
async fn waiting_for_a_permit_is_bounded_and_named_acquire_permit() {
    let held = vec![4_u8; 8 * 1024];
    let holder = MockServer::start(vec![MockResponse::ok(held.clone()).stalling_after(0)]).await;
    let good = MockServer::start(vec![MockResponse::ok(b"second".to_vec())]).await;
    let (engine, dir) = engine(
        EngineConfig {
            max_concurrency: 1,
            permit_timeout: Duration::from_millis(100),
            ..config(2_000, 300)
        },
        "timeout-permit-wait",
    );

    let (first, second) = tokio::time::timeout(GATE, async {
        tokio::join!(
            engine.download(request(
                &holder.url("/hold.jar"),
                dir.join("hold.jar"),
                None
            )),
            engine.download(request(&good.url("/ok.jar"), dir.join("ok.jar"), None)),
        )
    })
    .await
    .expect("等许可仍然无界：两条 select 在外层 5s 处挂断");

    assert!(first.is_err(), "第一条自己会读超时（占着许可 300ms）");
    let error = second.expect_err("许可被占住时第二条必须失败");
    let stall = error.stall.as_deref().expect("等许可失败要带现场");
    assert_eq!(stall.stage, StallStage::AcquirePermit, "{stall}");
    assert_eq!(stall.reason, StallReason::Deadline, "{stall}");
    // 投影断言（M575）：`acquire` 用同一个 `budget` 既建 timer 又写现场；这条配置的
    // `response_timeout` / `read_timeout` 分别是 2s / 300ms，都不可能等于 100ms。
    assert_eq!(
        stall.idle,
        Duration::from_millis(100),
        "等许可失速现场必须精确等于 `permit_timeout`：{stall}"
    );
    assert!(
        error.to_string().contains("等许可"),
        "用户那行字要说清卡在哪（不许冒充「服务器不给数据」）：{error}"
    );
    assert_eq!(good.hits(), 0, "没拿到许可就不该发请求");
    holder.stop();
    good.stop();
}
