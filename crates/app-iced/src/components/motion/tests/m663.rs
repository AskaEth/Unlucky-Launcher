//! M663：进度插值**像素证据**的算术侧判据（中间帧 / 近目标帧 / 收束完成 / `NONE` 负对照）。
//!
//! 图在 `DevDocs/artifacts/m663/`（被 git 忽略）；本文件钉住「图上那条填充凭什么等于这个数」。
//! 相位换算与夹具取样点写在 `pages/download/demo/motion.rs` 的 M663 表格里：pin 下
//! `start_now() = 0`、`elapsed_ms() = pin`，轨道是 `short4` 200ms 的 `Standard` 缓动。
//!
//! 三条图对应的 pin 与期望值都写死在断言里——缓动表或时长被改，这几条会红，图就必须重拍
//! （D30 可复现：图与日志必须是同一份算术的产物）。
//!
//! 抓不住：像素（`DevDocs/artifacts/m663/probe.py` 量的是填充比例）；
//! 抓不住：真实 GPU 下的帧时序（pin 把时钟定死了，这组只证明「某一相位画成什么样」）。

use super::super::pump::Pump;
use super::super::{configure_for_test, needs_frames, progress, reset};
use unlucky_design::motion::MotionScale;

/// 与 `ULL_DL_DEMO=progress-mid` 同一条轨道：两次真读数 0.200 → 0.600，`short4` 200ms。
fn mid_track(pin: f64) -> Pump {
    let mut pump = Pump::new();
    pump.configure(MotionScale::STANDARD, Some(pin));
    assert!(
        !pump.observe_progress("1.21.9", 0.20),
        "第一次报 = 认条，不起轨道"
    );
    assert!(
        pump.observe_progress("1.21.9", 0.60),
        "第二次读数（跳 40 个点）必须起轨道"
    );
    pump
}

/// 中间帧（`ULL_MOTION_AT=100`）：停在 0.5511，而不是两端或线性缓动的 0.400。
///
/// 抓得住：把追值改回硬跳（这里是 0.600）、把 `Standard` 换成 `Linear`（这里是 0.400）、
/// 把 `start_now()` 改成恒 `now_ms`（相位随机器漂）。
/// 抓不住：像素有没有真的画出来（出图 + `probe.py`）。
#[test]
fn the_mid_frame_sits_between_the_readings_at_the_pinned_phase() {
    let pump = mid_track(100.0);
    let value = pump.progress_value("1.21.9", 0.60);
    assert!(
        (0.54..0.56).contains(&value),
        "pin=100 ⇒ Standard(0.5) ≈ 0.5511（fig 的填充 ≈55.1%），实测 {value}"
    );
    assert!(
        value > 0.20 + 1.0e-3 && value < 0.60 - 1.0e-3,
        "中间帧必须**严格**落在两次读数之间（0.200 / 0.600）：{value}"
    );
    // 钉住相位下同一帧多采几次必须是同一个值：App 每帧都调 `motion::advance()`，但 pin 让时钟
    // 不前进（`Pump::advance` 的 `if self.pin.is_none()` 那一支）。
    for _ in 0..3 {
        assert_eq!(
            pump.progress_value("1.21.9", 0.60),
            value,
            "钉住相位后重复采样不许漂"
        );
    }
}

/// 近目标帧（`ULL_MOTION_AT=180`）：0.5986，已经贴近 0.600 但仍**没到**。
///
/// 抓得住：`t=1` 之前就返回目标（那样这张图会与收束图逐像素相同）；也抓得住 `Standard`
/// 被换成更慢的曲线（比如线性给 0.560）。
#[test]
fn the_near_target_frame_is_still_short_of_the_target() {
    let pump = mid_track(180.0);
    let value = pump.progress_value("1.21.9", 0.60);
    assert!(
        (0.596..0.600).contains(&value),
        "pin=180 ⇒ t=0.9 ⇒ ≈0.5986，实测 {value}"
    );
    assert!(
        value < 0.60 - 1.0e-3,
        "近目标帧不许等于目标（那是收束帧的事）：{value}"
    );
}

/// 收束完成帧（`ULL_MOTION_AT=400`）：值 1.000、`settle` 严格 0（脉冲窗口 200~350 已过）。
///
/// 抓得住：脉冲不归零（图上会「亮着不灭」）、收束把数值带偏（值不是 1.0）。
#[test]
fn the_arrived_frame_is_full_with_the_pulse_over() {
    let mut pump = Pump::new();
    pump.configure(MotionScale::STANDARD, Some(400.0));
    pump.observe_progress("1.21.9", 0.60);
    assert!(pump.observe_progress("1.21.9", 1.0));
    assert!(
        (pump.progress_value("1.21.9", 1.0) - 1.0).abs() < 1.0e-6,
        "到达帧必须画满格"
    );
    assert_eq!(
        pump.progress_settle("1.21.9", 1.0),
        0.0,
        "pin=400 时脉冲（200~350ms）已经走完，强调色必须回到静息色"
    );
}

/// **负对照**（`ULL_MOTION=off` + 同一个 `ULL_MOTION_AT=100`）：采样值严格等于**目标**。
///
/// 走的是与 `install.rs` **同一个**采样口 `motion::progress::frame`（不是内部字段的旁路）。
/// 判据落点：`pump/progress.rs` 的 `Pump::observe_progress` 在 `is_off()` 时只写
/// `shown = target`、不插轨道；`Pump::progress_value` 没有轨道时返回 `target`。
///
/// 抓得住：NONE 档偷偷插了一条 `from → to` 轨道（那样这里会读到 ≈0.551，图上就「停在中间」了）。
/// 抓不住：真实窗口里是否真的没有一帧重绘（帧订阅那条由 `app/subscription.rs` 守）。
#[test]
fn no_scale_samples_the_target_through_the_public_frame() {
    reset();
    configure_for_test(MotionScale::NONE, Some(100.0));
    assert!(!progress::observe("m663-none", 0.20));
    assert!(
        !progress::observe("m663-none", 0.60),
        "NONE 不插轨道：observe 必须返回 false"
    );

    let frame = progress::frame("m663-none", 0.60);
    assert_eq!(frame.value, 0.60, "NONE 档这一帧必须画目标值，不许停在中间");
    assert_eq!(frame.settle, 0.0, "NONE 档没有收束脉冲");
    assert!(!needs_frames(), "NONE 档一帧都不该订阅");

    // 目标不符（有人跳过 observe）也只许给目标，不许给上一帧的中间值。
    assert_eq!(
        progress::frame("m663-none", 0.42).value,
        0.42,
        "目标不符时必须给目标"
    );
    reset();
}
