//! 主题行与那枚 chip 的用例（M501 从 `theme.rs` 搬出：那边加完禁用面就贴到 400 行硬线）。
//!
//! 搬的是**纯搬移**：断言一个字都没改，新增只有 `a_disabled_chip_paints_a_disabled_face`
//! （M501 r1 复审 P1 的守卫）。模块仍是 `theme::tests`（`#[path]` 只换文件位置），所以
//! 下面的 `use super::*` 与搬出去之前逐字相同。

use super::*;
use crate::app::components::interaction;
use unlucky_design::color::{SchemeFlavor, StateLayer};
use unlucky_design::typography::Platform;

use crate::theme::Families;

fn ui() -> Ui {
    Ui::with_platform(
        SchemeFlavor::Light,
        Platform::Windows,
        Families {
            text: "Segoe UI",
            display: "Segoe UI",
            mono: "Consolas",
        },
    )
}

fn solid(style: button::Style) -> Color {
    match style.background {
        Some(Background::Color(color)) => color,
        None => panic!("未选中态的 hover/pressed 必须叠状态层"),
        Some(other) => panic!("背景必须是实色，得到 {other:?}"),
    }
}

/// 三档 = 两块板 + 一种跟随，顺序是深 → 浅 → 跟随（换序会让「Ink 在最左」这条观感失守）。
#[test]
fn the_three_modes_are_ink_silver_and_follow_system() {
    assert_eq!(
        THEME_MODES,
        [ThemeMode::Dark, ThemeMode::Light, ThemeMode::Auto]
    );
    assert_eq!(mode_label(ThemeMode::Dark), Key::SettingsThemeInk);
    assert_eq!(mode_label(ThemeMode::Light), Key::SettingsThemeSilver);
    assert_eq!(mode_label(ThemeMode::Auto), Key::SettingsThemeFollowSystem);
}

/// hover(8%) 与 pressed(10%) 是**两档**，且各自逐值等于令牌表（把 10% 改成 11% 也会红）。
///
/// 抓得住：①回到 `matches!(status, Hovered | Pressed)` 合并分支（两色相等 ⇒ 第一条红）；
/// ②pressed 用 hover 的 α、或合成底被换回画布（第二、三条红）。
/// 抓不住：观感；**过渡中间帧**（forced 路径不套 `tracked`，`layer_color` 直落端点值）。
///
/// 底的角色取 `MaterialLayer::Card.surface_role()`（`frame::BASE` 就是它）：既盯住「叠的是卡底」
/// 这条语义，也不往 `settings/*.rs` 的接线点计数里多塞一次字面量（`pages/tests/base_wiring.rs`）。
fn assert_two_layers(ui: &Ui, style: impl Fn(&IcedTheme, button::Status) -> button::Style) {
    let theme = ui.theme();
    let hover = solid(style(&theme, button::Status::Hovered));
    let pressed = solid(style(&theme, button::Status::Pressed));

    assert_ne!(hover, pressed, "hover 与 pressed 必须是两档（8% / 10%）");
    let base = unlucky_design::elevation::MaterialLayer::Card.surface_role();
    assert_eq!(
        hover,
        ui.state_over(StateLayer::Hover, Role::OnSurface, base)
    );
    assert_eq!(
        pressed,
        ui.state_over(StateLayer::Pressed, Role::OnSurface, base)
    );
    assert!(
        style(&theme, button::Status::Active).background.is_none(),
        "静息态不叠状态层"
    );
}

#[test]
fn the_theme_chip_draws_pressed_darker_than_hover() {
    let ui = ui();
    assert_two_layers(
        &ui,
        chip_style(
            &ui,
            false,
            crate::theme::STROKE_PX,
            ui.radius(chipbox::CHIP.shape, chipbox::CHIP.height),
            None,
        ),
    );
}

/// **语言行那枚 chip**（`general::chip` 的 `chip_style`）同理：hover 8% / pressed 10%。
///
/// 为什么这条断言住在 `theme.rs` 而不是语言行自己的文件：M285 起语言行在
/// `general/language.rs`，它的 `chip_style` 声明成 `pub(super)`（`general` 子树可见），
/// 所以这里不必把它抬成 crate 面。
#[test]
fn the_language_chip_draws_pressed_darker_than_hover() {
    use super::super::language::chip_style as language_chip_style;

    let ui = ui();
    assert_two_layers(
        &ui,
        language_chip_style(
            &ui,
            false,
            ui.color(Role::OnSurfaceVariant),
            ui.color(Role::OutlineVariant),
            crate::theme::STROKE_PX,
            ui.radius(chipbox::CHIP.shape, chipbox::CHIP.height),
            None,
        ),
    );
}

/// 选中档位的四条：静息 = 实色容器、hover / pressed 各一档、都逐位等于令牌求值（M299）。
///
/// 抓得住：把选中支改回 `Some(ui.color(SecondaryContainer))`（= 选中就不响应）⇒ 全相等，前三条
/// 红；hover 与 pressed 同 α ⇒ 第四条红；合成底换成卡底以外的角色 ⇒ 后两条红。
fn assert_selected_layers(ui: &Ui, style: impl Fn(&IcedTheme, button::Status) -> button::Style) {
    let theme = ui.theme();
    let rest = solid(style(&theme, button::Status::Active));
    let hover = solid(style(&theme, button::Status::Hovered));
    let pressed = solid(style(&theme, button::Status::Pressed));

    assert_eq!(
        rest,
        ui.color(Role::SecondaryContainer),
        "选中静息 = 实色容器（不是满档状态层）"
    );
    assert_ne!(hover, rest, "选中 + hover 必须与静息不同");
    assert_ne!(pressed, rest, "选中 + pressed 必须与静息不同");
    assert_ne!(hover, pressed, "8% 与 10% 必须能区分");
    assert_eq!(
        hover,
        ui.state_over(
            StateLayer::Hover,
            Role::OnSecondaryContainer,
            Role::SecondaryContainer
        )
    );
    assert_eq!(
        pressed,
        ui.state_over(
            StateLayer::Pressed,
            Role::OnSecondaryContainer,
            Role::SecondaryContainer
        )
    );
}

/// **两个选中档位**（主题三档 / 语言三档）都跟态走，且走的是同一个入口。
///
/// 抓不住：像素（`DevDocs/artifacts/m299/settings-general-*-hover|pressed.png`，两枚 chip 都在
/// General 组）；也抓不住「自己抄了一份**正确**的叠层」——由 `selection/tests/single_entry.rs`
/// 的接线扫描负责。
#[test]
fn a_selected_mode_chip_reacts_to_hover_and_press() {
    use super::super::language::chip_style as language_chip_style;

    let ui = ui();
    assert_selected_layers(
        &ui,
        chip_style(
            &ui,
            true,
            crate::theme::STROKE_PX,
            ui.radius(chipbox::CHIP.shape, chipbox::CHIP.height),
            None,
        ),
    );
    assert_selected_layers(
        &ui,
        language_chip_style(
            &ui,
            true,
            ui.color(Role::OnSecondaryContainer),
            ui.color(Role::OutlineVariant),
            crate::theme::STROKE_PX,
            ui.radius(chipbox::CHIP.shape, chipbox::CHIP.height),
            None,
        ),
    );
}

/// **M536 站点 #2 / #3（语言行与主题行那两枚 chip）：同一个形，过渡与端点各测一次。**
///
/// 接线是同一条纪律：`forced.is_none()` 才套 `interaction::tracked`（强制态 = 取证图，不许有过渡
/// 中间帧）。端点（判据②）上面 `assert_two_layers` / `assert_selected_layers` 已逐值钉过，这里补
/// ①中途色 ≠ 两端任一 与 ③`NONE` 档一帧不订阅，并把「真造出来的那枚 chip 被取样控件包着」也钉住。
///
/// 变异证明：摘掉 `theme.rs` / `language.rs` 末尾那三行 `tracked` ⇒ 两条 `probe::wrapped` 红
/// （比 `Tree::tag`；数子节点抓不到——`button` 自己也带 1 个）；把静息色改成插值结果
/// （`background` 恒 `Some(..)`）⇒ 两条「静息端点 == `overlay_color(Enabled)`」红，且既有的
/// `assert_two_layers` 里那句「静息态不叠状态层」也红。
#[test]
fn both_chips_are_wired_into_the_interaction_sampler() {
    use unlucky_design::motion::MotionScale;

    use crate::pages::settings::interaction::probe;

    /// 一个站点的三判据（②端点 / ①中途 / ③`NONE`），`style` 是站点自己的样式闭包。
    fn assert_site(
        ui: &Ui,
        site: &str,
        style: impl Fn(&IcedTheme, button::Status) -> button::Style,
    ) {
        let theme = ui.theme();
        let base = unlucky_design::elevation::MaterialLayer::Card.surface_role();
        let rest = interaction::overlay_color(ui, Interaction::Enabled, Role::OnSurface, base)
            .map(Background::Color);
        let endpoint = interaction::overlay_color(ui, Interaction::Hovered, Role::OnSurface, base)
            .map(Background::Color);

        // ② 两个端点逐位等于唯一颜色入口。
        assert_eq!(
            style(&theme, button::Status::Active).background,
            rest,
            "{site}：判据② 静息端点必须逐位等于 `overlay_color(Enabled)`（两个都是 None）"
        );
        assert_eq!(
            style(&theme, button::Status::Hovered).background,
            endpoint,
            "{site}：判据② 悬停终点必须逐位等于 `overlay_color(Hovered)`"
        );

        // ① 中途色落在两端之间。
        let (frames, mid) = probe::during(
            Interaction::Hovered,
            MotionScale::STANDARD,
            probe::STEP_MS,
            || style(&theme, button::Status::Hovered).background,
        );
        assert!(
            frames,
            "{site}：STANDARD 档起跑之后必须订阅帧（判据③的反面）"
        );
        assert_ne!(mid, rest, "{site}：判据① 中途色不许等于静息端点");
        assert_ne!(mid, endpoint, "{site}：判据① 中途色不许等于悬停终点");

        // ③ `NONE` 档一帧不订阅，当拍就是终点。
        let (frames, instant) = probe::during(
            Interaction::Hovered,
            MotionScale::NONE,
            probe::STEP_MS,
            || style(&theme, button::Status::Hovered).background,
        );
        assert!(!frames, "{site}：判据③ `MotionScale::NONE` 一帧都不许订阅");
        assert_eq!(instant, endpoint, "{site}：NONE 档当拍就是终点（逐位）");
    }

    let ui = ui();
    let chip_radius = ui.radius(chipbox::CHIP.shape, chipbox::CHIP.height);

    assert_site(
        &ui,
        "主题三档 #3",
        chip_style(&ui, false, crate::theme::STROKE_PX, chip_radius, None),
    );
    assert_site(
        &ui,
        "语言三档 #2",
        super::super::language::chip_style(
            &ui,
            false,
            ui.color(Role::OnSurfaceVariant),
            ui.color(Role::OutlineVariant),
            crate::theme::STROKE_PX,
            chip_radius,
            None,
        ),
    );

    // 接线：两枚 chip 的真元素都必须**就是**那块取样控件（`probe::wrapped` 比 `Tree::tag`）。
    assert!(
        probe::wrapped(&choice_chip(
            &ui,
            "Ink",
            false,
            crate::pages::Message::Action(crate::pages::Action::OpenLogs),
            None,
        )),
        "主题三档那枚 chip 必须被 `interaction::tracked` 包着"
    );
    assert!(
        probe::wrapped(&super::super::language::chip(
            &ui,
            "English",
            false,
            unlucky_i18n::LangChoice::System,
            None,
        )),
        "语言三档那枚 chip 必须被 `interaction::tracked` 包着"
    );
}

/// **M501 r1 P1：`Some(Interaction::Disabled)` 必须真的换掉内容、描边与选中容器的底色。**
///
/// 为什么这条要在像素之外先红一次：`Interaction::Disabled` **不叠状态层**（`Interaction::layer()`
/// 是 `None`），内容/描边若不显式换，禁用与静息**逐位相同** ⇒ chip 就成了「看着能点、点了一点反应
/// 都没有」的控件。r1 复审正是用像素量到钉根帧与非钉根帧的 chip 行 **0/17920**。
///
/// 变异证明：删掉 [`chip_colors`] 的 `if forced == Some(Interaction::Disabled)` 那一支 ⇒ 第二、四
/// 条红（内容色回落 `OnSurfaceVariant`、描边回落 `OutlineVariant`）；删掉 `chip_style` 的
/// `state.is_disabled()` 支 ⇒ 第六条红（选中 + 禁用仍是满档 `SecondaryContainer`）。
#[test]
fn a_disabled_chip_paints_a_disabled_face() {
    let ui = ui();
    let theme = ui.theme();
    let radius = ui.radius(chipbox::CHIP.shape, chipbox::CHIP.height);
    let style = |selected, forced| {
        chip_style(&ui, selected, crate::theme::STROKE_PX, radius, forced)(
            &theme,
            button::Status::Active,
        )
    };

    let enabled = style(false, None);
    let disabled = style(false, Some(Interaction::Disabled));
    assert_eq!(
        enabled.text_color,
        ui.color(Role::OnSurfaceVariant),
        "静息内容色仍是 OnSurfaceVariant（下面那几条因此不是同义反复）"
    );
    assert_ne!(
        disabled.text_color, enabled.text_color,
        "传了 Disabled 内容色必须变（面状控件族 @38%）"
    );
    assert_eq!(
        disabled.text_color,
        interaction::disabled_content_over_role(&ui, frame::BASE, Role::OnSurface, false)
    );
    assert_ne!(
        disabled.border.color, enabled.border.color,
        "传了 Disabled 描边必须变（面状控件族 @12%）"
    );
    assert_eq!(
        disabled.border.color,
        interaction::disabled_colors(&ui, frame::BASE).0
    );

    // 选中档 + 禁用：底不再是满档 `SecondaryContainer`（与 `selection/paint/chip.rs` 同口径）。
    assert_eq!(
        style(true, None).background,
        Some(Background::Color(ui.color(Role::SecondaryContainer))),
        "选中 + 可用仍必须是满档容器（禁用那一支不许污染它）"
    );
    assert_ne!(
        style(true, Some(Interaction::Disabled)).background,
        Some(Background::Color(ui.color(Role::SecondaryContainer))),
        "选中 + 禁用不许画满档选中容器"
    );
}
