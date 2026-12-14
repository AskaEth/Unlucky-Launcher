//! **M538 / A8：FAB 接上取样控件**（三判据 + 接线）。
//!
//! ## 该不该有 hover 过渡
//!
//! FAB 的 hover / pressed 就是 `OnPrimaryContainer` 的 8% / 10% 叠在 `PrimaryContainer` 上——
//! 真反馈，不是「静态、无态」的画法。修前 `fab_style` 走 `overlay_color`（不看时间轴）：
//! 只套包装也还是硬切，所以本 mission 同时做两件事（换入口 + 套包装）。
//!
//! ## 端点为什么不变
//!
//! 没有取样控件时 `layer_color` 逐位等于 `overlay_color`；`background` 的兜底（静息 / 禁用）仍
//! 是满档 `PrimaryContainer`（FAB 没有禁用容器档，见 `content_color` 的文档）。
//!
//! ## 抓得住 / 抓不住
//!
//! 抓得住：①`fab_style` 的入口被改回 `overlay_color`（判据①红）；②`fab()` 末尾那三行 `tracked`
//! 被摘掉（接线那条红）；③降级档被写成「很快走完」（判据③红）。
//! 抓不住：像素与观感；也抓不住「真 `draw` 里压没压栈」（见 `navigation::hover_coverage` 的文档）。

use iced::widget::button;
use iced::{Background, Element};
use unlucky_design::color::StateLayer;
use unlucky_design::icons::IconKind;
use unlucky_design::motion::MotionScale;

use super::super::{fab, fab_style, Fab};
use super::*;
use crate::app::components::navigation::hover_coverage::{during, wrapped, STEP_MS};

/// 一支 FAB 的底色（静息 / 禁用都兜底到满档 `PrimaryContainer`）。
fn background(ui: &Ui, theme: &iced::Theme, status: button::Status) -> Option<Background> {
    fab_style(ui, FabSize::Default.radius_px(), None)(theme, status).background
}

#[test]
fn the_fab_fades_instead_of_snapping() {
    let ui = ui(SchemeFlavor::Light);
    let theme = ui.theme();
    let fill = |status| background(&ui, &theme, status);

    let rest = Some(Background::Color(ui.color(Role::PrimaryContainer)));
    let hovered = Some(Background::Color(ui.state_over(
        StateLayer::Hover,
        Role::OnPrimaryContainer,
        Role::PrimaryContainer,
    )));

    // 判据②：静息 / 悬停两个端点逐位等于旧口径。
    let (_, rest_measured) = during(Interaction::Enabled, MotionScale::STANDARD, STEP_MS, || {
        fill(button::Status::Active)
    });
    assert_eq!(rest_measured, rest, "判据②：静息端点必须逐位不变");
    let (_, hover_measured) = during(Interaction::Hovered, MotionScale::STANDARD, 100.0, || {
        fill(button::Status::Hovered)
    });
    assert_eq!(
        hover_measured, hovered,
        "判据②：悬停端点必须逐位等于 `state_over(Hover)`（旧 `overlay_color` 的值）"
    );

    // 判据①：中途色两端都不是（入口还是 `overlay_color` 时这一条红）。
    let (frames, mid) = during(Interaction::Hovered, MotionScale::STANDARD, STEP_MS, || {
        fill(button::Status::Hovered)
    });
    assert!(frames, "STANDARD 档起跑之后必须订阅帧");
    assert_ne!(mid, rest, "判据①：中途色不许等于静息端点");
    assert_ne!(mid, hovered, "判据①：中途色不许等于悬停终点（那就是硬切）");

    // 判据③：`NONE` 档一帧不订阅，当拍就是终点。
    let (frames, instant) = during(Interaction::Hovered, MotionScale::NONE, STEP_MS, || {
        fill(button::Status::Hovered)
    });
    assert!(!frames, "判据③：`MotionScale::NONE` 一帧都不许订阅");
    assert_eq!(instant, hovered, "NONE 档当拍就是终点");
}

/// 接线：可点 FAB 的根控件**就是**取样控件；取证强制态不套。
#[test]
fn the_fab_is_wrapped_in_the_interaction_sampler() {
    let ui = ui(SchemeFlavor::Light);

    let live: Element<'_, u8> = fab(&ui, Fab::new(IconKind::Plus, 1_u8));
    assert!(
        wrapped(&live),
        "可点 FAB 必须被 `interaction::tracked` 包着"
    );

    let forced: Element<'_, u8> = fab(
        &ui,
        Fab::new(IconKind::Plus, 1_u8).state(Interaction::Hovered),
    );
    assert!(
        !wrapped(&forced),
        "`forced` 取证态不许套取样控件（那张图要端点，不许出中间帧）"
    );
}
