//! 判据③-②：「逐个尝试都失败」≠「判定为不可达」（M598 r1 分开的两条语义）。
//!
//! 两个源都活着、都回 HTTP 500：它们**没有**被判定为源级不可达（5xx 是「源活着但不高兴」，
//! 走同源退避 + 健康度冷却），所以：
//!
//! * 第一次失败文案是 `N 个候选源全部失败`，**不含**「不可达」；
//! * 叶子成因是 `ServerError`（不是 `Network`）；
//! * `session_unreachable()` 为空；
//! * 第二次请求的候选数仍是 **2**，两个源都会被再试一次（hits 增长）——会话封禁不适用于这里。
//!
//! **抓得住**：把 5xx 也塞进源级封禁（候选数会变、hits 不增长）；或把「逐源失败」误报成
//! 「不可达」（文案断言红）。**抓不住**：健康度冷却（10 分钟）之后的真实重试节奏——本用例只钉
//! 会话封禁与错误语义的边界。

use unlucky_core::download::error::DownloadErrorKind;
use unlucky_core::download::progress::{ProgressEmitter, ProgressEvent};
use unlucky_core::download::region::RegionProfile;
use unlucky_core::download::types::{DownloadRequest, ResourceKind};

use super::super::support::{MockResponse, MockServer};
use super::harness::{config, engine, file_request, payload, table_mirror_of, GATE};

/// 判据③-②：两个都回 500 的源 ⇒ 普通「全部失败」，不进会话封禁，第二次请求仍会尝试。
#[tokio::test]
async fn servers_that_are_alive_but_failing_are_not_session_blocked() {
    let body = payload();
    let official = MockServer::start(vec![
        MockResponse::status(500),
        MockResponse::status(500),
        MockResponse::status(500),
        MockResponse::status(500),
        MockResponse::status(500),
        MockResponse::status(500),
    ])
    .await;
    let mirror = MockServer::start(vec![
        MockResponse::status(500),
        MockResponse::status(500),
        MockResponse::status(500),
        MockResponse::status(500),
        MockResponse::status(500),
        MockResponse::status(500),
    ])
    .await;
    let (emitter, mut events) = ProgressEmitter::channel();
    let harness = engine(
        config(),
        table_mirror_of(&official, &mirror),
        RegionProfile::mirror_first(0),
        emitter,
        "failover-tried-and-failed",
    );
    let url = official.url("/client.jar");

    let error = tokio::time::timeout(
        GATE,
        harness
            .engine
            .download(file_request(&url, harness.dir.join("client.jar"), &body)),
    )
    .await
    .expect("5xx 用例必须有界返回")
    .expect_err("两个源都 500，必须失败");
    assert_eq!(error.kind, DownloadErrorKind::AllSourcesFailed);
    assert_eq!(
        error.effective_kind(),
        DownloadErrorKind::ServerError,
        "5xx 的叶子成因是 ServerError，不是 Network：{error}"
    );
    assert!(
        error.message.contains("全部失败"),
        "逐源尝试都失败的文案是「全部失败」：{error}"
    );
    assert!(
        !error.message.contains("不可达"),
        "5xx 不能被说成「源不可达」：{error}"
    );
    assert!(
        harness.engine.session_unreachable().is_empty(),
        "5xx 不进会话封禁：{:?}",
        harness.engine.session_unreachable()
    );

    // 第一次请求：每源 3 次尝试（探测窗口只管等响应头的上界，500 立刻回）。
    assert!(
        mirror.hits() >= 2 && official.hits() >= 2,
        "5xx 应当同源重试"
    );
    let hits_before = (mirror.hits(), official.hits());
    while events.try_recv().is_ok() {}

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
    .expect("第二次请求必须有界")
    .expect_err("源仍然 500");
    assert!(
        !error.message.contains("不可达"),
        "第二次仍然是逐源失败，不是「不可达」：{error}"
    );

    let mut candidates = None;
    while let Ok(event) = events.try_recv() {
        if let ProgressEvent::Started {
            candidates: count, ..
        } = event
        {
            candidates = Some(count);
        }
    }
    assert_eq!(
        candidates,
        Some(2),
        "5xx 不进会话封禁：第二次的候选数仍是 2"
    );
    assert!(
        mirror.hits() > hits_before.0 && official.hits() > hits_before.1,
        "第二次请求必须仍然尝试两个源：mirror {}→{} official {}→{}",
        hits_before.0,
        mirror.hits(),
        hits_before.1,
        official.hits()
    );
    official.stop();
    mirror.stop();
}
