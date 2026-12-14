//! M671：日志页的「被外部结束」结局（历史会话那一半）。
//!
//! 与 M608 的「用户停止」同一条机制：`LogSession` 多一位，页面只把它投成
//! [`pages::Outcome::Terminated`]，文案走 `LaunchOutcomeExternallyTerminated`。判据在 presenter
//! 建列表时按**落盘语义**（`exit_type=killed && reason=exit`）算好，页面不比较字符串。

use super::*;

/// 一场**被外部程序结束**的历史会话（D10）：三值仍是 `Crashed`，两位派生位只亮后一位。
fn externally_terminated_session(id: &str, when: &str) -> LogSession {
    LogSession {
        id: id.to_string(),
        instance: "开发测试".to_string(),
        when: when.to_string(),
        outcome: LogOutcome::Crashed,
        stopped: false,
        terminated_externally: true,
        running: false,
        duration_secs: 42,
    }
}

/// **M671：外部结束的那一场在日志页不说「崩溃」**（页头副标题 + 选择器行 + 模型结局）。
///
/// 变异证明：`app/view/logs.rs::log_outcome` 不看 `terminated_externally` ⇒ 本用例红；
/// `pages::logs::model::status_line` 把 `Outcome::Terminated` 画回 `LaunchOutcomeCrash` ⇒ 副标题
/// 断言红。
#[test]
fn an_externally_terminated_history_session_is_not_worded_as_a_crash() {
    let ext = "s-1102-1940";
    let mut state = AppState::new();
    state.apply_core(CoreEvent::LogSessionsChanged(vec![
        externally_terminated_session(ext, "11-02 19:40"),
    ]));
    state.apply_core(CoreEvent::LogSessionOpened(ext.to_string()));

    let zh = logs_model(&state).with_status(Lang::ZhCn);
    assert_eq!(
        zh.outcome,
        Some(pages::Outcome::Terminated),
        "结局档要跟着这一位"
    );
    let status = zh.status.clone().expect("页头副标题");
    assert!(status.contains("被外部结束"), "{status}");
    assert!(
        !status.contains("崩溃"),
        "外部结束的副标题混了崩溃：{status}"
    );

    let row = zh.sessions[0].label.clone();
    assert!(row.contains("被外部结束"), "{row}");
    assert!(!row.contains("崩溃"), "{row}");
    assert_eq!(row, status, "行文案与页头必须逐字相同（同模板同语言）");

    let en = logs_model(&state).with_status(Lang::En);
    let status = en.status.expect("英文页头副标题");
    assert!(status.contains("Ended by another program"), "{status}");
    assert!(
        !status.to_lowercase().contains("crash"),
        "外部结束的英文副标题混了崩溃：{status}"
    );
}

/// 反向锚：同一份 `Crashed`、`terminated_externally == false` 的真崩溃仍说「崩溃」。
#[test]
fn a_real_crash_history_session_is_still_worded_as_a_crash() {
    let crash = "s-1102-1950";
    let mut state = AppState::new();
    state.apply_core(CoreEvent::LogSessionsChanged(vec![LogSession {
        id: crash.to_string(),
        instance: "开发测试".to_string(),
        when: "11-02 19:50".to_string(),
        outcome: LogOutcome::Crashed,
        stopped: false,
        terminated_externally: false,
        running: false,
        duration_secs: 9,
    }]));
    state.apply_core(CoreEvent::LogSessionOpened(crash.to_string()));

    let zh = logs_model(&state).with_status(Lang::ZhCn);
    assert_eq!(zh.outcome, Some(pages::Outcome::Crashed));
    let status = zh.status.expect("页头副标题");
    assert!(status.contains("游戏崩溃"), "{status}");
}
