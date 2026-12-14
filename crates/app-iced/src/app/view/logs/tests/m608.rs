//! M608：日志页的「用户停止」结局（历史会话那一半）。
//!
//! 页头的副标题与选择器每一行都走同一个模板（`pages::logs::model::status_line`），而它们读的
//! 那一位（`LogSession::stopped`）由 presenter 在**建会话列表**时算好——这里不重造输入，
//! 走真实 reducer 路径（`CoreEvent::LogSessionsChanged`），与 `tests.rs` 同一条纪律。

use super::*;

/// 一场**用户自己点了停止**的历史会话：同一份 `Crashed` 三值 + `stopped == true`。
fn stopped_session(id: &str, when: &str) -> LogSession {
    LogSession {
        id: id.to_string(),
        instance: "开发测试".to_string(),
        when: when.to_string(),
        outcome: LogOutcome::Crashed,
        // presenter 的派生结果（`host::logs::sessions`）；页面只读它，不自己判。
        stopped: true,
        terminated_externally: false,
        running: false,
        duration_secs: 42,
    }
}

/// **M608：用户停止的那一场在日志页不说「崩溃」**（页头副标题 + 选择器行 + 模型结局）。
///
/// 变异证明：`app/view/logs.rs::log_outcome` 不看 `stopped`（只按三值映射）⇒ 本用例红；
/// `pages::logs::model::status_line` 把 `Outcome::Stopped` 画回 `LaunchOutcomeCrash` ⇒ 副标题
/// 断言红。
#[test]
fn a_user_stopped_history_session_is_not_worded_as_a_crash() {
    let stop = "s-1029-1900";
    let mut state = AppState::new();
    state.apply_core(CoreEvent::LogSessionsChanged(vec![stopped_session(
        stop,
        "10-29 19:00",
    )]));
    // 打开那一场（历史路径）：`selected_session` 随之移动，页头描述的就是它。
    state.apply_core(CoreEvent::LogSessionOpened(stop.to_string()));

    let zh = logs_model(&state).with_status(Lang::ZhCn);
    assert_eq!(
        zh.outcome,
        Some(pages::Outcome::Stopped),
        "结局档要跟着这一位"
    );
    let status = zh.status.clone().expect("页头副标题");
    assert!(status.contains("已停止"), "{status}");
    assert!(
        !status.contains("崩溃"),
        "用户停止的副标题混了崩溃：{status}"
    );

    // 选择器那一行与页头**同一个模板**（同一个 `status_line`），逐字相同。
    let row = zh.sessions[0].label.clone();
    assert!(row.contains("已停止"), "{row}");
    assert!(!row.contains("崩溃"), "{row}");
    assert_eq!(row, status, "行文案与页头必须逐字相同（同模板同语言）");

    let en = logs_model(&state).with_status(Lang::En);
    let status = en.status.expect("英文页头副标题");
    assert!(status.contains("Stopped"), "{status}");
    assert!(!status.to_lowercase().contains("crash"), "{status}");
}

/// 反向锚：**真崩溃**（`stopped == false`）仍然说「崩溃」，两位不许互相污染。
///
/// 变异证明：把 `log_outcome` 改成「`Crashed` 一律算停止」⇒ 本条红。
#[test]
fn a_real_crash_in_history_still_says_crashed() {
    let crash = "s-1029-1840";
    let mut state = AppState::new();
    state.apply_core(CoreEvent::LogSessionsChanged(vec![LogSession {
        id: crash.to_string(),
        instance: "开发测试".to_string(),
        when: "10-29 18:40".to_string(),
        outcome: LogOutcome::Crashed,
        stopped: false,
        terminated_externally: false,
        running: false,
        duration_secs: 62,
    }]));
    state.apply_core(CoreEvent::LogSessionOpened(crash.to_string()));

    let zh = logs_model(&state).with_status(Lang::ZhCn);
    assert_eq!(zh.outcome, Some(pages::Outcome::Crashed));
    let status = zh.status.expect("页头副标题");
    assert!(status.contains("崩溃"), "{status}");

    let en = logs_model(&state).with_status(Lang::En);
    let status = en.status.expect("英文页头副标题");
    assert!(status.to_lowercase().contains("crashed"), "{status}");
}
