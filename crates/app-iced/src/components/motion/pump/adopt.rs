//! 导入向导浮层的**独立轨道**（M549）：遮罩浓度 + 卡片缩放那一段的时间轴。
//!
//! ## 为什么另立一条轨道，而不是借用模态那条
//!
//! 模态是**单例单主**的状态机（[`super::modal::Modal`] 只有一个 `Modal` 枚举、`Pump` 只有一个
//! `modal` 字段），而两个浮层**会叠着开**（`app/view.rs` 里 adopt 层叠在模态层之上），开关源也
//! 不同：模态吃 `dialogs.current().is_some()`，向导吃 `adopt_form.open`。直接复用会撞两件事：
//!
//! 1. **归零位置错**：`Pump::observe_modal(false)` 在向导开着时每拍都会把模态那台机器落回
//!    `Hidden` ⇒ 卡片永久停在 `Modal::Open` 与 `Hidden` 之间来回，画面上是「永远 0.96 缩着」；
//! 2. **开关互相踩**：向导开合会起跑 / 收尾模态轨道，于是对话框的退场被吞掉、`close_pending`
//!    被向导借走（`take_modal_closed` 会把对话框提前关掉）。
//!
//! 那不是「差一点动效」，是**画错**。所以按 M547 勘察的选项 B 另开一条：形状照
//! [`super::rail::RailTrack`]（`from` / `to` / `duration_ms` / `leg_easing` / `start_ms`），
//! 时间轴自己一份，与模态、页面、折叠三条轨道互不相干。
//!
//! ## 时长与曲线：**零新常数**
//!
//! 进 / 出两腿直接复用 [`super::super::transition::modal_spec`]（进 `short4` 200ms
//! `EmphasizedDecelerate` / 出 `short3` 150ms `EmphasizedAccelerate`）。理由不是「省事」，是
//! **同一个视觉构造**：向导与模态都是「整窗遮罩 + 居中卡片」，M3 里这两者的进出节奏本就同档；
//! 另造一组时长会让同一个应用里两个几乎一样的浮层节奏不一致。
//!
//! ## 稳态不占帧（与 [`super::modal::Modal`] 同一条口径）
//!
//! 向导可能开着几分钟。`track == None && open` 就是「完全展开」的稳态：`progress` **严格**
//! 是 `1.0`、`is_animating()` 为假、`needs_frames()` 为假 ⇒ 一帧都不订阅。反过来
//! `track == None && !open` 是「没有浮层」，帧值就是 [`ModalFrame::HIDDEN`]。

use unlucky_design::motion::Easing;

use super::super::transition::{modal_spec, ModalFrame};
use super::{leg_fraction, Pump};

/// 一条正在跑的向导轨道（0 = 完全收起，1 = 完全展开）。
#[derive(Debug, Clone, Copy)]
pub(crate) struct AdoptTrack {
    /// 起跑时已经在几成（进场途中被关掉时它是**当前进度**，不是 1.0——否则会先跳到全开再往回缩）。
    pub(crate) from: f32,
    /// 目标（0 或 1）。
    pub(crate) to: f32,
    /// 这一腿的时长（已按 `MotionScale` 缩放）。
    pub(crate) duration_ms: f64,
    /// 这一腿的曲线。
    pub(crate) leg_easing: Easing,
    pub(crate) start_ms: f64,
}

impl AdoptTrack {
    /// `elapsed` 毫秒之后的进度（端点**逐位**等于 `from` / `to`）。
    pub(crate) fn sample(&self, elapsed_ms: f64) -> f32 {
        let t = leg_fraction(elapsed_ms, self.duration_ms);
        if t >= 1.0 {
            return self.to;
        }
        if t <= 0.0 {
            return self.from;
        }
        self.from + (self.to - self.from) * self.leg_easing.sample(t)
    }
}

/// 向导轨道 + 它的目标档（`true` = 开着）。
///
/// `close_pending` 与 `Pump::close_pending` 是**两份独立的账**：模态那份记「对话框可以丢了」，
/// 这份记「向导内容可以清了」，各自只被自己的 `take_*_closed` 取走（M547 点名的互不干扰）。
#[derive(Debug)]
pub(crate) struct Adopt {
    /// 最后一次观察到的**逻辑**开关（`Form::open`）。没有轨道时进度就是它的终值。
    pub(crate) open: bool,
    /// 在跑的轨道（`None` = 稳态或没有浮层）。
    pub(crate) track: Option<AdoptTrack>,
    /// 退场走完了、等调用方真的把向导内容丢掉（[`Pump::take_adopt_closed`] 取走一次）。
    pub(crate) close_pending: bool,
}

impl Adopt {
    /// 出厂态：没有浮层、没有轨道、没有待关。
    pub(crate) const fn new() -> Self {
        Self {
            open: false,
            track: None,
            close_pending: false,
        }
    }

    /// 有没有轨道在跑（`is_animating` 的一个分支）。
    pub(crate) fn animating(&self) -> bool {
        self.track.is_some()
    }

    /// 这一帧的进度。没有轨道时是**严格**的 `0.0` / `1.0`（不是「差不多到位」）。
    pub(crate) fn progress(&self, elapsed_ms: f64) -> f32 {
        match self.track {
            Some(track) => track.sample(elapsed_ms - track.start_ms),
            None if self.open => 1.0,
            None => 0.0,
        }
    }

    /// 这一帧该画成什么样（`visible` = 遮罩与卡片要不要画出来）。
    pub(crate) fn frame(&self, elapsed_ms: f64) -> ModalFrame {
        if self.track.is_none() && !self.open {
            return ModalFrame::HIDDEN;
        }
        ModalFrame {
            visible: true,
            progress: self.progress(elapsed_ms),
        }
    }

    /// 到期轨道**当场清掉**（「空闲不烧帧」的唯一出口，与其它轨道同一条纪律）。
    ///
    /// 两个方向的到期结局不同：进场腿到期只是进稳态（`track = None` + `open` ⇒ 进度严格 1.0，
    /// **不要**交回任何待关）；退场腿到期才是「关完了」，交回一次 `close_pending`。
    pub(crate) fn expire(&mut self, now: f64) {
        let Some(track) = self.track else { return };
        if now - track.start_ms < track.duration_ms {
            return;
        }
        self.track = None;
        if !self.open {
            self.close_pending = true;
        }
    }
}

impl Pump {
    /// 起一条向导轨道（`from` = 起跑时已经在几成）。
    ///
    /// **关掉动效时返回 `None`**（`MotionScale::NONE`）：调用方必须把轨道清成 `None`，而不是插
    /// 一条 0 时长轨道——那会让 `is_animating()` 有一拍为真（多要一帧），`NONE` 的
    /// 「一帧都不要」就破了。进度从此恒为终值。
    fn adopt_track(&self, open: bool, from: f32) -> Option<AdoptTrack> {
        if self.scale.is_off() {
            return None;
        }
        let spec = modal_spec();
        let leg = if open { spec.enter } else { spec.exit };
        Some(AdoptTrack {
            from,
            to: if open { 1.0 } else { 0.0 },
            duration_ms: self.leg_ms(leg.duration),
            leg_easing: leg.easing,
            start_ms: self.start_now(),
        })
    }

    /// 向导的**逻辑**开关（`app/update/motion_sync.rs` 每拍同步一次 `Form::open`）。
    ///
    /// 返回 `true` = 起跑了新轨道（调用方要重置帧基准）。
    ///
    /// **幂等**：目标档没变就是空操作。这条不是小事——调用点是每拍一次的 `sync_motion`，
    /// 若不早退，同一档每拍都会重算 `start_ms` ⇒ 动画永远跑不完（`observe_modal` 用状态机
    /// 得到同样的性质，本轨道用「目标档没变就早退」得到）。
    pub fn observe_adopt(&mut self, open: bool) -> bool {
        if self.adopt.open == open {
            return false;
        }
        let from = self.adopt.progress(self.elapsed_ms());
        self.adopt.open = open;
        self.adopt.track = self.adopt_track(open, from);
        self.adopt.animating()
    }

    /// 请求关掉向导。返回 `true` = **已经关了**（关着动效 / 本来就没开），调用方立刻清内容；
    /// 返回 `false` = 退场动画在跑，真正的清理由 [`Pump::take_adopt_closed`] 交回。
    ///
    /// **起点是当前进度**：进场走到 70% 就关 ⇒ 从 0.70 往回缩（不先跳到 1.0 再退）。
    pub fn begin_adopt_close(&mut self) -> bool {
        if self.scale.is_off() || (self.adopt.track.is_none() && !self.adopt.open) {
            self.adopt.open = false;
            self.adopt.track = None;
            self.adopt.close_pending = false;
            return true;
        }
        // 已经在退场 ⇒ 保持原样（重复的关闭请求不该重算起点）。
        if !self.adopt.open {
            return false;
        }
        let from = self.adopt.progress(self.elapsed_ms());
        self.adopt.open = false;
        self.adopt.track = self.adopt_track(false, from);
        false
    }

    /// 退场是否已走完（取走一次，之后返回 `false`）。**在 `update` 侧调**。
    pub fn take_adopt_closed(&mut self) -> bool {
        std::mem::take(&mut self.adopt.close_pending)
    }

    /// 退场是否正在跑（与 [`Pump::modal_closing`] 并列；本 mission 不接消息闸门，留作口径）。
    #[cfg(test)]
    pub fn adopt_closing(&self) -> bool {
        self.adopt.track.is_some() && !self.adopt.open
    }

    /// 这一帧的向导进度（0 = 完全收起，1 = 完全展开）。只采样、无副作用。
    ///
    /// `#[cfg(test)]`（AGENTS.md §6 的死代码纪律）：产品路径只经 [`Pump::adopt_frame`]（进度在
    /// `ModalFrame` 里一起给出），本函数只被 `components/motion/tests/adopt.rs` 的用例用来读
    /// 中间帧的**数值**。真接上产品路径时这里会自己变成编译错，而不是靠 `allow(dead_code)` 混过去。
    #[cfg(test)]
    pub fn adopt_progress(&self) -> f32 {
        self.adopt.progress(self.elapsed_ms())
    }

    /// 这一帧向导该画成什么样（遮罩浓度 + 卡片缩放都用它）。
    pub fn adopt_frame(&self) -> ModalFrame {
        self.adopt.frame(self.elapsed_ms())
    }
}
