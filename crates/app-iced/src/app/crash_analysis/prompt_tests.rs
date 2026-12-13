//! M605 的**提示词**与「先问规则结论」生产序列（PlanDoc/15 §5.3 / §5.4）：
//!
//! - 32 KiB 硬上限 + 保尾部（头部长、尾部有崩溃栈；单行 1 MiB）；
//! - 事实齐全（实例 / 会话 / 退出码 / 结局 / 规则与置信度）；
//! - 自动判据：前五条成立、诊断没到 ⇒ 只问一次 `DiagnoseSession`；
//! - **AI 是 Port**：AI 全关时崩溃页模型与 `logs_model_for` 逐字段相同、不问规则、不起回合。
//!
//! 夹具在 `tests_support.rs`（与 `tests.rs` 共用）。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use unlucky_i18n::Lang;
use unlucky_presenter::dto::{AppCommand, LaunchFinished, LogOutcome};

use crate::pages;
use crate::shell::agent::RailState;

use super::tests_support::*;
use super::*;

/// 生产序列：四个前置门槛成立、诊断还没到 ⇒ **问一次** `DiagnoseSession`；结论到了再判。
///
/// 这一条同时钉住「AI 关着时不问」的反面：只有 ①②③⑤ 全真才发这条命令。
#[test]
fn configured_waits_for_the_rule_verdict_and_asks_once() {
    let recorder = Recorder::default();
    let commands = Arc::clone(&recorder.commands);
    let mut app = app_with(Box::new(recorder));
    app.ai_saved = configured(true);

    finish(&mut app, "s-1");
    let asked = |commands: &Arc<Mutex<Vec<AppCommand>>>| {
        commands
            .lock()
            .expect("lock")
            .iter()
            .filter(|command| matches!(command, AppCommand::DiagnoseSession(id) if id == "s-1"))
            .count()
    };
    assert_eq!(asked(&commands), 1, "诊断没到 ⇒ 问一次");
    assert!(app.crash_auto_attempted.is_empty(), "结论没到之前不算判过");
    assert!(user_messages(&app).is_empty(), "结论没到之前不许起回合");

    // 同一拍再来一次 refresh（同一场）不许重复派发。
    finish(&mut app, "s-1");
    assert_eq!(asked(&commands), 1, "同一场只问一次");

    // 结论到了：没有确定结论 ⇒ 自动起一轮。
    app.state.diagnosis = Some(diagnosis("s-1", "", 0));
    app.refresh_view();
    assert!(app.crash_auto_attempted.contains("s-1"));
    assert_eq!(user_messages(&app).len(), 1);
}

/// 32 KiB 硬上限 + 保尾部：头部长、尾部有崩溃栈的样本，截断后**尾部仍在**。
#[test]
fn the_prompt_keeps_the_tail_under_the_cap() {
    let finished = LaunchFinished {
        killed: false,
        terminated_externally: false,
        id: "i-1".to_string(),
        session: "s-1".to_string(),
        outcome: LogOutcome::Crashed,
        exit_code: Some(1),
        uptime_ms: 40_000,
        failure: None,
    };
    let mut logs = pages::Logs {
        instance: Some("开发测试".to_string()),
        outcome: Some(pages::Outcome::Crashed),
        ..pages::Logs::default()
    };
    for index in 0..5000 {
        logs.lines.push(pages::Line {
            text: format!("HEAD-MARKER-{index} {}", "x".repeat(180)),
            level: pages::Level::Info,
        });
    }
    logs.lines.push(pages::Line {
        text: "Caused by: java.lang.StackOverflowError tail-stack-marker".to_string(),
        level: pages::Level::Error,
    });

    let prompt = build_prompt(Lang::En, &finished, &logs);
    assert!(
        prompt.len() <= MAX_PROMPT_BYTES,
        "提示词 {} 字节越过上限",
        prompt.len()
    );
    assert!(
        prompt.contains("tail-stack-marker"),
        "尾部崩溃栈必须保留（截断方向写反了？）"
    );
    assert!(
        prompt.ends_with("tail-stack-marker\n"),
        "保尾部 ⇒ 最后一行必须是它：{:?}",
        prompt.chars().rev().take(80).collect::<String>()
    );
    assert!(
        !prompt.contains("HEAD-MARKER-0 "),
        "头部应当被丢掉（预算全花在尾部的证据）"
    );
}

/// 单行巨长（一行 1 MiB）也要 ≤ 上限，而且是**保尾部**。
#[test]
fn one_enormous_line_is_truncated_from_its_head() {
    let finished = LaunchFinished {
        killed: false,
        terminated_externally: false,
        id: "i-1".to_string(),
        session: "s-1".to_string(),
        outcome: LogOutcome::Crashed,
        exit_code: Some(1),
        uptime_ms: 0,
        failure: None,
    };
    let mut logs = pages::Logs::default();
    logs.lines.push(pages::Line {
        text: format!("BEGIN-{}", "y".repeat(1024 * 1024)),
        level: pages::Level::Error,
    });
    let prompt = build_prompt(Lang::ZhCn, &finished, &logs);
    assert!(prompt.len() <= MAX_PROMPT_BYTES);
    assert!(!prompt.contains("BEGIN-"), "巨长行的头部该被丢掉");
}

/// 事实齐全（实例 / 会话 / 退出码 / 结局 / 规则与置信度）+ 没有规则时说 `none`。
#[test]
fn the_prompt_carries_the_required_facts() {
    let finished = LaunchFinished {
        killed: false,
        terminated_externally: false,
        id: "i-9".to_string(),
        session: "s-9".to_string(),
        outcome: LogOutcome::Crashed,
        exit_code: Some(-1),
        uptime_ms: 1234,
        failure: None,
    };
    let logs = pages::Logs {
        instance: Some("生存档".to_string()),
        findings: vec![pages::Finding {
            rule: "mod.mixin_failure".to_string(),
            cause_key: "diagnose.cause.mod.mixin_failure".to_string(),
            severity: pages::Severity::Critical,
            confidence_band: pages::Confidence::of(70),
            confidence: 70,
            groups: BTreeMap::new(),
            system_text: None,
            action: None,
        }],
        ..pages::Logs::default()
    };
    let prompt = build_prompt(Lang::ZhCn, &finished, &logs);
    for fact in [
        "session: s-9",
        "instance_id: i-9",
        "instance_name: 生存档",
        "exit_code: -1",
        "outcome: Crashed",
        "rule=mod.mixin_failure confidence=70",
    ] {
        assert!(prompt.contains(fact), "缺 {fact:?}：{prompt}");
    }
    let empty = build_prompt(Lang::En, &finished, &pages::Logs::default());
    assert!(empty.contains("- none"), "没命中规则要显式写 none");
}

/// **AI 是 Port 的第一次真考**：AI 全关时，崩溃页模型与 `logs_model_for` **逐字段相同**，
/// 不展开侧栏、不起回合、按钮是禁用态（页脚那一块是唯一的新增）。
///
/// 抓得住：任何一处「AI 相关代码顺手改了崩溃页的 logs / 起了回合 / 展开侧栏」。
#[test]
fn ai_off_leaves_the_crash_report_untouched() {
    let mut app = app();
    // 出厂 `ai_saved` 就是「未配置」（enabled=false）；**不注入诊断**——M604 的崩溃页在实时
    // 崩溃时也只有实时行（诊断要用户手动打开会话才会来）。AI 关着不许自己把这条读取引进来。
    finish(&mut app, "s-1");

    let crash = app.crash.as_ref().expect("报告要在");
    let expected = crate::app::view::logs_model_for(&app.state, "s-1", app.lang());
    assert_eq!(crash.logs, expected, "崩溃页模型被 AI 路径改动了");
    assert!(
        !app.crash_diagnosis_requested.contains("s-1"),
        "AI 关着不许去问规则结论（那会改崩溃页的输出）"
    );
    assert_eq!(app.agent.rail, RailState::Collapsed, "AI 关着不许展开侧栏");
    assert!(user_messages(&app).is_empty(), "AI 关着不许起回合");
    assert_eq!(app.crash_action_state(), ActionState::Unconfigured);
}
