//! 日志页的结局卡片：M588 的判据在展示侧也必须跟着启动侧裁决走。
//!
//! 拆到这里是因为 `logs_tests.rs` 贴着 400 行上限（文件内已有同样的拆分理由）。

use super::*;

fn entry(silent_failure: bool, duration_ms: u64) -> SessionIndexEntry {
    SessionIndexEntry {
        v: 1,
        session_id: "s".to_string(),
        instance_id: "inst".to_string(),
        instance_name: "实例".to_string(),
        game_version: "1.20.1".to_string(),
        started_at: "2026-11-29T10:00:00.000Z".to_string(),
        ended_at: "2026-11-29T10:00:40.000Z".to_string(),
        duration_ms,
        exit_code: Some(0),
        exit_type: Some("normal".to_string()),
        silent_failure,
        window_detected: true,
        event_count: 1,
        log_path: "game/s.jsonl".to_string(),
        crash_found: false,
        diagnosis_top: None,
    }
}

/// M588：日志页的「疑似静默失败」跟着**启动侧裁决**走，不按错误行数重算。
///
/// T10 实机：正常关窗的一局有 401 / 无音频设备各一条 ERROR，`ExitSignal::classify` 的
/// `error_lines > 0` 会把整局又说成「没起来」。
///
/// 变异证明：把 `diagnose_lines` 里的 `exit.silent_failure = entry.silent_failure` 删掉
/// ⇒ 本条红（重新落回 `classify`，那两条 ERROR 行足够它判静默失败）。
#[test]
fn a_normal_window_close_does_not_become_a_silent_failure_card() {
    let lines = vec![
        LogLine {
            text: "Failed to authenticate: 401 Unauthorized".to_string(),
            level: LogLevel::Error,
        },
        LogLine {
            text: "Failed to open audio device".to_string(),
            level: LogLevel::Error,
        },
        LogLine {
            text: "Stopping!".to_string(),
            level: LogLevel::Info,
        },
    ];
    let report = diagnose_lines(&entry(false, 40_400), &lines);
    assert!(
        report
            .as_ref()
            .is_none_or(|report| report.diagnosis.rule != "signal.silent_failure"),
        "正常关窗不该出静默失败卡片：{report:?}"
    );
}

/// 对照：真静默失败仍然要出卡片（不许把上面那条修成「永远不出」）。
#[test]
fn a_true_silent_failure_still_reports_on_the_logs_page() {
    let lines = vec![LogLine {
        text: "starting".to_string(),
        level: LogLevel::Info,
    }];
    let report = diagnose_lines(&entry(true, 5_000), &lines).expect("静默失败要给结论");
    assert_eq!(report.diagnosis.rule, "signal.silent_failure", "{report:?}");
}
