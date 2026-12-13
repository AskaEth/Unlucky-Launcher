//! 反馈家族两枚动作件的 **A8 接线判据**（M537 从 `super` 拆出来：`tests.rs` 加了这条之后到
//! 421 行，撞 AGENTS.md §3-1 的单文件 400 行硬线；与 `banded` / `progress` 同一个拆法）。

use super::*;

/// **M537 / A8：反馈家族两枚动作件接上取样控件**（三判据 + 接线）。
///
/// 这一族与另外 4 处同型缺口不同：它们此前走 [`interaction::overlay_color`]（不看时间轴）——
/// **只套 `tracked` 还是硬切**，所以本 mission 同时做两件事：换入口到
/// [`interaction::layer_color`] + 套包装。
///
/// 「该不该有 hover 过渡」的结论是**该**：Dialog 动作区的文字按钮 / Snackbar 的 action 与关闭键
/// 都是**真按钮**（点了会发消息），规范里它们的 hover 就是那 8% 状态层；硬切不是设计，是入口
/// 不看时间轴的副作用。
///
/// 端点两侧各测一次：Dialog = `Primary` on `SurfaceContainerHigh`、
/// Snackbar = `InversePrimary` on `InverseSurface`（两个底不同 ⇒ 证明 `layer_color` 的 `back`
/// 用的是动作件自己的容器角色，不是某个写死的画布色）。
///
/// 变异证明（各自单列，报告里贴了红句）：
/// - 把 `action_style` 的入口改回 `overlay_color` ⇒ 判据①那条「中途不许等于终点」红；
/// - 摘掉 `text_action` / `icon_action` 末尾那三行 `tracked` ⇒ 接线两条红。
///
/// 抓不住：像素与观感；也抓不住「真 `draw` 里压没压栈」（见 `navigation::hover_coverage` 的文档）。
#[test]
fn the_action_pieces_are_wired_into_the_interaction_sampler() {
    use crate::app::components::navigation::hover_coverage::{during, wrapped, STEP_MS};
    use unlucky_design::icons::IconKind;
    use unlucky_design::motion::MotionScale;

    use super::super::action::{action_style, icon_action, text_action};

    let ui = ui(SchemeFlavor::Light);
    let theme = ui.theme();
    let height = ui.metrics().control_height;
    let radius = ui.radius(Component::TextButton.spec().shape, height);
    let ink = ui.color(Role::Primary);

    // 两个站点各跑一遍同一组判据。
    for (content, container) in [
        (Role::Primary, Role::SurfaceContainerHigh),
        (Role::InversePrimary, Role::InverseSurface),
    ] {
        let fill = |status: iced::widget::button::Status| {
            action_style(&ui, content, container, ink, radius, None, false)(&theme, status)
                .background
        };
        let endpoint = interaction::overlay_color(&ui, Interaction::Hovered, content, container);

        // 判据②：静息 / 悬停两个端点逐位等于旧口径。
        let (_, rest) = during(Interaction::Enabled, MotionScale::STANDARD, STEP_MS, || {
            fill(iced::widget::button::Status::Active)
        });
        assert_eq!(
            rest,
            interaction::overlay_color(&ui, Interaction::Enabled, content, container)
                .map(iced::Background::Color),
            "判据②（{container:?}）：静息端点必须逐位等于 `overlay_color(Enabled)`（两个都是 None）"
        );
        let (_, hover) = during(Interaction::Hovered, MotionScale::STANDARD, 100.0, || {
            fill(iced::widget::button::Status::Hovered)
        });
        assert_eq!(
            hover,
            endpoint.map(iced::Background::Color),
            "判据②（{container:?}）：悬停端点必须逐位等于 `overlay_color(Hovered)`"
        );

        // 判据①：中途色两端都不是（入口还是 `overlay_color` 时这一条红）。
        let (frames, mid) = during(Interaction::Hovered, MotionScale::STANDARD, STEP_MS, || {
            fill(iced::widget::button::Status::Hovered)
        });
        assert!(frames, "STANDARD 档起跑之后必须订阅帧");
        assert_ne!(mid, rest, "判据①（{container:?}）：中途色不许等于静息端点");
        assert_ne!(
            mid,
            endpoint.map(iced::Background::Color),
            "判据①（{container:?}）：中途色不许等于悬停终点（那就是硬切）"
        );

        // 判据③：`NONE` 档一帧不订阅，当拍就是终点。
        let (frames, instant) = during(Interaction::Hovered, MotionScale::NONE, STEP_MS, || {
            fill(iced::widget::button::Status::Hovered)
        });
        assert!(!frames, "判据③：`MotionScale::NONE` 一帧都不许订阅");
        assert_eq!(
            instant,
            endpoint.map(iced::Background::Color),
            "NONE 档当拍就是终点"
        );
    }

    // 接线：两枚动作件的根控件都必须**就是**取样控件。
    let text_live: Element<'_, u8> = text_action(
        &ui,
        "取消",
        Role::Primary,
        Role::SurfaceContainerHigh,
        Some(1_u8),
        None,
    );
    assert!(
        wrapped(&text_live),
        "Dialog 文字动作必须被 `interaction::tracked` 包着"
    );
    let icon_live: Element<'_, u8> = icon_action(
        &ui,
        IconKind::Close,
        Role::InverseOnSurface,
        Role::InverseSurface,
        Some(1_u8),
        None,
    );
    assert!(
        wrapped(&icon_live),
        "Snackbar 关闭键必须被 `interaction::tracked` 包着"
    );
    // 禁用（没有消息）与取证强制态都不套：一个没有状态层可动，一个不许出过渡中间帧。
    let disabled: Element<'_, u8> = text_action(
        &ui,
        "取消",
        Role::Primary,
        Role::SurfaceContainerHigh,
        None,
        None,
    );
    assert!(!wrapped(&disabled), "禁用动作不套取样控件");
    let forced: Element<'_, u8> = text_action(
        &ui,
        "取消",
        Role::Primary,
        Role::SurfaceContainerHigh,
        Some(1_u8),
        Some(Interaction::Hovered),
    );
    assert!(!wrapped(&forced), "`forced.is_some()` 时不许套取样控件");
}
