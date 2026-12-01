//! slider 的单测（从 `slider.rs` 拆出：单文件 ≤400 行，AGENTS.md §3-1）。

use super::*;
use unlucky_design::color::SchemeFlavor;
use unlucky_design::typography::Platform;

use crate::app::components::inputs::geometry::{HANDLE_WIDTH, HANDLE_WIDTH_ACTIVE};
use crate::theme::Families;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

fn ui() -> Ui {
    Ui::with_platform(SchemeFlavor::Light, Platform::Windows, FAMILIES)
}

fn track() -> Rectangle {
    Rectangle {
        x: 100.0,
        y: 200.0,
        width: 300.0,
        height: 48.0,
    }
}

/// 11.1 / 11.2 / 11.4：轨道 16、竖条 4×44、上下各溢出 14。
#[test]
fn track_and_handle_are_the_m3_expressive_shapes() {
    let g = SliderGeometry::of(&ui());
    assert_eq!(g.track, 16.0);
    assert_eq!((g.handle, g.handle_tall), (4.0, 44.0));
    assert_eq!((g.handle_tall - g.track) / 2.0, 14.0);
    assert_eq!(g.stop, 4.0);
    assert_eq!(g.height, 48.0, "命中区 = LM.touch_target");
}

/// 0% / 50% / 100% 三档的位置：竖条**永不越界**，激活段与轨道分界一致。
#[test]
fn thumb_stays_inside_the_track_at_both_ends() {
    let bounds = track();
    let zero = TrackGeometry::of(bounds, 0.0);
    assert_eq!(zero.handle_left, bounds.x, "0% 时竖条左缘 = 轨道左缘");
    assert!(zero.handle_left >= bounds.x);
    assert_eq!(zero.active_width, 2.0, "0% 时激活段只剩竖条半宽");

    let half = TrackGeometry::of(bounds, 0.5);
    assert!((half.handle_left - (bounds.x + bounds.width / 2.0 - 2.0)).abs() < 0.01);

    let full = TrackGeometry::of(bounds, 1.0);
    assert_eq!(
        full.handle_right,
        bounds.x + bounds.width,
        "100% 时右缘贴轨道右缘"
    );
    assert!(full.handle_right <= bounds.x + bounds.width);
    // 激活段画到**竖条中心**为止（= 右缘 − 2），不是画到右缘：100% 时也被竖条自己盖住
    assert_eq!(full.active_width, bounds.width - 2.0);
}

/// 越界的比例（<0 或 >1）被 clamp，不会把竖条推到轨道外。
#[test]
fn out_of_range_fractions_are_clamped() {
    let bounds = track();
    for fraction in [-3.0, -0.01, 0.0, 1.0, 1.5, 9.0] {
        let geometry = TrackGeometry::of(bounds, fraction);
        assert!(
            geometry.handle_left >= bounds.x,
            "{fraction} 的竖条左缘越界：{}",
            geometry.handle_left
        );
        assert!(
            geometry.handle_right <= bounds.x + bounds.width,
            "{fraction} 的竖条右缘越界：{}",
            geometry.handle_right
        );
    }
}

/// 离散值：4 段 → 1/4 步进；连续值原样。
#[test]
fn discrete_sliders_quantize_to_the_stops() {
    assert_eq!(quantize(0.3, Some(4)), 0.25);
    assert_eq!(quantize(0.4, Some(4)), 0.5);
    assert_eq!(quantize(1.4, Some(4)), 1.0);
    assert_eq!(quantize(0.3, None), 0.3);
    // 停靠点位置 = 五等分，且都落在轨道内
    let bounds = track();
    for index in 0..=4 {
        let geometry = TrackGeometry::of(bounds, index as f32 / 4.0);
        assert!(geometry.handle_left >= bounds.x);
        assert!(geometry.handle_right <= bounds.x + bounds.width);
    }
}

/// 拖动换算：指针在轨道左缘 → 0、右缘 → 1，中间线性。
#[test]
fn fraction_at_is_the_inverse_of_handle_center() {
    let bounds = track();
    for fraction in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let centre = TrackGeometry::of(bounds, fraction).handle_centre();
        let back = fraction_at(bounds, centre, 4.0);
        assert!((back - fraction).abs() < 1e-4, "{fraction} → {back}");
    }
    assert_eq!(fraction_at(bounds, bounds.x, 4.0), 0.0);
    assert_eq!(fraction_at(bounds, bounds.x + bounds.width, 4.0), 1.0);
}

/// 没有回调 = 禁用：不吃拖动，也不响应状态机。
#[test]
fn slider_without_a_callback_is_disabled() {
    let ui = ui();
    let slider: Slider<'_, u8> = Slider::new(&ui, 0.5);
    assert!(!slider.enabled());
    let enabled: Slider<'_, u8> = Slider::new(&ui, 0.5).on_change(|_| 0_u8);
    assert!(enabled.enabled());
    let forced: Slider<'_, u8> = Slider::new(&ui, 0.5)
        .on_change(|_| 0_u8)
        .state(Interaction::Disabled);
    assert!(!forced.enabled(), "强制禁用时不吃事件");
}

/// handle 的颜色（状态层只叠在它身上，D16）。
fn handle_color(state: Interaction) -> Color {
    let ui = ui();
    let geometry = SliderGeometry::of(&ui);
    paint::colors(&ui, Base::CANVAS, state, geometry.handle).handle
}

/// **判据①②③（M539 / A8）：handle 的 hover 是过渡，不是硬切。**
///
/// 滑块的入口到 M538 为止是 `overlay_color`——它只求当前态那一层颜色，于是 `Tracker` 一改态，
/// handle 当帧跳到 8% / 10%。现在走 `layer_color`（读画栈），由 `slider()` 里的 `tracked` 压栈。
///
/// 变异证明：把 `paint::colors` 的入口改回 `overlay_color` ⇒ 判据①红（中途色等于悬停终点）。
/// 抓不住：两套采样同时存在时的「同态性」——那由 `slider()` 的接线断言（下面那条）
/// 与 `hover::tracked` 的 update 顺序守，见交付报告里的那段说明。
#[test]
fn the_handle_fades_instead_of_snapping() {
    use crate::app::components::navigation::hover_coverage::{during, STEP_MS};
    use unlucky_design::motion::MotionScale;

    let rest = handle_color(Interaction::Enabled);
    let hovered = handle_color(Interaction::Hovered);
    assert_eq!(
        rest,
        ui().color(unlucky_design::color::Role::Primary),
        "静息 handle = 轨道色（该态不叠层 ⇒ `None` ⇒ 退回 Primary）"
    );
    assert_ne!(hovered, rest, "前提：hover 必须与静息不同，否则判据①空转");

    // 判据②：两个端点逐位不变（静息 = `None` 的兜底；到位 = 悬停端点）。
    let (_, rest_sampled) = during(Interaction::Enabled, MotionScale::STANDARD, STEP_MS, || {
        handle_color(Interaction::Enabled)
    });
    assert_eq!(rest_sampled, rest, "判据②：静息端点必须逐位不变");
    let (_, hover_sampled) = during(Interaction::Hovered, MotionScale::STANDARD, 100.0, || {
        handle_color(Interaction::Hovered)
    });
    assert_eq!(hover_sampled, hovered, "判据②：到位后必须逐位等于悬停端点");

    // 判据①：中途色两端都不是。
    let (frames, mid) = during(Interaction::Hovered, MotionScale::STANDARD, STEP_MS, || {
        handle_color(Interaction::Hovered)
    });
    assert!(frames, "STANDARD 档起跑之后必须订阅帧");
    assert_ne!(mid, hovered, "判据①：中途色不许等于悬停终点（那就是硬切）");
    assert_ne!(mid, rest, "判据①：中途也不许还停在静息端点（轨道色）");
    assert_eq!(mid.a, 1.0, "中间帧也必须不透明（D27）");

    // 判据③：`NONE` 档一帧不订阅，当拍就是终点。
    let (frames, instant) = during(Interaction::Hovered, MotionScale::NONE, STEP_MS, || {
        handle_color(Interaction::Hovered)
    });
    assert!(!frames, "判据③：`MotionScale::NONE` 一帧都不许订阅");
    assert_eq!(instant, hovered, "NONE 档当拍就是终点");
}

/// 接线（M539）：可点的滑块**就是**取样控件；禁用 / `forced` 两档不套。
///
/// 变异证明：摘掉 `slider()` 里的 `tracked` ⇒ 第一条红；把 `enabled` 写成恒真 ⇒ 后两条红。
#[test]
fn the_slider_is_wrapped_in_the_interaction_sampler() {
    use crate::app::components::navigation::hover_coverage::wrapped;

    let ui = ui();
    let live: Element<'_, u8> = slider(Slider::new(&ui, 0.5).on_change(|_| 0_u8));
    assert!(wrapped(&live), "可点滑块必须被取样控件包着");
    let disabled: Element<'_, u8> = slider(Slider::new(&ui, 0.5));
    assert!(!wrapped(&disabled), "没有回调 = 禁用：没有状态层可动，不套");
    let forced: Element<'_, u8> = slider(
        Slider::new(&ui, 0.5)
            .on_change(|_| 0_u8)
            .state(Interaction::Hovered),
    );
    assert!(
        !wrapped(&forced),
        "`forced` 取证态不套：那张图要的是端点，不许出中间帧"
    );
}

// ---------------------------------------------------------------------------
// M540：handle 宽度的过渡（几何口径，不是颜色口径）
// ---------------------------------------------------------------------------

/// handle 的宽度（M540：读的是同一条 `Layer`，与颜色同源）。
fn handle_width(state: Interaction) -> f32 {
    let ui = ui();
    let geometry = SliderGeometry::of(&ui);
    paint::colors(&ui, Base::CANVAS, state, geometry.handle).handle_width
}

/// **几何三判据（M540）**：①中途宽严格落在两端开区间 ②端点逐位等于 2 / 4 ③`NONE` 当拍即端点。
///
/// A1 的两档是 `HandleWidth = 4`（静息 / hover）与 `Focus·PressedHandleWidth = 2`：只有**按下**
/// （以及键盘 focus）会让竖条收窄，hover 不动几何——所以这一条的端点对是 4 → 2。
///
/// 变异证明（报告里贴了红句）：把 `sampled_width` 改成恒 [`HANDLE_WIDTH`]（或改回
/// `width_of(state, rest)`）⇒ 判据①红（中途宽 == 4，两端之一）。
#[test]
fn the_handle_narrows_instead_of_snapping() {
    use crate::app::components::navigation::hover_coverage::{during, STEP_MS};
    use unlucky_design::motion::MotionScale;

    let rest = handle_width(Interaction::Enabled);
    assert_eq!(rest, HANDLE_WIDTH, "A1 HandleWidth：静息 4");
    assert_eq!(
        handle_width(Interaction::Hovered),
        rest,
        "A1：hover **不改**几何（只有 focus / pressed 收窄）"
    );
    assert_eq!(
        handle_width(Interaction::Focused),
        HANDLE_WIDTH_ACTIVE,
        "A1 FocusHandleWidth：2"
    );
    assert_eq!(
        handle_width(Interaction::Pressed),
        HANDLE_WIDTH_ACTIVE,
        "A1 PressedHandleWidth：2"
    );
    assert_eq!(
        handle_width(Interaction::Disabled),
        rest,
        "禁用档不换宽度（`forced` / 禁用两档走的就是这条未包装路径）"
    );

    // 判据②：两个端点逐位（未包装路径已在上面钉过，这里钉「有取样控件、已到位」）。
    let (_, rest_sampled) = during(Interaction::Enabled, MotionScale::STANDARD, STEP_MS, || {
        handle_width(Interaction::Enabled)
    });
    assert_eq!(rest_sampled, HANDLE_WIDTH, "判据② 静息端点必须逐位 = 4");
    let (_, pressed_sampled) = during(Interaction::Pressed, MotionScale::STANDARD, 100.0, || {
        handle_width(Interaction::Pressed)
    });
    assert_eq!(
        pressed_sampled, HANDLE_WIDTH_ACTIVE,
        "判据② 到位后必须逐位 = 2"
    );

    // 判据①：中途宽**严格**落在两端的开区间内。
    let (frames, mid) = during(Interaction::Pressed, MotionScale::STANDARD, STEP_MS, || {
        handle_width(Interaction::Pressed)
    });
    assert!(frames, "STANDARD 档起跑之后必须订阅帧");
    assert!(
        mid > HANDLE_WIDTH_ACTIVE && mid < HANDLE_WIDTH,
        "判据① 中途宽必须严格落在 ({} , {}) 之间：{mid}",
        HANDLE_WIDTH_ACTIVE,
        HANDLE_WIDTH
    );

    // 判据③：`NONE` 档一帧不订阅，当拍就是端点。
    let (frames, instant) = during(Interaction::Pressed, MotionScale::NONE, STEP_MS, || {
        handle_width(Interaction::Pressed)
    });
    assert!(!frames, "判据③ `MotionScale::NONE` 一帧都不许订阅");
    assert_eq!(instant, HANDLE_WIDTH_ACTIVE, "判据③ NONE 档当拍就是端点 2");
}

/// **同源**：宽度的来源是**那条腿**，不是调用方传进来的离散态（M539 的 finding 收口）。
///
/// 关键问题（任务书里点名的那道题）：宽度要不要与颜色共用同一条时间轴？答：**共用**。
/// 判据也在这里——喂一个**过时**的离散态（`Hovered`，宽度本应是 4），腿却在
/// `Enabled(4) → Pressed(2)` 上跑，宽度必须跟着**腿**走。
///
/// 变异证明：把 `sampled_width` 改回 `width_of(state, rest)` ⇒ 这条红（宽度恒 4 —— 跟着过时态走）。
#[test]
fn the_width_follows_the_leg_not_the_observed_state() {
    use crate::app::components::navigation::hover_coverage::{during, STEP_MS};
    use unlucky_design::motion::MotionScale;

    let (_, mid) = during(Interaction::Pressed, MotionScale::STANDARD, STEP_MS, || {
        let ui = ui();
        let geometry = SliderGeometry::of(&ui);
        paint::colors(&ui, Base::CANVAS, Interaction::Hovered, geometry.handle).handle_width
    });
    assert!(
        mid > HANDLE_WIDTH_ACTIVE && mid < HANDLE_WIDTH,
        "宽度必须跟腿走（过时的 `Hovered` 说 4，腿说 Enabled→Pressed）：{mid}"
    );
}

/// 「按哪个态画」也归那条腿（`paint::state_of`）：有取样控件时**就是**它压上来的目标态。
///
/// 这是「两套 `Tracker` 收成一套」的落点：内层 `Tracker` 只剩「没有包装时的态来源」这一份差事，
/// 运行期像素由包装控件那条腿驱动。
#[test]
fn the_painted_state_comes_from_the_leg_when_sampled() {
    use crate::app::components::navigation::hover_coverage::{during, STEP_MS};
    use unlucky_design::motion::MotionScale;

    assert_eq!(
        paint::state_of(Interaction::Hovered),
        Interaction::Hovered,
        "没有取样控件时退回观测态（禁用 / `forced` 两档）"
    );
    let (_, sampled) = during(Interaction::Pressed, MotionScale::STANDARD, STEP_MS, || {
        paint::state_of(Interaction::Hovered)
    });
    assert_eq!(
        sampled,
        Interaction::Pressed,
        "有取样控件时态来自那条腿的目标态（过时观测态不算）"
    );
}
