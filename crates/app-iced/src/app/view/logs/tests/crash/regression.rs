//! M645 的**既有行为**用例：①页面看 A、B 崩；②反向；③M644 回归。
//!
//! 三条都等后台作业回流后再断言正文——崩溃窗的读盘是异步的（`async_cases` 的 A 钉住这一点）。

use unlucky_presenter::dto::AppEvent;
use unlucky_presenter::dto::CoreEvent;
use unlucky_presenter::router::Route;

use super::fixture::*;

/// **① A 在跑、页面看 A，B 崩了**：后台作业回流后，崩溃窗是 B 自己的正文与结论。
#[test]
fn a_crash_of_the_background_session_shows_that_sessions_own_body() {
    let root = TempRoot::new("background");
    seed_session(
        root.path(),
        B,
        &["[B] 崩的就是这一场", "[B] 第二行"],
        "graphics.opengl_not_supported",
    );
    let mut app = app_at(root.path());

    app.state
        .apply(AppEvent::Core(appended(A, &["[A] 页面正在看的那一场"])));
    // 共享状态里再放一条**别人**的结论：崩溃窗只许用 B 自己那份。
    app.state.diagnosis = Some(report(A, "mod.mixin_failure"));
    app.refresh_view();
    assert_eq!(
        app.state.live_session.as_deref(),
        Some(A),
        "夹具前提：A 在跑"
    );

    app.state.apply(AppEvent::Core(crashed(B)));
    app.state
        .apply(AppEvent::Core(CoreEvent::LogSessionsChanged(vec![
            session_row(B),
        ])));
    app.refresh_view();
    wait_for_crash_body(&mut app);

    let crash = app.crash.as_ref().expect("B 崩溃必须立起报告");
    assert_eq!(crash.session, B);
    let texts = crash_texts(&app);
    assert!(
        texts.iter().any(|text| text.contains("[B]")),
        "崩溃窗正文必须是 B 自己的：{texts:?}"
    );
    assert!(
        !texts.iter().any(|text| text.contains("[A]")),
        "崩溃窗正文不许是页面那一场（A）的：{texts:?}"
    );
    let rules: Vec<&str> = crash
        .logs
        .findings
        .iter()
        .map(|finding| finding.rule.as_str())
        .collect();
    assert_eq!(
        rules,
        vec!["graphics.opengl_not_supported"],
        "结论必须是 B 盘上那份，不是共享状态里 A 的那条"
    );
    assert_eq!(
        crash.logs.selected.as_deref(),
        Some(B),
        "崩溃窗页头描述的是 B"
    );
}

/// **② 反向：B 在跑、页面看 B，A 崩了**：同样拿到 A 自己的正文与结论。
#[test]
fn a_crash_of_the_other_session_is_not_mixed_with_the_watched_one() {
    let root = TempRoot::new("other");
    seed_session(
        root.path(),
        A,
        &["[A] 崩的是这一场", "[A] 第二行"],
        "graphics.opengl_not_supported",
    );
    let mut app = app_at(root.path());

    app.state
        .apply(AppEvent::Core(appended(B, &["[B] 页面正在看的那一场"])));
    app.state.diagnosis = Some(report(B, "other.debug_crash"));
    app.refresh_view();
    assert_eq!(
        app.state.live_session.as_deref(),
        Some(B),
        "夹具前提：B 在跑"
    );

    app.state.apply(AppEvent::Core(crashed(A)));
    app.state
        .apply(AppEvent::Core(CoreEvent::LogSessionsChanged(vec![
            session_row(A),
        ])));
    app.refresh_view();
    wait_for_crash_body(&mut app);

    let crash = app.crash.as_ref().expect("A 崩溃必须立起报告");
    assert_eq!(crash.session, A);
    let texts = crash_texts(&app);
    assert!(
        texts.iter().any(|text| text.contains("[A]")),
        "崩溃窗正文必须是 A 自己的：{texts:?}"
    );
    assert!(
        !texts.iter().any(|text| text.contains("[B]")),
        "崩溃窗正文不许是仍在跑的那一场（B）的：{texts:?}"
    );
    let rules: Vec<&str> = crash
        .logs
        .findings
        .iter()
        .map(|finding| finding.rule.as_str())
        .collect();
    assert_eq!(rules, vec!["graphics.opengl_not_supported"]);
}

/// **③ M644 回归**：B 收尾**不改变** A 的页头/选中项，也不再抢 `selected_session`。
#[test]
fn a_background_crash_leaves_the_page_and_the_selection_on_a() {
    let root = TempRoot::new("regression");
    seed_session(root.path(), B, &["[B] 收尾"], "other.debug_crash");
    let mut app = app_at(root.path());

    app.state
        .apply(AppEvent::Core(appended(A, &["[A] 页面正在看的那一场"])));
    app.state.navigate(Route::Logs);
    app.state
        .apply(AppEvent::Core(CoreEvent::LogSessionsChanged(vec![
            session_row(B),
        ])));
    app.refresh_view();
    let page_before = app.view.logs.selected.clone();
    let lines_before = texts_of(&app.state);
    assert_eq!(page_before.as_deref(), Some(A), "夹具前提：页面身份是 A");

    app.state.apply(AppEvent::Core(crashed(B)));
    app.refresh_view();
    wait_for_crash_body(&mut app);

    assert_eq!(
        app.state.live_session.as_deref(),
        Some(A),
        "M644：B 收尾不许清掉 A 的实时身份"
    );
    assert_ne!(
        app.state.selected_session.as_deref(),
        Some(B),
        "M644：B 收尾不许把选中项抢到 B"
    );
    assert_eq!(
        app.view.logs.selected, page_before,
        "M644：B 收尾不许改变 A 的页头/选中项"
    );
    assert_eq!(
        texts_of(&app.state),
        lines_before,
        "M644：主窗日志页的正文仍是 A 的（崩溃窗另读自己的盘，不借主窗的行）"
    );
    let texts = crash_texts(&app);
    assert!(
        texts.iter().any(|text| text.contains("[B]")),
        "崩溃窗照常读到 B 自己的正文：{texts:?}"
    );
}
