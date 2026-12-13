//! 崩溃页页脚那颗 AI 按钮（两态 + 未配置）与「分析没能开始」的可展开提示。
//!
//! 从 `crash_analysis.rs` 拆出来的唯一理由是 400 行硬线。判据留在 `super`（`ActionState` /
//! `on_crash_assistant`），这里只负责画。

use iced::{Element, Length};

use unlucky_design::color::Role;
use unlucky_design::spacing::Space;
use unlucky_design::typography::TypeRole;
use unlucky_i18n::catalog::{Catalog, Key};

use crate::app::components::buttons::{self, Button};
use crate::app::message::Message;
use crate::app::state::App;
use crate::pages::frame::text_role_owned;
use crate::theme::Ui;

use super::ActionState;

impl App {
    /// 崩溃页那颗按钮（两态共用一颗；未配置时禁用）。
    ///
    /// 为什么按钮画在**页脚**而不是 `pages::Header::action`：崩溃页的树是 `pages::Message`，
    /// 而这条消息的落点是 `app` 层（它要起 agent 回合 / 导航路由）。页脚由
    /// [`App::crash_view`](super::super::crash_window) 组合，页面树一行都不改（M604 的「复用而非
    /// 复制」照样成立：诊断卡 / 日志卡仍是同一个 `pages::crash_report_view`）。
    pub(in crate::app) fn crash_action_bar(&self) -> Option<Element<'_, Message>> {
        self.crash.as_ref()?;
        let catalog = Catalog::of(self.lang());
        let left = self.crash_notice_block(catalog);
        let action: Element<'_, Message> = match self.crash_action_state() {
            // 说明放在按钮**左边**而不是下面：页脚高度与「有按钮」那一档一致，
            // 页脚不会把下面的日志卡再挤掉 24px。
            ActionState::Unconfigured => iced::widget::row![
                text_role_owned(
                    ui(self),
                    TypeRole::BodySmall,
                    false,
                    catalog.text(Key::CrashAiNotConfigured).to_string(),
                    ui(self).color(Role::OnSurfaceVariant),
                )
                .map(Message::Page),
                buttons::filled(
                    ui(self),
                    Button::disabled(catalog.text(Key::CrashAiAnalyze))
                ),
            ]
            .align_y(iced::Alignment::Center)
            .spacing(ui(self).space(Space::X2))
            .into(),
            ActionState::Analyze => iced::widget::column![buttons::filled(
                ui(self),
                Button::new(catalog.text(Key::CrashAiAnalyze), Message::CrashAssistant),
            )]
            .into(),
            ActionState::Open => iced::widget::column![buttons::tonal(
                ui(self),
                Button::new(catalog.text(Key::AgentOpen), Message::CrashAssistant),
            )]
            .into(),
        };

        let row = iced::widget::row![iced::widget::container(left).width(Length::Fill), action]
            .align_y(iced::Alignment::Center)
            .spacing(ui(self).space(Space::X4));
        let mut block = iced::widget::column![row].spacing(ui(self).space(Space::X2));
        if let Some(detail) = self.crash_notice_detail(catalog) {
            block = block.push(detail);
        }
        Some(
            iced::widget::container(block)
                .width(Length::Fill)
                .padding(iced::Padding::from([12.0, 0.0]))
                .into(),
        )
    }

    /// 失败提示的「展开 / 收起」入口（只有失败时才有）。
    fn crash_notice_block<'a>(&'a self, catalog: Catalog) -> Element<'a, Message> {
        let Some(crash) = self.crash.as_ref() else {
            return iced::widget::Space::new().into();
        };
        if crash.analysis.notice.is_none() {
            return iced::widget::Space::new().into();
        }
        let toggle = if crash.analysis.notice_open {
            catalog.text(Key::CrashAiHideFailure)
        } else {
            catalog.text(Key::CrashAiShowFailure)
        };
        iced::widget::row![
            text_role_owned(
                ui(self),
                TypeRole::BodySmall,
                false,
                catalog.text(Key::CrashAiFailed).to_string(),
                ui(self).color(Role::OnSurfaceVariant),
            )
            .map(Message::Page),
            buttons::text(ui(self), Button::new(toggle, Message::CrashToggleFailure)),
        ]
        .align_y(iced::Alignment::Center)
        .spacing(ui(self).space(Space::X2))
        .into()
    }

    /// 展开态的失败原因（一句话，已由 `CrashNotice::text` 按语言求）。
    fn crash_notice_detail<'a>(&'a self, catalog: Catalog) -> Option<Element<'a, Message>> {
        let crash = self.crash.as_ref()?;
        if !crash.analysis.notice_open {
            return None;
        }
        let notice = crash.analysis.notice?;
        Some(
            text_role_owned(
                ui(self),
                TypeRole::BodySmall,
                false,
                notice.text(catalog).to_string(),
                ui(self).color(Role::OnSurfaceVariant),
            )
            .map(Message::Page),
        )
    }
}

/// 设置页之外唯一一处 `&Ui` 的取法（`App::ui` 字段）。
fn ui(app: &App) -> &Ui {
    &app.ui
}
