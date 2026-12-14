//! `appearance::section` 的单测（M299 从 `mod.rs` 纯搬移，守 400 行硬线）。
//!
//! 判据与注释一字未动，只是**换文件**：`mod.rs` 加了一条「选中的档位跟态走」之后到 438 行。
//! 模块路径仍是 `appearance::section::tests`（`mod.rs` 里改成 `mod tests;`），`super::*` 拿到的
//! 还是 `appearance::section`。

use super::*;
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

/// hover(8%) 与 pressed(10%) 是**两档**，且各自逐值等于令牌表（把 10% 改成 11% 也会红）。
///
/// 抓得住：①回到 `matches!(status, Hovered | Pressed)` 合并分支（两色相等 ⇒ 第一条红）；
/// ②pressed 用 hover 的 α、或合成底被换回画布（第二、三条红）。
/// 抓不住：观感；**过渡中间帧**（forced 路径不套 `tracked`，`layer_color` 直落端点值）。
///
/// 底的角色取 `MaterialLayer::Card.surface_role()`（`frame::BASE` 就是它）：既盯住「叠的是卡底」
/// 这条语义，也不往 `settings/*.rs` 的接线点计数里多塞一次字面量（`pages/tests/base_wiring.rs`）。
#[test]
fn the_choice_button_draws_pressed_darker_than_hover() {
    let ui = ui();
    let style = choice_style(
        &ui,
        false,
        ui.color(Role::OnSurfaceVariant),
        ui.radius(ShapeScale::Full, ui.metrics().control_height),
        None,
    );
    let theme = ui.theme();
    let hover = solid(style(&theme, button::Status::Hovered));
    let pressed = solid(style(&theme, button::Status::Pressed));

    assert_ne!(hover, pressed, "hover 与 pressed 必须是两档（8% / 10%）");
    let base = MaterialLayer::Card.surface_role();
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

/// **选中的档位也跟态走**（M299）：底是实色 `SecondaryContainer`，状态层叠在它上面。
///
/// 抓得住：①把选中支改回 `Some(ui.color(SecondaryContainer))`（= 选中就不响应）⇒ hover /
/// pressed 都等于静息，前三条红；②hover 与 pressed 同 α ⇒ 第四条红；③合成底被换掉 ⇒ 后两条
/// 逐值断言红。
/// 抓不住：像素（`DevDocs/artifacts/m299/settings-appearance-*-hover|pressed.png`，`--force-state`
/// 经 `settings::view` → `appearance::section` 的 `forced`）；也抓不住「自己抄了一份**正确**的
/// 叠层」——由 `selection/tests/single_entry.rs` 的接线扫描负责。
#[test]
fn a_selected_choice_reacts_to_hover_and_press() {
    let ui = ui();
    let style = choice_style(
        &ui,
        true,
        ui.color(Role::OnSecondaryContainer),
        ui.radius(ShapeScale::Full, ui.metrics().control_height),
        None,
    );
    let theme = ui.theme();
    let rest = solid(style(&theme, button::Status::Active));
    let hover = solid(style(&theme, button::Status::Hovered));
    let pressed = solid(style(&theme, button::Status::Pressed));

    assert_eq!(
        rest,
        ui.color(Role::SecondaryContainer),
        "选中静息 = 实色容器"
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

/// **M537 / A8：外观互斥按钮接上取样控件**（三判据 + 接线）。
///
/// 这一处读的是**两条入口**：选中支 [`interaction::selected_fill`]（静息 = 实色
/// `SecondaryContainer`），未选中支 [`interaction::layer_color`]（静息 = `None`）。三判据钉在
/// **未选中支**（那一支的端点就是 `overlay_color`，可以逐位比），选中支只钉「端点没动 + 中途
/// 落在两端之间」——M537 只加时间轴，不动静息色。
///
/// 变异证明（各自单列，报告里贴了红句）：
/// - 摘掉 `choice` 末尾那三行 `interaction::tracked` ⇒ 最后那条 `wrapped` 红；
/// - 把未选中支的静息换成插值结果 ⇒ 判据②第一句红（`Some(..)` vs `None`）。
///
/// 抓不住：像素与观感；也抓不住「真 `draw` 里压没压栈」（那半条链见
/// `components/navigation/hover_coverage.rs` 的模块文档）。
#[test]
fn the_choice_button_is_wired_into_the_interaction_sampler() {
    use crate::app::components::interaction::{overlay_color, Interaction};
    use crate::app::components::navigation::hover_coverage::{during, wrapped, STEP_MS};
    use unlucky_design::motion::MotionScale;

    let ui = ui();
    let base = MaterialLayer::Card.surface_role();
    let ink = ui.color(Role::OnSurfaceVariant);
    let radius = ui.radius(ShapeScale::Full, ui.metrics().control_height);
    let theme = ui.theme();
    let background = |forced: Option<Interaction>, status: button::Status| {
        choice_style(&ui, false, ink, radius, forced)(&theme, status).background
    };

    // 判据②：两个端点逐位等于唯一颜色入口。
    let (_, rest) = during(Interaction::Enabled, MotionScale::STANDARD, STEP_MS, || {
        background(None, button::Status::Active)
    });
    assert_eq!(
        rest,
        overlay_color(&ui, Interaction::Enabled, Role::OnSurface, base).map(Background::Color),
        "判据②：未选中支的静息端点必须逐位等于 `overlay_color(Enabled)`（两个都是 None）"
    );
    let endpoint = overlay_color(&ui, Interaction::Hovered, Role::OnSurface, base);
    let (_, hover) = during(Interaction::Hovered, MotionScale::STANDARD, 100.0, || {
        background(None, button::Status::Hovered)
    });
    assert_eq!(
        hover,
        endpoint.map(Background::Color),
        "判据②：未选中支的悬停端点必须逐位等于 `overlay_color(Hovered)`（8% 叠卡底）"
    );

    // 判据①：中途色两端都不是。
    let (frames, mid) = during(Interaction::Hovered, MotionScale::STANDARD, STEP_MS, || {
        background(None, button::Status::Hovered)
    });
    assert!(frames, "STANDARD 档起跑之后必须订阅帧（判据③的反面）");
    assert_ne!(mid, rest, "判据①：中途色不许等于静息端点");
    assert_ne!(
        mid,
        endpoint.map(Background::Color),
        "判据①：中途色不许等于悬停终点（那就是硬切）"
    );

    // 判据③：`NONE` 档一帧不订阅，当拍就是终点。
    let (frames, instant) = during(Interaction::Hovered, MotionScale::NONE, STEP_MS, || {
        background(None, button::Status::Hovered)
    });
    assert!(!frames, "判据③：`MotionScale::NONE` 一帧都不许订阅");
    assert_eq!(
        instant,
        endpoint.map(Background::Color),
        "NONE 档当拍就是终点（逐位）"
    );

    // 选中支：静息实色没动，中途照样落在两端之间（只接时间轴，不改端点口径）。
    let selected_rest = choice_style(
        &ui,
        true,
        ui.color(Role::OnSecondaryContainer),
        radius,
        None,
    )(&theme, button::Status::Active)
    .background;
    assert_eq!(
        selected_rest,
        Some(Background::Color(ui.color(Role::SecondaryContainer))),
        "前提：选中支静息 = `selected_fill` 的实色端点（不是 `overlay_color`）"
    );
    let selected_hover = choice_style(
        &ui,
        true,
        ui.color(Role::OnSecondaryContainer),
        radius,
        None,
    )(&theme, button::Status::Hovered)
    .background;
    let (_, selected_mid) = during(Interaction::Hovered, MotionScale::STANDARD, STEP_MS, || {
        choice_style(
            &ui,
            true,
            ui.color(Role::OnSecondaryContainer),
            radius,
            None,
        )(&theme, button::Status::Hovered)
        .background
    });
    assert_ne!(
        selected_mid, selected_rest,
        "判据①（选中支）：中途色不许等于静息实色"
    );
    assert_ne!(
        selected_mid, selected_hover,
        "判据①（选中支）：中途色不许等于悬停终点"
    );

    // 接线：真造一枚互斥按钮，它必须**就是**取样控件（`Tree::tag` 比较）。
    let element = choice(&ui, "跟随系统", false, Change::BgEnabled(true), None);
    assert!(
        wrapped(&element),
        "互斥按钮必须被 `interaction::tracked` 包着（摘掉包装 ⇒ 根控件的 tag 换成 button 自己的）"
    );
    // 强制态（取证图）**不套**：`--force-state` 的图里不许有过渡中间帧。
    let forced = choice(
        &ui,
        "跟随系统",
        false,
        Change::BgEnabled(true),
        Some(Interaction::Hovered),
    );
    assert!(
        !wrapped(&forced),
        "`forced.is_none()` 是门：取证图的强制态不许套取样控件"
    );
}

// ---------------------------------------------------------------------------
// M540：预设色块的描边换色
// ---------------------------------------------------------------------------

/// **M540：色块描边的换色是过渡，不是实色跳变**（颜色三判据）。
///
/// 未选中色块的描边：静息 `OutlineVariant`、hover / pressed 提到 `OnSurface`。选中色块两态都是
/// `OnSurface`（**加粗**才是选中信号，颜色不随 hover 变）——所以三判据只落在未选中那一支上，
/// 选中支只钉「端点没动」，免得读成「这一支漏了」。
///
/// 这一处与选择控件族的差别：色块**没有状态层底色**（换的只是描边颜色），所以它走
/// `layer::current()` 而不是 `layer_color`；但读的是**同一条** `Layer`。
///
/// 变异证明（报告里贴了红句）：把 `ring_color` 改成 `ui.color(ring_role(..))`（当态端点）⇒
/// 判据①红；摘掉 `swatch` 末尾那枚 `interaction::tracked` ⇒ 判据①红 + `sites::SITES` 计数红。
#[test]
fn the_accent_swatch_ring_fades_instead_of_snapping() {
    use crate::app::components::navigation::hover_coverage::{during, STEP_MS};
    use unlucky_design::motion::MotionScale;

    let ui = ui();
    let rest = ui.color(Role::OutlineVariant);
    let lifted = ui.color(Role::OnSurface);
    let ring =
        |selected: bool, status: button::Status| super::accent::ring_color(&ui, selected, status);

    // 未包装路径（没有取样控件时）：逐位等于 M250 的旧口径——取证/未接线路径一像素不变。
    assert_eq!(
        ring(false, button::Status::Active),
        rest,
        "静息 = OutlineVariant"
    );
    assert_eq!(
        ring(false, button::Status::Hovered),
        lifted,
        "hover = OnSurface"
    );
    assert_eq!(
        ring(false, button::Status::Pressed),
        lifted,
        "pressed 与 hover 同色（A1 只分「抬起 / 静息」两档）"
    );
    assert_eq!(
        ring(true, button::Status::Active),
        lifted,
        "选中色块静息就是 OnSurface"
    );
    assert_eq!(
        ring(true, button::Status::Hovered),
        lifted,
        "选中色块 hover 不换色：加粗描边才是选中信号，颜色四态不变"
    );

    // 判据②：两个端点逐位（有取样控件、已到位）。
    let (_, rest_sampled) = during(Interaction::Enabled, MotionScale::STANDARD, STEP_MS, || {
        ring(false, button::Status::Active)
    });
    assert_eq!(rest_sampled, rest, "判据② 静息端点必须逐位不变");
    let (_, lifted_sampled) = during(Interaction::Hovered, MotionScale::STANDARD, 100.0, || {
        ring(false, button::Status::Hovered)
    });
    assert_eq!(lifted_sampled, lifted, "判据② 到位后必须逐位等于悬停端点");

    // 判据①：中途色两端都不是。
    let (frames, mid) = during(Interaction::Hovered, MotionScale::STANDARD, STEP_MS, || {
        ring(false, button::Status::Hovered)
    });
    assert!(frames, "判据①：STANDARD 档起跑之后必须订阅帧");
    assert_ne!(mid, lifted, "判据①：中途色不许等于悬停终点（那就是硬切）");
    assert_ne!(mid, rest, "判据①：中途色不许还停在静息端点");
    assert_eq!(mid.a, 1.0, "中间帧也必须不透明（D27）");

    // 判据③：`NONE` 档一帧不订阅，当拍就是终点。
    let (frames, instant) = during(Interaction::Hovered, MotionScale::NONE, STEP_MS, || {
        ring(false, button::Status::Hovered)
    });
    assert!(!frames, "判据③：`MotionScale::NONE` 一帧都不许订阅");
    assert_eq!(instant, lifted, "判据③：NONE 档当拍就是终点");
}
