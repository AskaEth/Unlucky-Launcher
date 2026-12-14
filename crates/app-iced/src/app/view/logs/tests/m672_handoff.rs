//! M672 r1：收尾交接由页面发起（`launch_ends` 唯一漏斗 → `OpenLogSession`）。
//!
//! 用 recorder 后端只记账、不回事件：断言的是「有没有把命令发出去」，不是页面画成什么样。
//! 三条：①实时看 B、B 收尾、A 仍在跑 ⇒ 发 `OpenLogSession(A)`；②看历史 ⇒ 不发；
//! ③目标在派发前也结束 ⇒ pending 被清、不发。

use std::cell::RefCell;
use std::rc::Rc;

use unlucky_design::color::SchemeFlavor;
use unlucky_i18n::Lang;
use unlucky_presenter::dto::{
    AppCommand, AppEvent, Backend, CoreEvent, LaunchFinished, LiveLogBatch, LogLevel, LogLine,
    LogOutcome, LogSession,
};
use unlucky_presenter::settings_bridge::SettingsBridge;
use unlucky_presenter::state::AppState;

use crate::app::state::App;
use crate::cli::Options;
use crate::theme::Families;

use super::super::logs_model;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

const A: &str = "s-1101-2201";
const B: &str = "s-1101-2202";
const H: &str = "s-1101-1801";

#[derive(Debug, Default)]
struct Recorder {
    dispatched: Rc<RefCell<Vec<AppCommand>>>,
    seeded: Vec<AppEvent>,
}

impl Backend for Recorder {
    fn drain_events(&mut self) -> Vec<AppEvent> {
        std::mem::take(&mut self.seeded)
    }

    fn dispatch(&mut self, command: AppCommand) {
        self.dispatched.borrow_mut().push(command);
    }
}

fn running(id: &str) -> LogSession {
    LogSession {
        id: id.to_string(),
        instance: "开发测试".to_string(),
        when: String::new(),
        outcome: LogOutcome::Ok,
        stopped: false,
        terminated_externally: false,
        running: true,
        duration_secs: 0,
    }
}

fn batch(session: &str, text: &str) -> AppEvent {
    AppEvent::Core(CoreEvent::LogAppended(LiveLogBatch {
        session: session.to_string(),
        lines: vec![LogLine {
            text: text.to_string(),
            level: LogLevel::Info,
        }],
        running: true,
    }))
}

fn finished(session: &str) -> AppEvent {
    AppEvent::Core(CoreEvent::LaunchFinished(LaunchFinished {
        id: "dev".to_string(),
        session: session.to_string(),
        outcome: LogOutcome::Ok,
        exit_code: Some(0),
        uptime_ms: 1_000,
        failure: None,
        killed: false,
        terminated_externally: false,
    }))
}

fn app_with(seed: Vec<AppEvent>) -> (App, Rc<RefCell<Vec<AppCommand>>>) {
    let recorded = Rc::new(RefCell::new(Vec::new()));
    let backend = Recorder {
        dispatched: Rc::clone(&recorded),
        seeded: seed,
    };
    let app = App::with_presenter(
        Options::default(),
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(backend),
        SettingsBridge::memory_only(),
    );
    (app, recorded)
}

/// 两场并跑（A 先、B 后），页面跟 B：host 的列表「新→旧」给，app 内部存启动顺序。
fn two_running_page_b() -> Vec<AppEvent> {
    vec![
        AppEvent::Core(CoreEvent::LogSessionsChanged(vec![running(B), running(A)])),
        batch(B, "[21:01] B one"),
    ]
}

#[test]
fn finishing_the_watched_run_dispatches_open_on_the_most_recent_run() {
    let (mut app, recorded) = app_with({
        let mut seed = two_running_page_b();
        seed.push(finished(B));
        seed
    });
    app.pump();
    assert_eq!(
        *recorded.borrow(),
        vec![AppCommand::OpenLogSession(A.to_string())],
        "页面实时看 B、B 收尾 ⇒ 发 OpenLogSession(A)"
    );
}

#[test]
fn finishing_a_run_while_history_is_shown_dispatches_nothing() {
    let (mut app, recorded) = app_with({
        let mut seed = two_running_page_b();
        seed.push(AppEvent::Core(CoreEvent::LogSessionOpened(H.to_string())));
        seed.push(finished(B));
        seed
    });
    app.pump();
    assert!(recorded.borrow().is_empty(), "看历史时收尾不许切场");
}

#[test]
fn a_target_that_ends_before_dispatch_is_dropped_without_a_command() {
    let (mut app, recorded) = app_with({
        let mut seed = two_running_page_b();
        seed.push(finished(B));
        seed.push(finished(A));
        seed
    });
    app.pump();
    assert!(recorded.borrow().is_empty(), "目标先结束 ⇒ 不发命令");
    assert_eq!(app.state.take_log_handoff(), None, "pending 必须被清掉");
}

/// **M672 C2 可见半边**：运行中行在选择器里用专属文案，页头 live、选中项同源。
///
/// 抓得住：`logs_model` 忘了把 `LogSession.running` 传给 `Session::running()`（行文案退回空的
/// `when`）、或运行中行的空 `when`/占位结局被拼进页头（显示成「实例 ·  · 正常」）。
#[test]
fn a_running_row_uses_the_running_label_and_keeps_the_header_live() {
    let mut state = AppState::new();
    state.apply_core(CoreEvent::LogSessionsChanged(vec![LogSession {
        id: "s-running".to_string(),
        instance: "开发测试".to_string(),
        when: String::new(),
        outcome: LogOutcome::Ok,
        stopped: false,
        terminated_externally: false,
        running: true,
        duration_secs: 0,
    }]));
    state.apply_core(CoreEvent::LogAppended(LiveLogBatch {
        session: "s-running".to_string(),
        lines: vec![line("[20:01] boot", LogLevel::Info)],
        running: true,
    }));

    let zh = logs_model(&state).with_status(Lang::ZhCn);
    assert!(zh.live, "页头必须走「正在运行」");
    assert_eq!(zh.selected.as_deref(), Some("s-running"));
    let row = zh
        .sessions
        .iter()
        .find(|session| session.id == "s-running")
        .expect("运行中行在选择器里");
    assert!(row.running);
    assert!(row.label.contains("运行中"), "zh label={:?}", row.label);
    assert!(!row.label.contains("正常"), "不许拿占位结局拼句子");

    let en = logs_model(&state).with_status(Lang::En);
    let row = en
        .sessions
        .iter()
        .find(|session| session.id == "s-running")
        .expect("运行中行在选择器里");
    assert!(row.label.contains("running"), "en label={:?}", row.label);
}

fn line(text: &str, level: LogLevel) -> LogLine {
    LogLine {
        text: text.to_string(),
        level,
    }
}
