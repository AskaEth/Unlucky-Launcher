//! Switch 的角色映射（`research/12b` §10.3 / §10.4 / §10.6 / §10.7）。

use iced::Color;

use unlucky_design::color::Role;
use unlucky_design::shape::ShapeScale;

use crate::theme::Ui;

use super::super::super::interaction::{Base, Interaction};
use super::super::geometry::SwitchGeometry;
use super::{disabled_container, disabled_ink, lifted, role_ink, Frame, SwitchPaint};

/// Switch 的外观。
pub fn switch(ui: &Ui, base: Base, selected: bool, state: Interaction) -> SwitchPaint {
    let geometry = SwitchGeometry::of(ui);
    let radius = ShapeScale::Full.radius_px(geometry.track_height);

    if state.is_disabled() {
        let container = disabled_container(ui, base);
        return if selected {
            SwitchPaint {
                track: Frame {
                    fill: Some(container),
                    outline: None,
                    stroke: 0.0,
                    radius,
                },
                // `DisabledSelectedHandleColor = Surface` 且不透明度 1（A1 的 fconst_1）
                thumb: ui.color(Role::Surface),
                icon: Some(disabled_ink(ui, base, Role::OnSurface)),
            }
        } else {
            SwitchPaint {
                track: Frame {
                    fill: Some(ui.color(Role::SurfaceContainerHighest)),
                    outline: Some(container),
                    stroke: geometry.track_stroke,
                    radius,
                },
                thumb: disabled_ink(ui, base, Role::OnSurface),
                icon: None,
            }
        };
    }

    if selected {
        SwitchPaint {
            track: Frame {
                fill: Some(ui.color(Role::Primary)),
                outline: None,
                stroke: 0.0,
                radius,
            },
            // `SelectedHover/Focus/PressedHandleColor = PrimaryContainer`（A1，1.4.0 起）：
            // 这一处到 M539 为止是**实色跳变**（`OnPrimary` 一帧跳 `PrimaryContainer`），
            // M540 起与状态层共乘同一条腿（端点逐位不动）。
            thumb: role_ink(ui, state, selected_thumb_role),
            icon: Some(ui.color(Role::OnPrimaryContainer)),
        }
    } else {
        SwitchPaint {
            track: Frame {
                fill: Some(ui.color(Role::SurfaceContainerHighest)),
                outline: Some(ui.color(Role::Outline)),
                stroke: geometry.track_stroke,
                radius,
            },
            // `UnselectedHover/Focus/PressedHandleColor = OnSurfaceVariant`（A1）：同一条口径。
            thumb: role_ink(ui, state, unselected_thumb_role),
            icon: None,
        }
    }
}

/// 选中态滑块的墨色角色：静息 `OnPrimary`，抬起三态 `PrimaryContainer`（A1，1.4.0 起）。
fn selected_thumb_role(state: Interaction) -> Role {
    if lifted(state) {
        Role::PrimaryContainer
    } else {
        Role::OnPrimary
    }
}

/// 未选中态滑块的墨色角色：静息 `Outline`，抬起三态 `OnSurfaceVariant`（A1）。
fn unselected_thumb_role(state: Interaction) -> Role {
    if lifted(state) {
        Role::OnSurfaceVariant
    } else {
        Role::Outline
    }
}

/// 状态层的 content 角色（选中 = 滑块色 `OnPrimary`，未选中 = `Outline`）。
pub fn switch_layer_role(selected: bool) -> Role {
    if selected {
        Role::OnPrimary
    } else {
        Role::Outline
    }
}

/// Switch 状态层的颜色：**叠在轨道色上**，不是叠在 surface 上。
///
/// switch 的状态层圆（Ø40）有一大半压在轨道（52×32）上：若照别的控件那样叠 surface，
/// 圆会在轨道里画出一块「更亮的补丁」（实测第一版就是这个样子，轨道像被啃掉一块）。
///
/// M539 / A8：跟 checkbox / radio 同一入口（[`super::layer_over`]），读的是画栈 ⇒ 悬停/按下
/// 由 `interaction::tracked` 按令牌时长插值。没有包装控件时逐位等于 `overlay_color`。
pub fn switch_layer(ui: &Ui, state: Interaction, selected: bool) -> Option<Color> {
    let track = if selected {
        Role::Primary
    } else {
        Role::SurfaceContainerHighest
    };
    super::layer_over(ui, state, switch_layer_role(selected), track)
}
