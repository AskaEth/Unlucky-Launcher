//! Radio 的角色映射（`research/15` §19.3 / §19.4 / §19.5）。

use unlucky_design::color::Role;

use crate::theme::Ui;

use super::super::super::interaction::{Base, Interaction};
use super::{disabled_ink, lifted, role_ink, Frame, RadioPaint};

/// Radio 的外观。
///
/// **选中态 hover 不换色**：环与点在四态里都是 `Primary`（只有状态层变）。
/// **未选中态**环的角色在抬起的三态提到 `OnSurface`——那一跳到 M539 为止是实色跳变，
/// M540 起经 [`super::role_ink`] 与状态层共乘同一条腿（选中支的插值恒等，所以只有一条分支）。
pub fn radio(
    ui: &Ui,
    base: Base,
    selected: bool,
    state: Interaction,
    radius: f32,
    stroke: f32,
) -> RadioPaint {
    let ink = if state.is_disabled() {
        disabled_ink(ui, base, Role::OnSurface)
    } else {
        role_ink(ui, state, |state| ring_role(selected, state))
    };

    RadioPaint {
        ring: Frame {
            fill: None,
            outline: Some(ink),
            stroke,
            radius,
        },
        dot: selected.then_some(ink),
    }
}

/// 环/内点的墨色角色：选中恒 `Primary`（四态不变）；未选中静息 `OnSurfaceVariant`、
/// 抬起三态提到 `OnSurface`（A1 的 `UnselectedHover/Focus/PressedIconColor`）。
///
/// 内点只在选中态存在，而选中支四态都是 `Primary` ⇒ 内点不受过渡影响（`radio()` 在视图期静态求值）。
fn ring_role(selected: bool, state: Interaction) -> Role {
    if selected {
        Role::Primary
    } else if lifted(state) {
        Role::OnSurface
    } else {
        Role::OnSurfaceVariant
    }
}

/// Radio 状态层的 content 角色（选中 = `Primary`，未选中 = `OnSurfaceVariant`）。
pub fn radio_layer_role(selected: bool) -> Role {
    if selected {
        Role::Primary
    } else {
        Role::OnSurfaceVariant
    }
}
