//! 导入向导那张卡片的**进 / 出腿**（M549）：跨模块只有两个采样口。
//!
//! ## 对外就这两个口子（+ 退场闭环那两个）
//!
//! | 口子 | 谁调 | 语义 |
//! |---|---|---|
//! | [`observe_adopt`] | `app/update/motion_sync.rs`（**update 侧**，每拍一次，幂等） | 目标档变了就起跑 |
//! | [`adopt`] | `app/adopt.rs::layer`（**view 侧**，每帧一次，只采样） | 这一帧画成什么样 |
//! | [`begin_adopt_close`] | `Form::close()`（用户点关闭 / 点遮罩） | `true` = 已经关了，立刻清内容 |
//! | [`take_adopt_closed`] | `app/update/motion_sync.rs` | 退场走完，取走一次「可以清内容了」 |
//!
//! 后两个是**退场闭环**，与模态的 `begin_modal_close` / `take_modal_closed` 同名同义：向导关上
//! 之后那张卡片还要画完 150ms 的退场，所以「逻辑关」与「内容清」必须是两拍（M547 点名的
//! 「第 N 帧关掉浮层」这条取证路也走同一对函数）。
//!
//! ## 与模态的关系：并列、不叠、不借
//!
//! 两条轨道各有一份状态（时间轴在 `pump/adopt.rs`，模态在 `pump/modal.rs`）。这里**没有**任何
//! 函数会把两者串起来：`adopt()` 只问向导那条，[`crate::app::components::motion::modal`] 只问
//! 模态那条。测试 `tests/adopt.rs` 的第 ④ 条钉的就是这件事（向导开着时 `modal()` 仍是
//! `ModalFrame::HIDDEN`）。
//!
//! ## `MotionScale::NONE` 是**真归零**
//!
//! 关掉动效时 `observe_adopt` 不插轨道并返回 `false`：`adopt()` 从此给
//! `ModalFrame { visible: true, progress: 1.0 }`（**严格** 1.0，缩放逐位 1.0、遮罩逐位等于
//! `scrim`），`needs_frames()` 不会因为向导而变真 ⇒ 一帧都不订阅。

use super::transition::ModalFrame;
use super::{reset_frame_clock, PUMP};

/// 向导的**逻辑**开关（`Form::open`）：目标档变了就起跑进 / 出腿。
///
/// 返回 `true` = 起跑了新轨道（调用方要重置帧基准）。**每拍调一次是安全的**（目标没变即早退，
/// 见 `Pump::observe_adopt`），这条性质是它在 `sync_motion` 里每拍被调的前提。
pub fn observe_adopt(open: bool) -> bool {
    let started = PUMP.with(|pump| pump.borrow_mut().observe_adopt(open));
    if started {
        reset_frame_clock();
    }
    started
}

/// 请求关掉向导。返回 `true` = **已经关了**（关着动效 / 本来就没开），调用方立刻清内容；
/// 返回 `false` = 退场动画在跑，真正的清理由 [`take_adopt_closed`] 交回。
pub fn begin_adopt_close() -> bool {
    let done = PUMP.with(|pump| pump.borrow_mut().begin_adopt_close());
    if !done {
        reset_frame_clock();
    }
    done
}

/// 退场是否已走完（取走一次）。**在 `update` 侧调**：拿到 `true` 就把向导内容清掉。
pub fn take_adopt_closed() -> bool {
    PUMP.with(|pump| pump.borrow_mut().take_adopt_closed())
}

/// 这一帧向导该画成什么样（遮罩浓度与卡片缩放都用它）。**只采样、无副作用**。
pub fn adopt() -> ModalFrame {
    PUMP.with(|pump| pump.borrow().adopt_frame())
}
