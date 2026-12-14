//! `app_bar` 的单测（M537 从 `app_bar.rs` 拆出来：那个文件加了接线断言之后到 465 行，
//! AGENTS.md §3-1 的单文件 400 行硬线只剩负数）。
//!
//! 判据与注释一字未动，只是**换文件**：`app_bar.rs` 里改成 `#[cfg(test)] mod tests;`，
//! 模块路径仍是 `navigation::app_bar::tests`（`super::*` 拿到的还是 `app_bar` 的作用域）。

use super::*;

use unlucky_design::color::SchemeFlavor;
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

/// 16.1：页头高 = `LM.page_header_height`（56），并**钉死**它与 A1 的 64 不同。
#[test]
fn height_is_pinned_to_the_page_header_token() {
    let ui = ui();
    let geometry = AppBarGeometry::of(&ui);
    assert_eq!(geometry.height, ui.metrics().page_header_height);
    assert_eq!(geometry.height, 56.0);
    assert_ne!(
        geometry.height, 64.0,
        "64 是 A1 AppBarSmallTokens.ContainerHeight；本项目按骨架令牌取 56（D-M79-2）"
    );
}

/// 16.5 / 16.6：图标 24、左右内边距 4、头像 32。
#[test]
fn icon_and_edges_come_from_tokens() {
    let geometry = AppBarGeometry::of(&ui());
    assert_eq!(geometry.icon, 24.0);
    assert_eq!(geometry.edge, 4.0);
    assert_eq!(geometry.avatar, 32.0);
}

/// 「滚动只换色 + 升 L2」：这条把 `OnScroll*` 的两个字段钉住（高度**不在**这里面）。
#[test]
fn scroll_switches_color_and_elevation_only() {
    let ui = ui();
    assert_eq!(scroll_elevation(false), Elevation::Level0);
    assert_eq!(scroll_elevation(true), Elevation::Level2);
    // 高度与滚动无关：同一个几何（这条是「滚动不改高度」的可执行声明）
    assert_eq!(
        AppBarGeometry::of(&ui).height,
        ui.metrics().page_header_height,
        "高度只由骨架令牌决定，没有 OnScroll…Height"
    );
}

/// 树能建出来（leading + 副标题 + 两个 trailing + 滚动态）。
#[test]
fn view_builds_a_tree() {
    let ui = ui();
    let _: Element<'_, ()> = app_bar(
        &ui,
        AppBar::new("Instances")
            .subtitle("4 instances")
            .leading(AppBarAction::new(IconKind::Instances, ()))
            .trailing(AppBarAction::new(IconKind::Settings, ()))
            .trailing(AppBarAction::inert(IconKind::Logs))
            .scrolled(true),
    );
}

/// **M537 / A8：页头动作接上取样控件**（三判据 + 接线）。
///
/// 这一处也在「另一族」里：它此前只走 `overlay_color`（不看时间轴）⇒ 只套 `tracked` 还是硬切。
/// 结论是**该有**过渡：页头动作是常驻的图标按钮（返回 / 汉堡 / 尾部动作），点击是它的主业，
/// 规范里它就有 8% 的 hover 状态层。所以同时换入口到 [`interaction::layer_color`] + 套包装。
///
/// 换入口的**副作用（有意为之）**：pressed 从此有 10% 状态层（旧的 `some_if_hovered` 只在
/// hover 时给色，按下什么都不画）。静息端点不动（两边都是 `None`）。
///
/// 变异证明（各自单列）：把 `action_style` 的入口改回 `overlay_color` ⇒ 判据①红；摘掉
/// `action` 末尾那三行 `tracked` ⇒ 接线那条红。
#[test]
fn the_app_bar_action_is_wired_into_the_interaction_sampler() {
    use crate::app::components::navigation::hover_coverage::{during, wrapped, STEP_MS};
    use unlucky_design::motion::MotionScale;

    let ui = ui();
    let theme = ui.theme();
    let hit = ui.metrics().control_height;
    let ink = ui.color(Role::OnSurfaceVariant);
    let fill = |status: button::Status| action_style(&ui, ink, hit)(&theme, status).background;
    let endpoint =
        interaction::overlay_color(&ui, Interaction::Hovered, Role::OnSurface, Role::Surface);

    // 判据②：静息端点 = `None`（与旧的 `some_if_hovered(Active)` 逐位一致）。
    let (_, rest) = during(Interaction::Enabled, MotionScale::STANDARD, STEP_MS, || {
        fill(button::Status::Active)
    });
    assert_eq!(
        rest,
        interaction::overlay_color(&ui, Interaction::Enabled, Role::OnSurface, Role::Surface)
            .map(Background::Color),
        "判据②：静息端点必须逐位等于 `overlay_color(Enabled)`（两个都是 None）"
    );
    let (_, hover) = during(Interaction::Hovered, MotionScale::STANDARD, 100.0, || {
        fill(button::Status::Hovered)
    });
    assert_eq!(
        hover,
        endpoint.map(Background::Color),
        "判据②：悬停端点必须逐位等于 `overlay_color(Hovered)`（8% 叠画布）"
    );

    // 判据①：中途色两端都不是。
    let (frames, mid) = during(Interaction::Hovered, MotionScale::STANDARD, STEP_MS, || {
        fill(button::Status::Hovered)
    });
    assert!(frames, "STANDARD 档起跑之后必须订阅帧");
    assert_ne!(mid, rest, "判据①：中途色不许等于静息端点");
    assert_ne!(
        mid,
        endpoint.map(Background::Color),
        "判据①：中途色不许等于悬停终点（那就是硬切）"
    );

    // 判据③：`NONE` 档一帧不订阅，当拍就是终点。
    let (frames, instant) = during(Interaction::Hovered, MotionScale::NONE, STEP_MS, || {
        fill(button::Status::Hovered)
    });
    assert!(!frames, "判据③：`MotionScale::NONE` 一帧都不许订阅");
    assert_eq!(
        instant,
        endpoint.map(Background::Color),
        "NONE 档当拍就是终点"
    );

    // 换入口的副作用：pressed 现在有 10%（旧的 `some_if_hovered` 是 None）。
    let pressed = fill(button::Status::Pressed);
    assert!(pressed.is_some(), "按下必须叠 10% 状态层");
    assert_ne!(
        pressed,
        endpoint.map(Background::Color),
        "pressed（10%）与 hover（8%）必须能区分"
    );

    // 接线：可点的动作必须**就是**取样控件；`inert()`（没有消息）不套。
    let live: Element<'_, ()> = action(
        &ui,
        AppBarAction::new(IconKind::Settings, ()),
        AppBarGeometry::of(&ui),
        ink,
    );
    assert!(
        wrapped(&live),
        "页头动作必须被 `interaction::tracked` 包着（摘掉包装 ⇒ 根控件的 tag 换成 button 自己的）"
    );
    let inert: Element<'_, ()> = action(
        &ui,
        AppBarAction::inert(IconKind::Logs),
        AppBarGeometry::of(&ui),
        ink,
    );
    assert!(!wrapped(&inert), "禁用动作没有状态层可动，不套取样控件");
}
