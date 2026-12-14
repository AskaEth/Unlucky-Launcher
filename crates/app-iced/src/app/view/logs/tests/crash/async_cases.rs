//! M645 r2 的**异步读盘**用例：A 慢读先出壳；B 完成后正文正确；C 读失败退化。

use unlucky_presenter::dto::AppEvent;
use unlucky_presenter::dto::CoreEvent;

use super::fixture::*;

/// **用例 A（慢读）**：大文件下，崩溃窗**先出壳 + 加载态**，这一拍没有读完。
///
/// 变异证明：把 `crash_read.rs::start_crash_snapshot` 的后台作业改回同步读（当场填正文、
/// 不置 `loading`，即 `CoreHost::session_snapshot` + 内联落地）⇒ 「加载态」与「这一拍正文为空」
/// 两条断言立刻红——8 MB 不可能在开窗那一拍被逐行 JSON 解析完，红了就说明读回到了 UI 线程。
#[test]
fn a_slow_read_shows_the_window_shell_before_the_body_is_ready() {
    let root = TempRoot::new("slow");
    seed_big_session(root.path(), B, 80_000, "[B] 最后一行");
    let mut app = app_at(root.path());

    crash_b_while_watching_a(&mut app);

    let crash = app.crash.as_ref().expect("窗口先出壳：报告必须已在");
    assert_eq!(crash.session, B);
    assert!(
        crash.logs.loading,
        "读盘必须在后台：开窗这一拍正文位应是加载态"
    );
    assert!(
        crash.logs.lines.is_empty(),
        "这一拍还没读完，正文不许已经填好（同步读会在这里红）"
    );
    assert_eq!(
        crash.logs.instance.as_deref(),
        Some("演示实例"),
        "窗口先出壳：页头已经立好"
    );

    // 推完作业，别把 8 MB 的读取留到 TempRoot::drop 之后（Windows 上删一个正被读的目录不稳）。
    wait_for_crash_body(&mut app);
}

/// **用例 B（完成后正文正确）**：同一个大文件夹具，作业回流后正文是 B 自己的。
#[test]
fn the_background_read_fills_the_body_with_the_crashed_sessions_lines() {
    let root = TempRoot::new("slow-fill");
    seed_big_session(root.path(), B, 80_000, "[B] 最后一行");
    let mut app = app_at(root.path());

    crash_b_while_watching_a(&mut app);
    assert!(
        app.crash.as_ref().expect("报告在").logs.loading,
        "夹具前提：这一拍作业还在飞"
    );
    wait_for_crash_body(&mut app);

    let crash = app.crash.as_ref().expect("报告在");
    assert!(!crash.logs.loading, "作业回程后要收起加载态");
    let texts = crash_texts(&app);
    assert!(
        texts.last().is_some_and(|text| text == "[B] 最后一行"),
        "整份正文要按文件顺序读回来（最后一行是夹具的 marker）"
    );
    assert!(
        !texts.iter().any(|text| text.contains("[A]")),
        "读回来的是 B 自己的盘，不是页面那一场（A）的"
    );
    let rules: Vec<&str> = crash
        .logs
        .findings
        .iter()
        .map(|finding| finding.rule.as_str())
        .collect();
    assert_eq!(rules, vec!["graphics.opengl_not_supported"]);
}

/// **用例 C（读失败）**：索引在、事件流文件不可读 ⇒ 窗仍显示页头与结论，正文位「不可用」。
///
/// 不许 panic，也不许一直转圈：作业回程（空行 + 无盘上结论）后收起加载态，退化成空态；
/// 共享状态里这一场的结论照旧画出来（`sync_crash_report` 的会话过滤）。
#[test]
fn an_unreadable_session_file_degrades_to_an_empty_body_not_a_blank_window() {
    let root = TempRoot::new("unreadable");
    let file = seed_session(root.path(), B, &["[B] 这一行读不到"], "other.debug_crash");
    std::fs::remove_file(&file).expect("删掉事件流，模拟不可读");

    let mut app = app_at(root.path());
    app.state
        .apply(AppEvent::Core(appended(A, &["[A] 页面正在看的那一场"])));
    // 共享状态里这一场的结论（DiagnoseSession 已经回来过）：读盘失败后仍要画出来。
    app.state.diagnosis = Some(report(B, "graphics.opengl_not_supported"));
    app.refresh_view();
    app.state.apply(AppEvent::Core(crashed(B)));
    app.state
        .apply(AppEvent::Core(CoreEvent::LogSessionsChanged(vec![
            session_row(B),
        ])));
    app.refresh_view();
    wait_for_crash_body(&mut app);

    let crash = app.crash.as_ref().expect("窗必须仍在");
    assert!(!crash.logs.loading, "读失败也要收起加载态，不许永远转圈");
    assert!(
        crash.logs.lines.is_empty(),
        "没有可读正文 ⇒ 空态，不是别人的行"
    );
    assert_eq!(
        crash.logs.instance.as_deref(),
        Some("演示实例"),
        "页头照常显示（这一场是谁）"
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
        "共享状态里这一场的结论照旧画"
    );
}
