//! 源级快速失败与本次会话内的不可达封禁（M598 / E2E-09）。
//!
//! 现场：`mirror_preference=auto` 优选到 `bmclapi2.bangbang93.com`，该域名在本机 TCP 连接超时
//! （DNS 正常）。旧行为是每个文件都先撞它一次——健康度冷却只把源排到镜像末尾，而镜像优先模式下
//! 官方源在**所有镜像之后**——于是同一安装掉到 4.8 KB/s。修法见 `download/failover.rs` 与
//! `download/engine/sources.rs` 的模块头；夹具在 `engine_mock/failover/harness.rs`。
//!
//! # 判据只用**结构事实**（M598 r1：墙钟只打印，不判红）
//!
//! 负载下 `耗时 ≤ 基线×3` 这种断言会假红也会假绿（M584 踩过）。这里一律断言：mock 的 `hits()`、
//! 事件流里的 `SourceFailed{will_retry=false}` / `SourceSwitched` / `Started{candidates}`、
//! `session_unreachable()` 的内容。`GATE`（外层 `tokio::time::timeout`）只兜「完全挂死」。
//!
//! # 抓得住什么 / 抓不住什么
//!
//! 1. `an_unreachable_mirror_is_probed_once_and_skipped`：坏源（`silent()`：接了连接不回话）
//!    只探测 **1** 次、事件流里恰好一条 `will_retry=false` 且原因含「不可达」的 `SourceFailed`，
//!    随后 `SourceSwitched(坏源 → 健康源)` 并成功。
//!    **抓得住**：探测窗口没生效（坏源被同源重试 ⇒ 多条 SourceFailed / hits>1）、不可达没有被
//!    判成不可达（会继续逐源重试）。**抓不住**：真实公网上的 DNS/TLS 握手耗时分布（本用例只钉
//!    本地回环上的判定与顺序）。
//! 2. `a_blocked_source_is_not_contacted_again`：第一次请求后坏源进封禁；第二次请求的
//!    `Started{candidates}` 从 **2 变 1**，坏源 `hits()` 不再增长。
//!    **抓得住**：删掉 `usable_plan` 的 `failover.split`（候选数回到 2、hits +1）。
//!    **抓不住**：跨进程是否仍然记忆（这一层刻意不落盘，见 `failover.rs` 模块头）。
//! 3. `all_sources_unreachable_by_classification_is_a_named_error`：两个源都被**判定**不可达
//!    （改完的解码规则里，最后一个候选「等响应头把期限耗光」也算）⇒ 第一次有界失败；第二次
//!    请求零新请求、错误文案含「不可达」。
//!    **抓得住**：判定面只认 `is_connect()`（`silent` 源的响应头超时就会被漏掉，第二次请求会
//!    重新逐源尝试、hits 增长、文案退回「全部失败」）。
//!    **抓不住**：最后一个候选正常上界（800ms）的产品取值是否合理。
//! 4. `a_refused_source_is_not_retried_and_fails_over`：关闭端口 + 健康源 ⇒ 成功、死源进封禁。
//!    这一条钉「连接阶段失败也不许同源重试」。**抓不住**：探测窗口的精确取值。
//! 5. 「逐个尝试都失败」是另一条语义（不是判定不可达）：见 `failover/tried_and_failed.rs`——
//!    两个活着但都回 500 的源，错误仍是 `AllSourcesFailed`、文案含「全部失败」而不含「不可达」，
//!    第二次请求**仍会**尝试（没有会话封禁）。

#[path = "failover/harness.rs"]
mod harness;
#[path = "failover/tried_and_failed.rs"]
mod tried_and_failed;

use std::time::Instant;

use tokio::sync::mpsc::UnboundedReceiver;
use unlucky_core::download::error::DownloadErrorKind;
use unlucky_core::download::mirrors::{MirrorTable, PrefixRule};
use unlucky_core::download::progress::{ProgressEmitter, ProgressEvent};
use unlucky_core::download::region::RegionProfile;
use unlucky_core::download::types::{DownloadRequest, ResourceKind};

use super::harness::silent_responses;
use super::support::MockServer;
use harness::{config, engine, file_request, paced, payload, table_mirror_of, GATE};

/// 把当前已到的事件全部取走（用例是串行的，下载返回时事件已全部落进 channel）。
fn drain(events: &mut UnboundedReceiver<ProgressEvent>) -> Vec<ProgressEvent> {
    let mut out = Vec::new();
    while let Ok(event) = events.try_recv() {
        out.push(event);
    }
    out
}

fn switched(events: &[ProgressEvent], from: &str, to: &str) -> bool {
    events.iter().any(|event| {
        matches!(
            event,
            ProgressEvent::SourceSwitched { from: f, to: t, .. } if f == from && t == to
        )
    })
}

/// 判据①（结构版）：坏源只探测一次、事件流里「不可达 ⇒ 换源」可见、健康源成功。
///
/// 耗时只打印不判红：负载下它既证不了判定，也会假红（M584）。「不会挂死」由外层 `GATE` 兜。
#[tokio::test]
async fn an_unreachable_mirror_is_probed_once_and_skipped() {
    let body = payload();
    let healthy = MockServer::start(vec![paced(&body)]).await;
    let bad = MockServer::start(silent_responses(4)).await;
    let (emitter, mut events) = ProgressEmitter::channel();
    let harness = engine(
        config(),
        table_mirror_of(&healthy, &bad),
        RegionProfile::mirror_first(0),
        emitter,
        "failover-fast",
    );
    let url = healthy.url("/client.jar");

    let started = Instant::now();
    let outcome = tokio::time::timeout(
        GATE,
        harness
            .engine
            .download(file_request(&url, harness.dir.join("client.jar"), &body)),
    )
    .await
    .expect("换源必须自己完成：外层 GATE 挂断 = 又在坏源上无界等待")
    .expect("坏源 + 健康源必须成功");
    println!("[info] 换源耗时 {:?}（只打印，不判红）", started.elapsed());

    assert_eq!(outcome.source, "official", "必须换到健康源");
    assert!(
        bad.hits() <= 1,
        "不可达源只许探测一次（不许同源退避重试），实际 {}",
        bad.hits()
    );
    assert_eq!(std::fs::read(harness.dir.join("client.jar")).unwrap(), body);

    let events = drain(&mut events);
    let failures: Vec<_> = events
        .iter()
        .filter(|event| {
            matches!(
                event,
                ProgressEvent::SourceFailed { source, .. } if source == "localhost"
            )
        })
        .collect();
    assert_eq!(
        failures.len(),
        1,
        "坏源失败事件必须恰好一条（同源重试会变成多条）：{events:?}"
    );
    match failures[0] {
        ProgressEvent::SourceFailed {
            will_retry, reason, ..
        } => {
            assert!(!will_retry, "不可达源不许声明同源重试：{reason}");
            assert!(
                reason.contains("不可达"),
                "失败原因要说清是「源不可达」而不是普通超时：{reason}"
            );
            // 结构性投影（M575）：探测窗口 1s ≠ 正常上界 2s。把探测窗口改回正常上界 ⇒
            // 这里会变成 2000ms，判据红——不靠墙钟。
            assert!(
                reason.contains("超过 1000ms"),
                "非最后一个候选必须用探测窗口（1s）等响应头，实际：{reason}"
            );
        }
        _ => unreachable!(),
    }
    assert!(
        switched(&events, "localhost", "official"),
        "事件流必须写明从哪个源换到哪个源：{events:?}"
    );
    assert!(
        events.iter().any(|event| matches!(
            event,
            ProgressEvent::Completed { source, .. } if source == "official"
        )),
        "成功事件必须记在健康源上：{events:?}"
    );
    assert!(
        harness
            .engine
            .session_unreachable()
            .contains(&"localhost".to_string()),
        "坏源必须进本次会话的封禁"
    );
    healthy.stop();
    bad.stop();
}

/// 判据②：坏源进会话封禁后，第二次请求的候选数从 2 变 1、坏源 `hits()` 不再增长。
///
/// 第二次请求故意不带 sha1：带上会命中内容寻址缓存（零网络），测不到候选规划。
#[tokio::test]
async fn a_blocked_source_is_not_contacted_again() {
    let body = payload();
    let healthy = MockServer::start(vec![paced(&body), paced(&body)]).await;
    let bad = MockServer::start(silent_responses(4)).await;
    let (emitter, mut events) = ProgressEmitter::channel();
    let harness = engine(
        config(),
        table_mirror_of(&healthy, &bad),
        RegionProfile::mirror_first(0),
        emitter,
        "failover-sticky",
    );
    let url = healthy.url("/client.jar");

    let started = Instant::now();
    tokio::time::timeout(
        GATE,
        harness
            .engine
            .download(file_request(&url, harness.dir.join("a.jar"), &body)),
    )
    .await
    .expect("第一次下载必须有界")
    .expect("第一次下载必须成功");
    println!(
        "[info] 第一次耗时 {:?}（只打印，不判红）",
        started.elapsed()
    );
    let _ = drain(&mut events);
    assert!(
        bad.hits() <= 1,
        "第一次：坏源只探测一次，实际 {}",
        bad.hits()
    );
    assert_eq!(
        harness.engine.session_unreachable(),
        vec!["localhost".to_string()],
        "会话封禁里必须记着这个坏源"
    );
    let hits_before = bad.hits();

    let started = Instant::now();
    let second = tokio::time::timeout(
        GATE,
        harness.engine.download(
            DownloadRequest::new(
                ResourceKind::ClientJar,
                url.as_str(),
                harness.dir.join("b.jar"),
            )
            .with_size(body.len() as u64),
        ),
    )
    .await
    .expect("第二次下载必须有界")
    .expect("第二次下载必须成功");
    println!(
        "[info] 第二次耗时 {:?}（只打印，不判红）",
        started.elapsed()
    );
    assert_eq!(second.source, "official");
    let events = drain(&mut events);
    let candidates = events.iter().find_map(|event| match event {
        ProgressEvent::Started { candidates, .. } => Some(*candidates),
        _ => None,
    });
    assert_eq!(
        candidates,
        Some(1),
        "第二次请求的候选数必须从 2 变 1（删掉 usable_plan 的过滤就会回到 2）：{events:?}"
    );
    assert_eq!(bad.hits(), hits_before, "第二次请求不许再向封禁中的坏源发");
    assert_eq!(
        std::fs::read(harness.dir.join("b.jar")).unwrap(),
        body,
        "第二次也必须拿到完整文件"
    );
    healthy.stop();
    bad.stop();
}

/// 判据③-①：**两个源都被判定为不可达** ⇒ 第一次有界失败；第二次零新请求 + 具名「不可达」。
///
/// 两个源都是 `silent()`：镜像在探测窗口（300ms）到期，官方是最后一个候选、在正常上界
/// （800ms）到期。后者的判定正是这一轮修的点——判据按失速阶段，不只是 `is_connect()`。
#[tokio::test]
async fn all_sources_unreachable_by_classification_is_a_named_error() {
    let body = payload();
    let mirror = MockServer::start(silent_responses(4)).await;
    let official = MockServer::start(silent_responses(4)).await;
    let harness = engine(
        config(),
        table_mirror_of(&official, &mirror),
        RegionProfile::mirror_first(0),
        ProgressEmitter::silent(),
        "failover-all-dead",
    );
    let url = official.url("/client.jar");

    let error = tokio::time::timeout(
        GATE,
        harness
            .engine
            .download(file_request(&url, harness.dir.join("client.jar"), &body)),
    )
    .await
    .expect("全部源不可达时必须有界返回：外层 GATE 挂断 = 挂死")
    .expect_err("两个源都不回话，必须失败");
    assert_eq!(error.kind, DownloadErrorKind::AllSourcesFailed);
    assert_eq!(
        error.effective_kind(),
        DownloadErrorKind::Network,
        "叶子成因必须是 Network（「连不上」而不是「不存在」）"
    );
    // 两个窗口的结构性投影（不靠墙钟）：镜像（非最后一个）用探测窗口 1s，官方（最后一个）
    // 用正常上界 2s。把探测窗口改回正常上界 ⇒ 镜像那条变成 2000ms，判据红。
    assert!(
        error
            .suppressed
            .iter()
            .any(|line| line.contains("localhost") && line.contains("超过 1000ms")),
        "镜像必须用探测窗口（1s）
：{error}"
    );
    assert!(
        error
            .suppressed
            .iter()
            .any(|line| line.contains("official") && line.contains("超过 2000ms")),
        "最后一个候选必须用正常上界（2s）：{error}"
    );
    assert!(
        mirror.hits() <= 1 && official.hits() <= 1,
        "每个源各探测一次（不许同源重试）：mirror={} official={}",
        mirror.hits(),
        official.hits()
    );
    let blocked = harness.engine.session_unreachable();
    assert!(
        blocked.contains(&"localhost".to_string()) && blocked.contains(&"official".to_string()),
        "两个源都该进会话封禁：{blocked:?}"
    );

    let hits_before = mirror.hits() + official.hits();
    let error = tokio::time::timeout(
        GATE,
        harness.engine.download(
            DownloadRequest::new(
                ResourceKind::ClientJar,
                url.as_str(),
                harness.dir.join("again.jar"),
            )
            .with_size(body.len() as u64),
        ),
    )
    .await
    .expect("全封禁时必须有界返回（不是挂死）")
    .expect_err("全部源都已封禁，不可能成功");
    assert!(
        error.message.contains("不可达"),
        "具名错误必须说「不可达」，而不是「没有可用候选源」：{error}"
    );
    assert_eq!(
        mirror.hits() + official.hits(),
        hits_before,
        "全部封禁时不许再发任何请求"
    );
    mirror.stop();
    official.stop();
}

/// 拒绝连接（监听在关闭状态的端口）：不重试、换源成功、死源进会话封禁。
///
/// 这条钉「连接阶段失败也不许同源重试」。耗时只打印（拒绝/超时的墙钟都不可靠）。
#[tokio::test]
async fn a_refused_source_is_not_retried_and_fails_over() {
    let body = payload();
    let healthy = MockServer::start(vec![paced(&body)]).await;
    let probe = std::net::TcpListener::bind("127.0.0.1:0").expect("绑临时端口失败");
    let dead_port = probe.local_addr().expect("取端口失败").port();
    drop(probe);

    let mut table = MirrorTable::builtin();
    table.add_custom_rule(PrefixRule::new(
        "mock-mirror",
        format!("http://127.0.0.1:{}", healthy.port()),
        format!("http://127.0.0.1:{dead_port}"),
    ));
    let harness = engine(
        config(),
        table,
        RegionProfile::mirror_first(0),
        ProgressEmitter::silent(),
        "failover-refused",
    );
    let url = healthy.url("/client.jar");

    let started = Instant::now();
    let outcome = tokio::time::timeout(
        GATE,
        harness
            .engine
            .download(file_request(&url, harness.dir.join("client.jar"), &body)),
    )
    .await
    .expect("拒绝连接不许挂住")
    .expect("拒绝连接的镜像必须被换掉");
    println!("[info] 换源耗时 {:?}（只打印，不判红）", started.elapsed());
    assert_eq!(outcome.source, "official");
    assert_eq!(
        harness.engine.session_unreachable(),
        vec!["127.0.0.1".to_string()],
        "拒绝连接的源必须进会话封禁（源 id 是 host）"
    );
    healthy.stop();
}
