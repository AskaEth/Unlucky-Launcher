//! **A8：选择类家族接上取样控件**（三判据 + 接线）。
//!
//! ## 两批站点
//!
//! | 批 | 组件 | 为什么它是缺口 |
//! |---|---|---|
//! | M538 | chip | `paint::chip` 的两支都读**时间轴入口**：选中支 [`interaction::selected_fill`]、未选中支 [`interaction::layer_color`] |
//! | M539 | checkbox / radio / switch | 状态层 ring 走 `paint::state_layer` / `paint::switch_layer`，到 M538 为止它们**只**求当前态那一层（`overlay_color`），没有时间轴 |
//!
//! 入口读的是**画栈**——没有包装控件把这一帧的过渡压上去，`p` 恒落在「没有取样控件」那一支，
//! 用户看到的就是硬切（M537 报出的同型缺口：M538 收 chip，M539 收最后三件）。
//!
//! ## 三条判据（每个控件各跑一遍）
//!
//! | 判据 | 问什么 | 红了说明 |
//! |---|---|---|
//! | ① | 过渡中间帧两端都不是 | 入口被改回 `overlay_color`（不看时间轴） |
//! | ② | 静息 / 到位两个端点逐位等于令牌求值 | 有人顺手改了端点色（D30 的旧基线会漂） |
//! | ③ | `MotionScale::NONE` 一帧不订阅、当拍是终点 | 降级档被写成「很快走完」而不是「不存在中间态」 |
//!
//! 不套的那几档（禁用 / `forced`）与可点档分开断言——它们是各控件末尾那个 `if` 的两半。
//!
//! ## 抓不住什么
//!
//! 像素与观感；也抓不住「真 `draw` 里压没压栈」——那是 `components/interaction/hover.rs` 的实现
//! 与 `hover_coverage` 的登记表一起守的事。

use iced::{Color, Element};
use unlucky_design::motion::MotionScale;

use super::*;
use crate::app::components::selection::checkbox::{checkbox, CheckValue, Checkbox};
use crate::app::components::selection::chip::{chip, Chip};
use crate::app::components::selection::radio::{radio, Radio};
use crate::app::components::selection::switch::{switch, Switch};

/// 一支 chip 的底（`None` = 不画底）。
fn fill(selected: bool, state: Interaction) -> Option<iced::Color> {
    let ui = ui();
    paint::chip(
        &ui,
        Base::CANVAS,
        ChipVariant::Filter,
        selected,
        state,
        ChipGeometry::of(&ui).radius,
    )
    .frame
    .fill
}

#[test]
fn both_chip_branches_fade_instead_of_snapping() {
    use crate::app::components::navigation::hover_coverage::{during, STEP_MS};

    let ui = ui();
    let backdrop = Some(ui.color(Base::CANVAS.role()));
    // 前提：未选中支的悬停**确实**与「不画底」不同，否则判据①那条 `assert_ne` 是空转。
    assert!(
        fill(false, Interaction::Hovered).is_some(),
        "未选中 chip 的 hover 必须画出状态层"
    );

    for selected in [true, false] {
        // 判据②：两个端点逐位等于旧口径（选中 = 实色容器 / 未选中 = 不画底）。
        let (_, rest) = during(Interaction::Enabled, MotionScale::STANDARD, STEP_MS, || {
            fill(selected, Interaction::Enabled)
        });
        assert_eq!(
            rest,
            fill(selected, Interaction::Enabled),
            "判据②（selected={selected}）：静息端点必须逐位不变"
        );
        let (_, hover) = during(Interaction::Hovered, MotionScale::STANDARD, 100.0, || {
            fill(selected, Interaction::Hovered)
        });
        assert_eq!(
            hover,
            fill(selected, Interaction::Hovered),
            "判据②（selected={selected}）：到位后必须逐位等于悬停端点"
        );

        // 判据①：中途色两端都不是（入口还是 `overlay_color` / `state_layer` 时这一条红）。
        let (frames, mid) = during(Interaction::Hovered, MotionScale::STANDARD, STEP_MS, || {
            fill(selected, Interaction::Hovered)
        });
        assert!(frames, "STANDARD 档起跑之后必须订阅帧");
        assert_ne!(
            mid,
            fill(selected, Interaction::Hovered),
            "判据①（selected={selected}）：中途色不许等于悬停终点（那就是硬切）"
        );
        assert_ne!(
            mid, backdrop,
            "判据①（selected={selected}）：中途也不许还停在起点（未选中支的起点就是脚下的底）"
        );
        // 选中支的起点是实色容器：它也不许是中途色
        if selected {
            assert_ne!(mid, rest, "判据①（选中支）：中途色不许等于静息端点");
        }

        // 判据③：`NONE` 档一帧不订阅，当拍就是终点。
        let (frames, instant) = during(Interaction::Hovered, MotionScale::NONE, STEP_MS, || {
            fill(selected, Interaction::Hovered)
        });
        assert!(!frames, "判据③：`MotionScale::NONE` 一帧都不许订阅");
        assert_eq!(
            instant,
            fill(selected, Interaction::Hovered),
            "NONE 档当拍就是终点"
        );
    }
}

/// 接线：可点的 chip 根控件**就是**取样控件；三档不套的各断言一次。
///
/// 变异证明：摘掉 `chip()` 末尾那三行 `tracked` ⇒ 前两条红；把 `if` 的条件改成恒真 ⇒ 后三条红。
#[test]
fn the_chip_is_wrapped_in_the_interaction_sampler() {
    use crate::app::components::navigation::hover_coverage::wrapped;

    let ui = ui();

    let live: Element<'_, u8> = chip(&ui, Chip::filter("下载", true, 1_u8));
    assert!(wrapped(&live), "可点 chip（选中支）必须被取样控件包着");
    let unselected: Element<'_, u8> = chip(&ui, Chip::assist("安装", 2_u8));
    assert!(
        wrapped(&unselected),
        "未选中的 chip 也必须包：它读 `layer_color`，不包就还是硬切"
    );

    let badge: Element<'_, u8> = chip(&ui, Chip::badge("LTS"));
    assert!(!wrapped(&badge), "`badge`（没有消息）不套：没有状态层可动");
    let disabled: Element<'_, u8> = chip(&ui, Chip::filter("下载", true, 1_u8).disabled());
    assert!(!wrapped(&disabled), "`.disabled()` 不套");
    let marker: Element<'_, u8> = chip(&ui, Chip::current("默认"));
    assert!(
        !wrapped(&marker),
        "`Chip::current` 标记不套（不可点就没有反馈）"
    );
    let forced: Element<'_, u8> = chip(
        &ui,
        Chip::filter("下载", true, 1_u8).state(Interaction::Hovered),
    );
    assert!(
        !wrapped(&forced),
        "`forced` 取证态不套：那张图要的是端点，不许出中间帧"
    );
}

// ---------------------------------------------------------------------------
// M539：三件选择控件的 ring
// ---------------------------------------------------------------------------

/// Checkbox 的 ring（`None` = 该态不画底）。
fn checkbox_ring(filled: bool, state: Interaction) -> Option<Color> {
    paint::state_layer(
        &ui(),
        Base::CANVAS,
        state,
        paint::checkbox_layer_role(filled, false),
    )
}

/// Radio 的 ring。
fn radio_ring(selected: bool, state: Interaction) -> Option<Color> {
    paint::state_layer(
        &ui(),
        Base::CANVAS,
        state,
        paint::radio_layer_role(selected),
    )
}

/// Switch 的 ring（叠在**轨道**上，不是叠在 `base` 上）。
fn switch_ring(selected: bool, state: Interaction) -> Option<Color> {
    paint::switch_layer(&ui(), state, selected)
}

/// 三判据共用的一套断言（每个控件各一条用例，见下面三个 `#[test]`）。
///
/// `backdrop` 是 ring 脚下那一层的颜色：静息态 ring 多为 `None`，插值时那一端用它补，
/// 所以判据①的「还停在起点」就是比较它。
fn assert_the_ring_fades(
    name: &str,
    backdrop: Option<Color>,
    ring: impl Fn(Interaction) -> Option<Color>,
) {
    use crate::app::components::navigation::hover_coverage::{during, STEP_MS};

    // 前提：悬停**确实**画得出来，否则判据①那两条 `assert_ne` 是空转。
    assert!(
        ring(Interaction::Hovered).is_some(),
        "{name}：悬停必须画出状态层"
    );

    // 判据②：两个端点逐位等于唯一入口（没有取样控件时 `layer_color` 逐位等于 `overlay_color`）。
    let (_, rest) = during(Interaction::Enabled, MotionScale::STANDARD, STEP_MS, || {
        ring(Interaction::Enabled)
    });
    assert_eq!(
        rest,
        ring(Interaction::Enabled),
        "{name}：判据② 静息端点必须逐位不变"
    );
    let (_, hover) = during(Interaction::Hovered, MotionScale::STANDARD, 100.0, || {
        ring(Interaction::Hovered)
    });
    assert_eq!(
        hover,
        ring(Interaction::Hovered),
        "{name}：判据② 到位后必须逐位等于悬停端点"
    );

    // 判据①：中途色两端都不是（入口还是 `overlay_color` 时这一条红）。
    let (frames, mid) = during(Interaction::Hovered, MotionScale::STANDARD, STEP_MS, || {
        ring(Interaction::Hovered)
    });
    assert!(frames, "{name}：STANDARD 档起跑之后必须订阅帧");
    assert_ne!(
        mid,
        ring(Interaction::Hovered),
        "{name}：判据① 中途色不许等于悬停终点（那就是硬切）"
    );
    assert_ne!(
        mid, backdrop,
        "{name}：判据① 中途也不许还停在起点（ring 静息不画底，起点就是脚下的底）"
    );

    // 判据③：`NONE` 档一帧不订阅，当拍就是终点。
    let (frames, instant) = during(Interaction::Hovered, MotionScale::NONE, STEP_MS, || {
        ring(Interaction::Hovered)
    });
    assert!(!frames, "{name}：判据③ `MotionScale::NONE` 一帧都不许订阅");
    assert_eq!(
        instant,
        ring(Interaction::Hovered),
        "{name}：NONE 档当拍就是终点"
    );
}

/// 判据①②③（M539）：checkbox 的 ring。
#[test]
fn the_checkbox_ring_fades_instead_of_snapping() {
    let backdrop = Some(ui().color(Base::CANVAS.role()));
    // 选中（填 `Primary`）与未选中（不画底）两支的 role 不同，两端颜色都不同 ⇒ 各跑一遍。
    for filled in [false, true] {
        assert_the_ring_fades(&format!("checkbox(filled={filled})"), backdrop, |state| {
            checkbox_ring(filled, state)
        });
    }
}

/// 判据①②③（M539）：radio 的 ring。
#[test]
fn the_radio_ring_fades_instead_of_snapping() {
    let backdrop = Some(ui().color(Base::CANVAS.role()));
    for selected in [false, true] {
        assert_the_ring_fades(&format!("radio(selected={selected})"), backdrop, |state| {
            radio_ring(selected, state)
        });
    }
}

/// 判据①②③（M539）：switch 的 ring。
///
/// 这一件的起点是**轨道色**（`Primary` / `SurfaceContainerHighest`），不是画布：ring 压在轨道上。
#[test]
fn the_switch_ring_fades_instead_of_snapping() {
    let ui = ui();
    for selected in [false, true] {
        let track = if selected {
            Role::Primary
        } else {
            Role::SurfaceContainerHighest
        };
        assert_the_ring_fades(
            &format!("switch(selected={selected})"),
            Some(ui.color(track)),
            |state| switch_ring(selected, state),
        );
    }
}

/// 接线（M539）：可点的三件根元素**就是**取样控件；不套的两档各断言一次。
///
/// 变异证明：摘掉任一控件末尾那三行 `tracked` ⇒ 对应那条红；把 `if` 的条件改成恒真 ⇒
/// `disabled` / `forced` 那两条红（取证图会开始出中间帧）。
#[test]
fn the_three_rings_are_wrapped_in_the_interaction_sampler() {
    use crate::app::components::navigation::hover_coverage::wrapped;

    let ui = ui();

    let boxed: Element<'_, u8> = checkbox(&ui, Checkbox::new("记住我", false, 1_u8));
    assert!(wrapped(&boxed), "可点 checkbox 必须被取样控件包着");
    let boxed_off: Element<'_, u8> =
        checkbox(&ui, Checkbox::disabled("记住我", CheckValue::Unchecked));
    assert!(
        !wrapped(&boxed_off),
        "`Checkbox::disabled`（没有消息）不套：状态层恒为 `None`"
    );
    let boxed_forced: Element<'_, u8> = checkbox(
        &ui,
        Checkbox::new("记住我", true, 1_u8).state(Interaction::Hovered),
    );
    assert!(
        !wrapped(&boxed_forced),
        "`forced` 取证态不套：那张图要的是端点，不许出中间帧"
    );

    let dial: Element<'_, u8> = radio(&ui, Radio::new("深色", true, 2_u8));
    assert!(wrapped(&dial), "可点 radio 必须被取样控件包着");
    let dial_off: Element<'_, u8> = radio(&ui, Radio::disabled("深色", false));
    assert!(!wrapped(&dial_off), "`Radio::disabled` 不套");
    let dial_forced: Element<'_, u8> = radio(
        &ui,
        Radio::new("深色", true, 2_u8).state(Interaction::Pressed),
    );
    assert!(!wrapped(&dial_forced), "`forced` 取证态不套");

    let toggle: Element<'_, u8> = switch(&ui, Switch::new("自动更新", true, 3_u8));
    assert!(wrapped(&toggle), "可点 switch 必须被取样控件包着");
    let toggle_off: Element<'_, u8> = switch(&ui, Switch::disabled("自动更新", false));
    assert!(!wrapped(&toggle_off), "`Switch::disabled` 不套");
    let toggle_forced: Element<'_, u8> = switch(
        &ui,
        Switch::new("自动更新", true, 3_u8).state(Interaction::Hovered),
    );
    assert!(!wrapped(&toggle_forced), "`forced` 取证态不套");
}
