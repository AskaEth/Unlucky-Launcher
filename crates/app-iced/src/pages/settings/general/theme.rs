//! 设置页「General → 主题」行：Ink / Silver / 跟随系统三档（M229）。
//!
//! 从 `general.rs` 拆出来的理由只有一条：加这三档之后那个文件 474 行（400 行硬线）。
//! 拆法是「整段搬走 + 一个 `pub(super) fn view` 入口」（起初叫 `row`，与 `iced::widget::row`
//! 撞名后改名）；搬出的函数体只改了「未选中态补 1px `OutlineVariant` 描边」这一处，
//! 目的是与同页语言行的 chip 同几何（复审 F2 之后两行才对齐）。
//!
//! 三档的语义：**Ink = 深色主方案、Silver = 浅色主方案**，落盘取值仍是 `appearance.theme_mode`
//! 的 `dark` / `light`；第三档「跟随系统」= `auto`，由系统深浅落到对应色板
//! （`BrandBoard::for_flavor`）。所以这里**不新增配置键**，旧配置读进来语义也一致。
//!
//! ## M488：这一枚 chip 现在也服务「数据目录」那一节（[`choice_chip`]）
//!
//! 数据目录的三档与主题的三档是同一种东西（一屏里的**互斥单选**），所以把 `chip` 写死的
//! `Message::Theme(mode)` 提成形参并改名 [`choice_chip`]，两份调用点共用同一份几何与样式闭包。
//! 这是**纯搬移**：`chip_style` 的 α / 角色 / 描边一个字没改，`THEME_MODES` 与 `mode_label` 不动，
//! 既有用例（含那条同时量两份 `chip_style` 的）原样通过。不做第三份手抄的理由：改一次 chip 的
//! 对比度就得改三处，而 `base_wiring.rs` 按文件数接线（`BASE.role()`）——复用之后仍只此一处。
//!
//! ⚠️ **本文件贴着 400 行硬线（`wc -l` 现算，别抄数字）**：再加逻辑请先拆出去，照 `language.rs`
//! 与 `data.rs` 的先例（一行一个 `pub(super) fn view`，`general.rs` 只负责顺序）。M501 就是这么做的：
//! 用例搬进了 `theme/tests.rs`——不是因为断言变多，而是为了给那枚 chip 的**禁用面**腾出那一支。

use iced::border::Radius;
use iced::widget::{button, column, container, row};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Theme as IcedTheme,
};

use unlucky_design::color::Role;
use unlucky_design::inkcat::metrics as chipbox;
use unlucky_design::spacing::Space;
use unlucky_design::typography::TypeRole;
use unlucky_i18n::catalog::{Catalog, Key};
use unlucky_presenter::prefs::ThemeMode;

use crate::app::components::interaction::{self, Interaction};
use crate::pages::{frame, Message};
use crate::theme::Ui;

/// 三档全序（Ink / Silver / 跟随系统）：`ThemeMode` 在 presenter，声明序是 `Auto/Light/Dark`，
/// 画出来的顺序按「深 → 浅 → 跟随」，所以这里另给一张表，不靠枚举声明序。
pub(super) const THEME_MODES: [ThemeMode; 3] = [ThemeMode::Dark, ThemeMode::Light, ThemeMode::Auto];

/// 主题行：标题 + 三档互斥 chip + 一句说明（排版与语言行同族）。
///
/// `forced`（M285）只往下递给 chip：`None` = 按观测态画（产品路径的常态）。
pub(super) fn view<'a>(
    ui: &'a Ui,
    catalog: &Catalog,
    mode: ThemeMode,
    forced: Option<Interaction>,
) -> Element<'a, Message> {
    let head = row![
        container(frame::text_role(
            ui,
            TypeRole::BodyMedium,
            false,
            catalog.text(Key::SettingsTheme),
            ui.color(Role::OnSurface),
        ))
        .width(Length::Fill)
        .align_y(Alignment::Center),
        frame::text_role(
            ui,
            TypeRole::LabelLarge,
            true,
            catalog.text(mode_label(mode)),
            ui.color(super::VALUE_ECHO),
        ),
    ]
    .width(Length::Fill)
    .align_y(Alignment::Center);

    let chips = row(THEME_MODES
        .iter()
        .map(|choice| {
            choice_chip(
                ui,
                catalog.text(mode_label(*choice)),
                *choice == mode,
                Message::Theme(*choice),
                forced,
            )
        })
        .collect::<Vec<_>>())
    .spacing(ui.space(Space::X1))
    .align_y(Alignment::Center);

    column![
        head,
        chips,
        frame::text_role(
            ui,
            TypeRole::BodySmall,
            false,
            catalog.text(Key::SettingsThemeHint),
            ui.color(Role::OnSurfaceVariant),
        ),
    ]
    .spacing(ui.space(Space::X1))
    .width(Length::Fill)
    .padding(Padding::from([ui.space(Space::X2), 0.0]))
    .into()
}

/// 一档主题的选项名（Ink / Silver / 跟随系统）。
fn mode_label(mode: ThemeMode) -> Key {
    match mode {
        ThemeMode::Dark => Key::SettingsThemeInk,
        ThemeMode::Light => Key::SettingsThemeSilver,
        ThemeMode::Auto => Key::SettingsThemeFollowSystem,
    }
}

/// 一枚 chip 该用的 `(内容色, 描边色)`：**选中**与**禁用**两条判据的唯一出口。
///
/// 为什么单独抽出来：文字控件（[`choice_chip`]）要具体色、样式闭包（[`chip_style`]）也要同一份。
/// 两处各算一遍的话「禁用色」就有了第二份实现 —— 而 M501 r1 复审的教训正是「传了
/// `Interaction::Disabled` 没人读」：chip 行在钉根帧与非钉根帧上 **0/17920** 差异。
///
/// 禁用取值与 `components/selection/paint/chip.rs:46-57` 的禁用支逐位相同（面状控件族：
/// `OnSurface`@38% 内容、`OnSurface`@12% 容器/描边，叠在**卡底**上，M234）。
fn chip_colors(ui: &Ui, selected: bool, forced: Option<Interaction>) -> (Color, Color) {
    if forced == Some(Interaction::Disabled) {
        return (
            interaction::disabled_content_over_role(ui, frame::BASE, Role::OnSurface, false),
            interaction::disabled_colors(ui, frame::BASE).0,
        );
    }
    let content = if selected {
        ui.color(Role::OnSecondaryContainer)
    } else {
        ui.color(Role::OnSurfaceVariant)
    };
    (content, ui.color(Role::OutlineVariant))
}

/// 一枚**可选中**的 chip（选中态 `SecondaryContainer`，未选中透明 + 1px `OutlineVariant`）。
///
/// 几何取规格卡的 chip（高 32、圆角 8，`inkcat::metrics::CHIP`）：这是**可并排的筛选**，
/// 不是主行动按钮，用 chip 档比语言行那枚 40 高药丸更贴规格卡。
///
/// M488 之前叫 `chip`，`on_press` 写死成 `Message::Theme(mode)`；现在由调用点给消息，于是主题三档
/// 与数据目录三档共用这一份（M501 起多了**禁用面**：内容/描边/选中底都由 [`chip_colors`] 与
/// `chip_style` 的 `state.is_disabled()` 一支决定，见模块文档）。
pub(super) fn choice_chip<'a>(
    ui: &'a Ui,
    text: &'a str,
    selected: bool,
    on_press: Message,
    forced: Option<Interaction>,
) -> Element<'a, Message> {
    choice_chip_opt(ui, text, selected, Some(on_press), forced)
}

/// 同 [`choice_chip`]，但允许**真的禁用**（`on_press = None` ⇒ 不挂 `on_press_maybe`，
/// 按 M3 禁用面画）。M740 启动页「记住上次」打开时，5 枚固定页 chip 走这条路：可见但不可点。
pub(super) fn choice_chip_opt<'a>(
    ui: &'a Ui,
    text: &'a str,
    selected: bool,
    on_press: Option<Message>,
    forced: Option<Interaction>,
) -> Element<'a, Message> {
    let box_ = chipbox::CHIP;
    let height = box_.height;
    let disabled = on_press.is_none();
    let forced = if disabled {
        Some(Interaction::Disabled)
    } else {
        forced
    };
    let (content_color, _) = chip_colors(ui, selected, forced);
    let stroke = crate::theme::STROKE_PX;
    let radius = ui.radius(box_.shape, height);

    let clickable: Element<'a, Message> = button(
        container(frame::text_role(
            ui,
            TypeRole::LabelLarge,
            selected,
            text,
            content_color,
        ))
        .align_y(Alignment::Center),
    )
    .height(height)
    .padding(Padding::from([0.0, chipbox::CHIP_PAD_X]))
    .style(chip_style(ui, selected, stroke, radius, forced))
    .on_press_maybe(on_press)
    .into();
    // A8（M536）：只多出 hover / pressed 的时间轴。几何（`chipbox::CHIP`）、静息色
    // （选中档 `SecondaryContainer` 实色 / 未选中档无底）、禁用面（`chip_colors`）与 `on_press`
    // 都没动；强制态（取证图）**不套**取样控件。
    if forced.is_none() {
        interaction::tracked(clickable, true)
    } else {
        clickable
    }
}

/// [`choice_chip`] 的样式闭包（抽成自由函数：单测要**直接**喂 `Hovered` / `Pressed` 两态）。
///
/// - **α 只从 [`Interaction`] 来**：hover 8% / pressed 10%（M3）。M284 之前两种态合并成一条
///   `matches!(status, Hovered | Pressed)` 分支、都叠 `StateLayer::Hover`，按下于是被压成 8%；
/// - **合成底是 [`frame::BASE`]**（M237：主题三档住在设置卡里，状态层叠卡底而不是画布）；
/// - **禁用**走 [`chip_colors`] 的 12%/38% 那一对（M501 r1 P1）。
fn chip_style<'a>(
    ui: &'a Ui,
    selected: bool,
    stroke: f32,
    radius: Radius,
    forced: Option<Interaction>,
) -> impl Fn(&IcedTheme, button::Status) -> button::Style + 'a {
    let (content_color, border_color) = chip_colors(ui, selected, forced);
    move |_theme, status| {
        let state = crate::pages::settings::resolve_state(forced, status);
        // 选中档位的底**也是**可交互的（M299）：走唯一入口 `selected_fill`——静息逐位等于
        // `SecondaryContainer`，hover / pressed 在它上面再叠一层状态层。
        //
        // 禁用**不叠状态层**（M501）：底换成面状控件族的 12% 容器，选中档因此从「满档
        // `SecondaryContainer`」变成「有容器的 12%」——与 `selection/paint/chip.rs` 的禁用支一致。
        let background = if state.is_disabled() {
            selected.then(|| Background::Color(interaction::disabled_colors(ui, frame::BASE).0))
        } else if selected {
            Some(Background::Color(interaction::selected_fill(
                ui,
                state,
                Role::OnSecondaryContainer,
                Role::SecondaryContainer,
            )))
        } else {
            interaction::layer_color(ui, state, Role::OnSurface, frame::BASE.role())
                .map(Background::Color)
        };

        button::Style {
            background,
            text_color: content_color,
            border: Border {
                color: border_color,
                width: if selected { 0.0 } else { stroke },
                radius,
            },
            shadow: Shadow::default(),
            snap: true,
        }
    }
}

#[cfg(test)]
#[path = "theme/tests.rs"]
mod tests;
