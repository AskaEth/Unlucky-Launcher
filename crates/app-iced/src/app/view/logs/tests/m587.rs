//! M587 的页面侧守门：**后台读取期间的加载态**。
//!
//! 页面只做一件事：把 presenter 的加载位（`AppState::log_view.loading()`）转成
//! `pages::Logs::loading`，并在那一拍**不画**上一场的正文。判据在这里是模型的两档；
//! 「行到底读出来几行」在 presenter 的 `host/logs_async_tests.rs` 里（真作业 + 真回程），
//! 「加载块长什么样」不在模型里（那是 `pages/logs.rs::view` 的分支，报告里划为未出图项）。
//!
//! 抓不住：加载块的像素；`is_empty()` 与 loading 的先后顺序改错时模型仍然会绿——那条由
//! `pages/logs.rs::view` 的分支顺序守（`if logs.loading` 必须在 `is_empty()` 之前）。

use super::*;

/// **判据②（页面这一半）**：作业进行中 `loading == true` 且正文为空；收口后 `loading == false`
/// 且行数与回程一致。
///
/// 变异原文（`app/view/logs.rs::logs_model` 里把这一格写成常量）：
///
/// ```ignore
/// loading: false,
/// ```
///
/// 期望红：第一条断言（加载态没亮 ⇒ 页面会画成「还没有输出」）。
#[test]
fn loading_hides_the_previous_body_and_completion_shows_the_new_one() {
    let mut state = AppState::new();
    state.apply_core(CoreEvent::LogSessionsChanged(vec![session(
        "s-new",
        "11-20 18:40",
        LogOutcome::Crashed,
    )]));
    // 上一场的正文（随便几行）
    state.apply_core(CoreEvent::LogLinesChanged(vec![
        line("上一场的第一行", LogLevel::Info),
        line("上一场的第二行", LogLevel::Info),
    ]));
    assert_eq!(state.log_lines.len(), 2, "夹具前提");

    // 用户点了新那一场：身份 + 加载态（host 的派发顺序）。
    state.apply_core(CoreEvent::LogSessionOpened("s-new".to_string()));
    state.apply_core(CoreEvent::LogSessionLoading(Some("s-new".to_string())));

    let logs = logs_model(&state);
    assert!(logs.loading, "作业进行中必须是加载态");
    assert!(
        logs.lines.is_empty(),
        "上一场的行不许出现在这一场的加载态下面：{:?}",
        logs.lines
    );
    assert!(logs.findings.is_empty(), "上一场的结论也不许留着");
    assert_eq!(
        logs.selected.as_deref(),
        Some("s-new"),
        "页头/高亮指向用户点的那一场"
    );
    // 加载态下 `is_empty()` 也是真：页面必须先判 loading（否则会画成「这一场没有日志」）。
    assert!(logs.is_empty(), "两样都空是加载态的事实，不是空态的理由");

    // 回程：三行，加载态落下。
    state.apply_core(CoreEvent::LogLinesChanged(vec![
        line("新-1", LogLevel::Info),
        line("新-2", LogLevel::Info),
        line("新-3", LogLevel::Info),
    ]));
    let logs = logs_model(&state);
    assert!(!logs.loading, "收口后加载态必须落下");
    assert_eq!(logs.lines.len(), 3, "行数与回程一致（正向断言）");
}

/// 作业被作废（`LogSessionLoading(None)`）⇒ 加载态落下，但正文**不是**被「读完」的。
#[test]
fn a_cancelled_read_drops_the_loading_flag_without_inventing_lines() {
    let mut state = AppState::new();
    state.apply_core(CoreEvent::LogLinesChanged(vec![line(
        "上一场",
        LogLevel::Info,
    )]));
    state.apply_core(CoreEvent::LogSessionOpened("s-new".to_string()));
    state.apply_core(CoreEvent::LogSessionLoading(Some("s-new".to_string())));
    state.apply_core(CoreEvent::LogSessionLoading(None));

    let logs = logs_model(&state);
    assert!(!logs.loading);
    assert!(logs.lines.is_empty(), "作废不是「读完了」：不许凭空造行");
}
