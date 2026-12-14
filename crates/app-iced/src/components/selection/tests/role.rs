//! **M540：角色换色的过渡**（三判据，逐件控件各跑一遍）。
//!
//! ## 这一批与 M539 那批的区别
//!
//! M539 平滑的是**状态层**（同一个角色的 8% / 10% 叠层）；这里平滑的是**角色本身被换掉**：
//!
//! | 控件 | 静息角色 | 抬起的三态 | 到 M539 为止 |
//! |---|---|---|---|
//! | Checkbox（未选中） | `OnSurfaceVariant` | `OnSurface` | 实色跳变 |
//! | Radio（未选中） | `OnSurfaceVariant` | `OnSurface` | 实色跳变 |
//! | Switch（选中） | `OnPrimary` | `PrimaryContainer` | 实色跳变（M539 复审点名的那一条） |
//! | Switch（未选中） | `Outline` | `OnSurfaceVariant` | 实色跳变 |
//!
//! ## 三条判据（与 A8 同一口径）
//!
//! | 判据 | 问什么 | 红了说明 |
//! |---|---|---|
//! | ① | 过渡中间帧两端都不是 | `role_ink` 被改回 `ui.color(role)`（不看时间轴） |
//! | ② | 静息 / 到位两个端点逐位等于令牌求值 | 有人顺手改了端点色（D30 的旧基线会漂） |
//! | ③ | `MotionScale::NONE` 一帧不订阅、当拍是终点 | 降级档被写成「很快走完」 |
//!
//! 另加一条**未包装路径**的断言（`forced` 取证 / 禁用档走的就是它）：
//! 没有取样控件时 `role_ink` 必须逐位等于 `ui.color(role)`——取证图因此一像素不变。
//!
//! ## 抓不住什么
//!
//! 像素与观感；也抓不住「真 `draw` 里压没压栈」——那是 `interaction::hover` 的实现与
//! `hover_coverage` 的登记表一起守的事。

use iced::Color;
use unlucky_design::color::Role;
use unlucky_design::motion::MotionScale;

use super::*;
use crate::app::components::navigation::hover_coverage::{during, STEP_MS};

/// Checkbox 未选中态的描边（「这一帧的墨色」）。
fn checkbox_outline(state: Interaction) -> Color {
    let ui = ui();
    let geometry = ControlGeometry::checkbox(&ui);
    paint::checkbox(
        &ui,
        Base::CANVAS,
        false,
        false,
        state,
        geometry.radius,
        geometry.stroke,
    )
    .frame
    .outline
    .expect("未选中态恒有描边")
}

/// Radio 未选中态的环。
fn radio_ring(state: Interaction) -> Color {
    let ui = ui();
    let geometry = ControlGeometry::radio(&ui);
    paint::radio(
        &ui,
        Base::CANVAS,
        false,
        state,
        geometry.radius,
        geometry.stroke,
    )
    .ring
    .outline
    .expect("环恒有描边")
}

/// Switch 的滑块（选中 / 未选中两支）。
fn switch_thumb(state: Interaction, selected: bool) -> Color {
    paint::switch(&ui(), Base::CANVAS, selected, state).thumb
}

/// 三判据共用的一套断言（每个落点各一条用例）。
///
/// `rest` / `lifted` 是两端的**角色**（令牌层），`ink` 是被测的「这一帧墨色」入口。
fn assert_the_ink_fades(name: &str, rest: Role, lifted: Role, ink: impl Fn(Interaction) -> Color) {
    let theme = ui();
    let (rest, lifted) = (theme.color(rest), theme.color(lifted));
    assert_ne!(
        rest, lifted,
        "{name}：前提 —— 两端角色色必须不同，否则判据①那两条 `assert_ne` 是空转"
    );

    // 未包装路径（`forced` 取证图 / 禁用档走这条）：逐位等于旧口径。
    assert_eq!(
        ink(Interaction::Enabled),
        rest,
        "{name}：没有取样控件时必须是静息端点（取证图一像素不变）"
    );
    assert_eq!(
        ink(Interaction::Hovered),
        lifted,
        "{name}：没有取样控件时必须是悬停端点"
    );

    // 判据②：两个端点逐位（有取样控件、已到位）。
    let (_, rest_sampled) = during(Interaction::Enabled, MotionScale::STANDARD, STEP_MS, || {
        ink(Interaction::Enabled)
    });
    assert_eq!(rest_sampled, rest, "{name}：判据② 静息端点必须逐位不变");
    let (_, lifted_sampled) = during(Interaction::Hovered, MotionScale::STANDARD, 100.0, || {
        ink(Interaction::Hovered)
    });
    assert_eq!(
        lifted_sampled, lifted,
        "{name}：判据② 到位后必须逐位等于悬停端点"
    );

    // 判据①：中途色两端都不是（`role_ink` 退回 `ui.color(role)` 时这一条红）。
    let (frames, mid) = during(Interaction::Hovered, MotionScale::STANDARD, STEP_MS, || {
        ink(Interaction::Hovered)
    });
    assert!(frames, "{name}：STANDARD 档起跑之后必须订阅帧");
    assert_ne!(
        mid, lifted,
        "{name}：判据① 中途色不许等于悬停终点（那就是硬切）"
    );
    assert_ne!(mid, rest, "{name}：判据① 中途色也不许还停在静息端点");
    assert_eq!(mid.a, 1.0, "{name}：中间帧也必须不透明（D27）");

    // 判据③：`NONE` 档一帧不订阅，当拍就是终点。
    let (frames, instant) = during(Interaction::Hovered, MotionScale::NONE, STEP_MS, || {
        ink(Interaction::Hovered)
    });
    assert!(!frames, "{name}：判据③ `MotionScale::NONE` 一帧都不许订阅");
    assert_eq!(instant, lifted, "{name}：NONE 档当拍就是终点");
}

/// 判据①②③（M540）：Checkbox 未选中描边（`OnSurfaceVariant → OnSurface`）。
///
/// 变异证明（报告里贴了红句）：把 `paint::check` 的 `role_ink` 改回
/// `ui.color(unchecked_role(error, state))` ⇒ 判据①红（中途色 == 悬停终点）。
#[test]
fn the_checkbox_outline_fades_instead_of_snapping() {
    assert_the_ink_fades(
        "checkbox 未选中描边",
        Role::OnSurfaceVariant,
        Role::OnSurface,
        checkbox_outline,
    );
}

/// 判据①②③（M540）：Radio 未选中环（同一对角色）。
///
/// 选中支不走这里：它在四态里都是 `Primary`（`radio_keeps_primary_on_hover_when_selected` 钉着），
/// 插值恒等 ⇒ 本来就是「没有可动的东西」。
#[test]
fn the_radio_ring_fades_instead_of_snapping() {
    assert_the_ink_fades(
        "radio 未选中环",
        Role::OnSurfaceVariant,
        Role::OnSurface,
        radio_ring,
    );
}

/// 判据①②③（M540）：Switch 滑块的**两支**（选中 `OnPrimary → PrimaryContainer`、
/// 未选中 `Outline → OnSurfaceVariant`）。
///
/// 这是 M539 复审点名的那条「实色跳变比 8% 状态层显眼得多」——两支各跑一遍，
/// 因为它们的角色对、对比度、可见度都不同。
#[test]
fn the_switch_thumb_fades_instead_of_snapping() {
    assert_the_ink_fades(
        "switch 选中滑块",
        Role::OnPrimary,
        Role::PrimaryContainer,
        |state| switch_thumb(state, true),
    );
    assert_the_ink_fades(
        "switch 未选中滑块",
        Role::Outline,
        Role::OnSurfaceVariant,
        |state| switch_thumb(state, false),
    );
}

/// **同一个 `p`**：角色换色与状态层在**同一拍**上一起走（不是两条各自滑的时钟）。
///
/// 问法：在一次过渡里同时取「状态层颜色」与「角色墨色」，两者都必须已经离开起点、也都还没到终点
/// ——一枚 `Layer` 同时驱动它们，所以不存在「一个已经到位、另一个还没动」。
///
/// **这条判据的边界（据实写）**：它量的是「同一拍上两个通道都在中间」，不是「两边的 `p` 逐位相等」。
/// 后者在这里只能写成 `p` 的定义式（`blend(两端, p)`），那是同义反复。真正钉「同一条腿」的是结构：
/// 两个通道唯一的 `p` 来源都是 `interaction::layer::current()`，而栈上只有一枚 `Layer`。
/// 变异证明：给 `role_ink` 自己 `Layer::new()` 起一条腿 ⇒ 它当拍读到 `progress = 0`（起点色）⇒
/// 第一条 `assert_ne!(ink, rest)` 红。
#[test]
fn the_role_ink_and_the_state_layer_move_on_the_same_tick() {
    let theme = ui();
    let geometry = ControlGeometry::checkbox(&theme);
    let backdrop = theme.color(Base::CANVAS.role());
    let rest = theme.color(Role::OnSurfaceVariant);
    let lifted = theme.color(Role::OnSurface);

    let (frames, (ring, ink)) =
        during(Interaction::Hovered, MotionScale::STANDARD, STEP_MS, || {
            (
                paint::state_layer(
                    &theme,
                    Base::CANVAS,
                    Interaction::Hovered,
                    paint::checkbox_layer_role(false, false),
                ),
                paint::checkbox(
                    &theme,
                    Base::CANVAS,
                    false,
                    false,
                    Interaction::Hovered,
                    geometry.radius,
                    geometry.stroke,
                )
                .frame
                .outline,
            )
        });
    assert!(frames, "STANDARD 档起跑之后必须订阅帧");

    let ring = ring.expect("hover 必须画出状态层");
    assert_ne!(ring, backdrop, "同一拍上状态层必须已经离开起点（脚下的底）");
    assert_ne!(
        ring,
        theme.state_over(
            unlucky_design::color::StateLayer::Hover,
            Role::OnSurfaceVariant,
            Base::CANVAS.role()
        ),
        "同一拍上状态层不许已经到位（那说明它没在过渡）"
    );
    assert_ne!(
        ink,
        Some(rest),
        "同一拍上角色墨色也必须已经离开起点（它跟状态层看的是同一条腿）"
    );
    assert_ne!(ink, Some(lifted), "同一拍上角色墨色不许已经到位");
}
