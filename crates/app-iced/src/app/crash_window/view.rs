//! 崩溃窗的**树**与出图夹具（M605 从 `crash_window.rs` 拆出：那边越 400 行硬线）。
//!
//! 判据与行为一字未改：`crash_view` 仍是 `pages::crash_report_view`（同一套组件）+ 页脚那颗
//! AI 按钮；`open_crash_fixture` 仍是 `ULL_CRASH_WINDOW=1` 的唯一入口。

use iced::{Element, Length};

use unlucky_presenter::dto::LogOutcome;

use crate::app::diag::diag;
use crate::app::message::Message;
use crate::app::state::App;
use crate::app::CRASH_WINDOW_SIZE;
use crate::pages;

use super::CrashWindow;

impl App {
    /// 崩溃窗的树：`pages/logs` 的诊断组件 + 页脚 AI 按钮 + 自绘标题栏（同一套外壳 chrome）。
    pub(in crate::app) fn crash_view(&self) -> Element<'_, Message> {
        let Some(crash) = self.crash.as_ref() else {
            note_missing_report();
            return iced::widget::Space::new().into();
        };
        // 崩溃窗没有左导航轨，而 `frame_metrics` 的输入是「含轨的窗口宽」⇒ 把轨宽补回去，
        // 页边距与正文列宽才和主窗同一套口径（不是另算一份几何）。
        let metrics = pages::layout::frame_metrics(
            pages::PaneKit::Single,
            crash.size.0 + pages::layout::rail_width(),
        );
        let page = pages::crash_report_view(&self.ui, metrics, &crash.logs, self.lang())
            .map(Message::Page);
        // M605：页脚那一颗 AI 按钮（两态 + 未配置）；页面树本身一行没改（复用而非复制）。
        let content: Element<'_, Message> = match self.crash_action_bar() {
            Some(bar) => iced::widget::column![
                page,
                pages::frame::divider(&self.ui).map(Message::Page),
                iced::widget::container(bar)
                    .width(Length::Fill)
                    .padding(iced::Padding::from([0.0, metrics.gutter])),
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
            None => page,
        };
        crate::shell::crash_window(
            &self.ui,
            self.crash_title(),
            self.options.force_state,
            content,
        )
    }

    /// 取证夹具（`ULL_CRASH_WINDOW=1`）：不真崩溃也能出「两窗同屏」的证据图。
    ///
    /// 产品路径零影响（变量不设时一个分支都不进）。内容用 `pages/logs` 的内嵌崩溃样例，
    /// 与真崩溃走**同一套**渲染组件。
    pub(in crate::app) fn open_crash_fixture(&mut self) {
        if self.crash.is_some() {
            return;
        }
        const SESSION: &str = "fixture:crash";
        diag!("[crash] fixture=ULL_CRASH_WINDOW session={SESSION}（取证专用，产品路径不设）");
        self.crash_opened.insert(SESSION.to_owned());
        // M605 出图：`ULL_CRASH_AI=analyze|analyzed|unconfigured`（产品路径不设）。三种态
        // 走的是**同一套**按钮判据（`crash_action_state`），种子只负责摆对输入。
        let mode = std::env::var("ULL_CRASH_AI").unwrap_or_else(|_| "analyze".to_string());
        if mode != "unconfigured" {
            self.ai_saved = pages::settings::ai::Snapshot {
                enabled: true,
                provider: pages::settings::ai::ProviderId::OpenAiCompatible,
                base_url: "http://127.0.0.1:8080/v1".to_string(),
                model: "fixture-model".to_string(),
                key_chars: 24,
                yolo: false,
                crash_auto_analyze: true,
            };
        }
        if mode == "analyzed" {
            self.crash_analyzed.insert(SESSION.to_owned());
        }
        diag!("[crash] fixture=ULL_CRASH_AI mode={mode} session={SESSION}");
        self.crash = Some(CrashWindow {
            session: SESSION.to_owned(),
            size: (CRASH_WINDOW_SIZE.width, CRASH_WINDOW_SIZE.height),
            logs: pages::logs_fixture_report(self.lang()),
            finished: unlucky_presenter::dto::LaunchFinished {
                killed: false,
                terminated_externally: false,
                id: "fixture".to_string(),
                session: SESSION.to_string(),
                outcome: LogOutcome::Crashed,
                exit_code: Some(1),
                uptime_ms: 0,
                failure: None,
            },
            analysis: super::super::crash_analysis::CrashAnalysis::default(),
        });
        self.pending_crash = true;
    }
}

/// 「崩溃窗身份在、内容没了」只记一条（`view` 每帧都跑）。
fn note_missing_report() {
    static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        diag!("[window] view crash: 身份在但没有报告内容 ⇒ 渲染空树（只记这一条）");
    }
}
