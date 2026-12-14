//! 全局通知条（M722）：`NoticeView` 上屏 + 「知道了」的关闭动作。
//!
//! 视觉**复用顶部提示条那一套**（`pages/update.rs::banner` 的容器形态）：整条容器吃
//! `SecondaryContainer` / `ErrorContainer`，标题 `LabelLarge` 强调、正文 `BodySmall`，
//! 右侧一颗文字按钮。没有新造色板、没有描边卡片、也没有把通知塞进 Toast——
//! Toast 是「刚才发生了什么」（TTL），通知条是「现在需要你看一眼」（用户点了才收）。
//!
//! ## 为什么组件是泛型
//!
//! 与组件库其余家族同一条契约（`app-iced-组件库契约.md` §2）：不 import `crate::app::Message`，
//! 关闭按钮的消息由调用方给。页面层因此只做一次 `.map`。
//!
//! ## 取证取样口（`#[cfg(test)]`）
//!
//! iced 0.14 的 `Element` 没有内省接口，所以「哪几条通知真的进了控件树」只能由画的那一段自己
//! 报出来：`render` 在测试构建里把 `NoticeView.id` 记进 thread-local，用例 `take_rendered()`
//! 读回。它证明的是「这条 id 被画了」，不是「像素出现在哪个坐标」（那只归截图）。

use iced::widget::{column, container, row, text};
use iced::{Alignment, Background, Border, Element, Length, Padding, Pixels};

use unlucky_design::color::Role;
use unlucky_design::icons::IconKind;
use unlucky_design::shape::ShapeScale;
use unlucky_design::spacing::Space;
use unlucky_design::typography::TypeRole;
use unlucky_i18n::{Catalog, Key};
use unlucky_presenter::dto::{
    NoticeLevel, NoticeView, ISOLATION_SWITCHED_CODE, LAUNCH_WARNING_CODE,
};

use crate::app::components::buttons::{self, Button};
use crate::icons;
use crate::theme::Ui;

/// 一条通知条的高度（与 `pages/update.rs` 的常规提示条同高）。
///
/// 高度**钉死**而不是由正文撑：页面的正文预算按 [`reserve_height`] 扣，条自己再长高就会
/// 出现「预算减了 64、实际占了 80」的错位（M357 的同一类问题）。
pub const BANNER_HEIGHT: f32 = 64.0;

/// `count` 条通知要占掉的正文高度（条 + 条间/条后间距）。
#[must_use]
pub fn reserve_height(ui: &Ui, count: usize) -> f32 {
    if count == 0 {
        return 0.0;
    }
    let spacing = ui.space(Space::X3);
    count as f32 * BANNER_HEIGHT + count as f32 * spacing
}

/// 一条通知 → 顶部横幅。
///
/// `on_dismiss` 只在「知道了」按钮上触发；通知没有别的动作（它说的是事实，不是菜单）。
pub fn banner<'a, M: Clone + 'a>(
    ui: &'a Ui,
    notice: &'a NoticeView,
    catalog: Catalog,
    on_dismiss: M,
) -> Element<'a, M> {
    #[cfg(test)]
    record(&notice.id);

    let (background, foreground, glyph, glyph_color) = match notice.level {
        NoticeLevel::Error => (
            Role::ErrorContainer,
            Role::OnErrorContainer,
            IconKind::Error,
            Role::OnErrorContainer,
        ),
        NoticeLevel::Warn | NoticeLevel::Info => (
            Role::SecondaryContainer,
            Role::OnSecondaryContainer,
            IconKind::Warn,
            Role::OnSecondaryContainer,
        ),
    };

    let title = title_of(notice, catalog);
    let mut lines = column![styled_text(
        ui,
        TypeRole::LabelLarge,
        true,
        title,
        ui.color(foreground),
    )]
    .spacing(ui.space(Space::X1))
    .width(Length::Fill);
    if !notice.body.is_empty() {
        lines = lines.push(styled_text(
            ui,
            TypeRole::BodySmall,
            false,
            notice.body.clone(),
            ui.color(foreground),
        ));
    }

    let icon = container(icons::view_at::<M>(
        glyph,
        ui.color(glyph_color),
        Space::X4.dp(),
    ))
    .width(Length::Fixed(Space::X8.dp()))
    .height(Length::Fixed(Space::X8.dp()))
    .align_x(Alignment::Center)
    .align_y(Alignment::Center);

    let dismiss = buttons::text(
        ui,
        Button::new(catalog.text(Key::NoticeDismiss), on_dismiss),
    );

    let content = row![icon, container(lines).width(Length::Fill), dismiss]
        .spacing(ui.space(Space::X3))
        .width(Length::Fill)
        .align_y(Alignment::Center);

    container(content)
        .width(Length::Fill)
        .height(Length::Fixed(BANNER_HEIGHT))
        .padding(Padding::from([ui.space(Space::X3), ui.space(Space::X4)]))
        .style(move |_theme| container::Style {
            background: Some(Background::Color(ui.color(background))),
            border: Border {
                radius: ui.radius(ShapeScale::Medium, 0.0),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

/// 标题：稳定码优先走目录；认不出的码 / 老事件照画 `title`（与 Toast 的键化同一手法）。
fn title_of(notice: &NoticeView, catalog: Catalog) -> String {
    match notice.key.as_deref() {
        Some(ISOLATION_SWITCHED_CODE) => catalog.text(Key::NoticeIsolationSwitched).to_string(),
        Some(LAUNCH_WARNING_CODE) => catalog.text(Key::NoticeLaunchWarning).to_string(),
        _ => notice.title.clone(),
    }
}

fn styled_text<'a, M: 'a>(
    ui: &Ui,
    role: TypeRole,
    emphasized: bool,
    content: String,
    color: iced::Color,
) -> Element<'a, M> {
    let style = if emphasized {
        ui.emphasized(role)
    } else {
        ui.style(role)
    };
    text(content)
        .size(style.size_px)
        .line_height(iced::widget::text::LineHeight::Absolute(Pixels(
            style.line_height_px,
        )))
        .font(ui.font_of(style))
        .color(color)
        .into()
}

#[cfg(test)]
thread_local! {
    static RENDERED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
fn record(id: &str) {
    RENDERED.with(|ids| ids.borrow_mut().push(id.to_string()));
}

/// **测试取样口**：取走自上次调用以来画过的通知 id（顺序 = 画树顺序）。
#[cfg(test)]
pub(crate) fn take_rendered() -> Vec<String> {
    RENDERED.with(|ids| std::mem::take(&mut *ids.borrow_mut()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserve_height_is_one_banner_plus_spacing() {
        let ui = Ui::new(
            unlucky_design::color::SchemeFlavor::Light,
            crate::theme::Families {
                text: "Segoe UI",
                display: "Segoe UI",
                mono: "Consolas",
            },
        );
        assert_eq!(reserve_height(&ui, 0), 0.0);
        assert_eq!(reserve_height(&ui, 1), BANNER_HEIGHT + Space::X3.dp());
        assert_eq!(
            reserve_height(&ui, 2),
            2.0 * (BANNER_HEIGHT + Space::X3.dp())
        );
    }
}
