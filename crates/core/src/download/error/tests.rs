//! `download::error` 的单测（M598 从 `error.rs` 内联块搬来：加连接阶段标记后贴近 400 行硬线）。
//!
//! 逐字未改；只把模块层级从内联改成 `error/tests.rs`（与 `stall/tests.rs`、`config/tests.rs` 同形）。

use super::{leaf_of, DownloadError, DownloadErrorKind};

/// 四档叶子成因（tower 定案的门禁）：全 404 / 有网络错 / 全 5xx / 混合。
#[test]
fn leaf_keeps_the_most_diagnosable_cause() {
    use DownloadErrorKind::{Network, NotFound, ServerError, Timeout};
    assert_eq!(leaf_of([NotFound, NotFound]), NotFound, "全 404 ⇒ NotFound");
    assert_eq!(
        leaf_of([Network, NotFound]),
        Network,
        "有网络错 ⇒ Network（哪怕另一源是 404）"
    );
    assert_eq!(
        leaf_of([ServerError, ServerError]),
        ServerError,
        "全 5xx ⇒ ServerError"
    );
    assert_eq!(
        leaf_of([NotFound, ServerError]),
        ServerError,
        "混合 404 与 5xx ⇒ 取更可诊断的那个"
    );
    assert_eq!(leaf_of([Timeout, NotFound]), Network, "超时归到 Network");
    assert_eq!(
        leaf_of([]),
        DownloadErrorKind::AllSourcesFailed,
        "一条都没有 ⇒ 保留原 kind"
    );
}

/// 整体失败时上层靠 `effective_kind()` 判定；单源失败时就是它自己的 kind。
#[test]
fn effective_kind_prefers_the_leaf_only_for_all_sources_failed() {
    let leaf = DownloadError::new(DownloadErrorKind::AllSourcesFailed, "全部失败")
        .with_leaf(DownloadErrorKind::NotFound);
    assert_eq!(leaf.effective_kind(), DownloadErrorKind::NotFound);
    assert_eq!(
        leaf.kind,
        DownloadErrorKind::AllSourcesFailed,
        "kind 本身不改"
    );

    let bare = DownloadError::new(DownloadErrorKind::AllSourcesFailed, "全部失败");
    assert_eq!(
        bare.effective_kind(),
        DownloadErrorKind::AllSourcesFailed,
        "没有叶子 ⇒ 原样返回（上层再决定当哪一类）"
    );

    let single = DownloadError::new(DownloadErrorKind::NotFound, "404");
    assert_eq!(single.effective_kind(), DownloadErrorKind::NotFound);
}

/// **收尾一定带叶子**（M319 的核心判据，两条下载路径共用这一处）。
///
/// 抓得住 [`DownloadError::all_sources_failed`] 里那行 `.with_leaf(leaf_of(kinds))`：
/// 删掉它（M318 文件路径的形态）⇒ `leaf` 变 `None`、`effective_kind()` 退化成
/// `AllSourcesFailed` ⇒ 本用例红。上层（`addon::import::fetch`）正是靠 `effective_kind()`
/// 把「摘要不符」读回 integrity 的，那一档一丢，报告就把它说成可容忍的网络失败。
#[test]
fn an_all_sources_failure_always_carries_the_leaf_cause() {
    let error = DownloadError::all_sources_failed(
        "1 个候选源全部失败：https://cdn.example/mods/a.jar",
        vec!["cdn.example: 校验不符：期望 00… 实得 ff…".to_string()],
        [DownloadErrorKind::Integrity],
        None,
    );

    assert_eq!(
        error.kind,
        DownloadErrorKind::AllSourcesFailed,
        "对外契约不变：对外仍是「全部源失败」"
    );
    assert_eq!(
        error.leaf,
        Some(DownloadErrorKind::Integrity),
        "叶子成因必须跟着出去"
    );
    assert_eq!(
        error.effective_kind(),
        DownloadErrorKind::Integrity,
        "上层只认 `effective_kind()`"
    );
    assert!(
        error
            .suppressed
            .iter()
            .any(|line| line.contains("校验不符")),
        "逐源摘要也要留着（用户唯一看得见的「为什么」）：{}",
        error.suppressed.join(" / ")
    );

    // 一条叶子都没有（候选列表是空的）⇒ 保留原 kind，不许凭空造一个。
    let bare = DownloadError::all_sources_failed("没有候选源", Vec::new(), [], None);
    assert_eq!(bare.leaf, Some(DownloadErrorKind::AllSourcesFailed));
    assert_eq!(bare.effective_kind(), DownloadErrorKind::AllSourcesFailed);
}

/// M691 加法：稳定码取**最可诊断的叶子**，参数只放机器事实。
///
/// 变异证明：`code()` 改成直接读 `kind`（不读叶子）⇒ 第一条断言 red（404 被折叠成
/// `all_sources_failed`）；把 `message` 塞进 `args()` ⇒ 「参数是 ASCII」那条 red。
#[test]
fn the_error_exposes_a_stable_code_and_language_neutral_args() {
    use std::time::Duration;

    let error = DownloadError::all_sources_failed(
        "1 个候选源全部失败：https://cdn.example/mods/a.jar",
        vec!["cdn.example: HTTP 404".to_string()],
        [DownloadErrorKind::NotFound],
        None,
    )
    .with_attempts(3);
    assert_eq!(error.code(), "download.not_found", "叶子 404 要能读回来");
    assert!(error.code().is_ascii());
    assert_eq!(error.args(), vec![("attempts", "3".to_string())]);

    let report = crate::download::stall::StallReport::deadline(
        crate::download::stall::StallStage::AwaitHeaders,
        0,
        Some(1024),
        Duration::from_secs(60),
    );
    let stalled = DownloadError::stalled(report, "下 a.jar").with_source("cdn.example");
    assert_eq!(stalled.code(), "download.timeout");
    let names: Vec<&str> = stalled.args().iter().map(|(name, _)| *name).collect();
    assert_eq!(
        names,
        ["attempts", "source", "stage", "reason", "received", "idle_ms", "expected"]
    );
    assert!(
        stalled.args().iter().all(|(_, value)| value.is_ascii()),
        "参数只放机器事实：{:?}",
        stalled.args()
    );
}
