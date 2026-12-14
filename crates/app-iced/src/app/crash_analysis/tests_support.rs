//! `crash_analysis` 两条测试线（判据 / 提示词）共用的夹具。
//!
//! 单独一个模块是唯一原因：`tests.rs` 一度 521 行，越过 400 硬线。本文件只放构造器与非断言
//! 辅助函数，断言各自留在 [`super::tests`] 与 [`super::prompt_tests`]。

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use unlucky_design::color::SchemeFlavor;
use unlucky_presenter::dto::{
    AppCommand, AppEvent, Backend, ChatRole, Diagnosis, DiagnosisReport, DiagnosisSeverity,
    LaunchFinished, LogOutcome,
};
use unlucky_presenter::mock::MockBackend;
use unlucky_presenter::settings_bridge::SettingsBridge;

use crate::app::state::presenter::transport::Script;
use crate::app::state::presenter::AgentHost;
use crate::app::state::App;
use crate::cli::Options;
use crate::pages;
use crate::theme::Families;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

/// 注入后端的 App（不碰真实 provider：脚本化 rig 与产品路径共用同一个提交漏斗）。
pub(super) fn app_with(backend: Box<dyn Backend>) -> App {
    let mut app = App::with_presenter(
        Options::default(),
        FAMILIES,
        SchemeFlavor::Light,
        backend,
        SettingsBridge::memory_only(),
    );
    app.agent_host = AgentHost::with_script(Script::Qa);
    app
}

/// 默认 App（mock 后端）。
pub(super) fn app() -> App {
    app_with(Box::new(MockBackend::new()))
}

/// 一份「已配置」的 AI 快照（`crash_auto_analyze` 由参数给）。
pub(super) fn configured(le: bool) -> pages::settings::ai::Snapshot {
    pages::settings::ai::Snapshot {
        enabled: true,
        provider: pages::settings::ai::ProviderId::OpenAiCompatible,
        base_url: "http://127.0.0.1:8080/v1".to_string(),
        model: "deepseek-chat".to_string(),
        key_chars: 32,
        yolo: false,
        crash_auto_analyze: le,
    }
}

/// 记录派发了什么的空后端（不起事件，于是 `dispatch → pump` 不会回头改状态）。
#[derive(Default)]
pub(super) struct Recorder {
    pub(super) commands: Arc<Mutex<Vec<AppCommand>>>,
}

impl Backend for Recorder {
    fn drain_events(&mut self) -> Vec<AppEvent> {
        Vec::new()
    }

    fn dispatch(&mut self, command: AppCommand) {
        self.commands.lock().expect("lock").push(command);
    }
}

/// 一条诊断结论（`rule` 为空 = 没命中规则，仍是一条「已到」的报告）。
pub(super) fn diagnosis(session: &str, rule: &str, confidence: u8) -> DiagnosisReport {
    DiagnosisReport {
        session: session.to_string(),
        diagnosis: Diagnosis {
            rule: rule.to_string(),
            cause_key: if rule.is_empty() {
                String::new()
            } else {
                format!("diagnose.cause.{rule}")
            },
            severity: DiagnosisSeverity::Warning,
            confidence,
            groups: BTreeMap::new(),
            system_text: None,
            fix: None,
        },
    }
}

/// 往 presenter 快照里塞一条崩溃收尾再刷新（与真 host 的回流同一条路）。
pub(super) fn finish(app: &mut App, session: &str) {
    app.state.launch_ends = app.state.launch_ends.saturating_add(1);
    app.state.last_launch_end = Some(Box::new(LaunchFinished {
        killed: false,
        terminated_externally: false,
        id: "i-1".to_string(),
        session: session.to_string(),
        outcome: LogOutcome::Crashed,
        exit_code: Some(1),
        uptime_ms: 40_000,
        failure: None,
    }));
    app.refresh_view();
}

/// 会话里所有**用户**消息（起没起过回合的判据）。
pub(super) fn user_messages(app: &App) -> Vec<String> {
    app.agent_host
        .rail()
        .messages
        .iter()
        .filter(|message| message.role == ChatRole::User)
        .map(|message| message.text.clone())
        .collect()
}
