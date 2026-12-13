//! 分组项的底色判据（M299）：选中支四条断言 + 未选中支的对照。
//!
//! M594：从 `frame.rs` **原样搬出来**，只为行数——那一版要加分组侧卡的卡片内距时已经 396 行、
//! 撞 400 行硬线。判据、文案、`use` 一字未改（本模块里没有 `include_str!`，所以连相对深度
//! 都不用动），与 M299 那次「守门搬进 `frame/no_stray_empty_state.rs`」同一手法。
//!
//! 抓得住：①把选中支改回「选中就不叠层」（`selected.then(|| ui.color(SecondaryContainer))`）⇒
//! hover / pressed 都等于静息，前三条红；②把 hover 的 α 抄成 pressed 的 10% ⇒ `hover != pressed`
//! 红；③未选中支的合成底换成画布（侧列画的是 `MaterialLayer::Card`）⇒ 最后一条红。
//! 抓不住：像素（`DevDocs/artifacts/m299/settings-frame-*-hover|pressed.png`，`--force-state`
//! 经 `settings::view` 递到 `group_nav` 的 `forced`）；也抓不住「自己抄了一份**正确**的叠层」——
//! 那是 `selection/tests/single_entry.rs` 的接线扫描管的事。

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

#[test]
fn a_selected_group_reacts_to_hover_and_press() {
    let ui = ui();
    let fill = |status| group_fill(&ui, true, None, status).expect("选中项静息也有底");
    let rest = fill(button::Status::Active);
    let hover = fill(button::Status::Hovered);
    let pressed = fill(button::Status::Pressed);

    assert_eq!(
        rest,
        ui.color(Role::SecondaryContainer),
        "选中静息 = 实色容器"
    );
    assert_ne!(hover, rest, "选中 + hover 必须与静息不同");
    assert_ne!(pressed, rest, "选中 + pressed 必须与静息不同");
    assert_ne!(hover, pressed, "8% 与 10% 必须能区分");
    assert_eq!(
        pressed,
        ui.state_over(
            StateLayer::Pressed,
            Role::OnSecondaryContainer,
            Role::SecondaryContainer
        )
    );

    // 未选中：静息**没有底**（那是状态层自己的事），hover 叠在侧列的卡底上
    assert_eq!(group_fill(&ui, false, None, button::Status::Active), None);
    assert_eq!(
        group_fill(&ui, false, None, button::Status::Hovered),
        Some(ui.state_over(
            StateLayer::Hover,
            Role::OnSurface,
            MaterialLayer::Card.surface_role()
        )),
        "未选中项的 hover 必须叠在卡底（不是画布）上"
    );
}

/// `--force-state` 经 `forced` 覆盖观测 status（与 `settings::resolve_state` 同一条口径）。
///
/// 抓得住：`group_fill` 忘了把 `forced` 递给 `resolve_state`（那三个像素图的判据就假了）。
/// 抓不住：像素通道到底有没有把 `forced` 传到（那是 `pages/settings/mod.rs` 的接线 + 图）。
#[test]
fn the_forced_state_wins_over_the_observed_status() {
    let ui = ui();
    let hover = group_fill(&ui, true, None, button::Status::Hovered);
    assert_eq!(
        group_fill(
            &ui,
            true,
            Some(Interaction::Hovered),
            button::Status::Active
        ),
        hover,
        "forced 必须覆盖观测到的 Active"
    );
    assert_eq!(
        group_fill(
            &ui,
            true,
            Some(Interaction::Enabled),
            button::Status::Pressed
        ),
        group_fill(&ui, true, None, button::Status::Active),
        "forced=静息时必须把 pressed 压回静息（取证图要能拍「无状态层」）"
    );
}
