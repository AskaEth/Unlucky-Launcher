//! **正文进场淡入**的轨道（M468）：切视图（Tiles ⇄ List）时正文整块从底色浮现，页头不参与。
//!
//! ## 为什么需要它（M461 自己在报告里划的那个缺口）
//!
//! M461 把磁贴的**逐格**淡入接上了泵，但那一跳里变的不只是格子：List 与 Tiles 换的是正文
//! **一整棵子树**（336 的卡片 + 详情列 ⇄ 整页宽的网格，`pages/instances.rs` 的 `list_body` /
//! `tiles_body`）。格子在里面淡入、外面的卡片面与详情列的散文硬跳 ⇒ 两者不同步。
//!
//! ## 一层幕布，不是两层（硬要求，不是口味）
//!
//! 正文里有**不透明的东西**（卡片面、列头文字、详情列散文、空态）。要让它们一起淡进来，幕布
//! 只能盖在**整棵正文子树之上**；而逐格的幕布（`motion::revealed` 的 `veil`）盖在每一格自己的
//! 边界上 ⇒ 同一格会被两层幕布叠住：
//!
//! | 叠法 | 中间帧那一格的内容透明度 | 观感 |
//! |---|---|---|
//! | 两层同向淡入（进度 `p₁`、`p₂`） | `p₁ · p₂` | 中途掉到 25%、收尾被拉长 —— 任务书明令禁止的「发灰 / 时间翻倍」 |
//! | 只有整块这一层 | `p` | 与 M461 单层同一档 |
//!
//! ⇒ 整块幕布在盖着的那一段，逐格幕布**不画**（`motion::content::row_frame` 给
//! [`RowFrame::REST`](super::RowFrame::REST)）。这不是「调曲线让它看起来还行」，而是
//! **二选一**：判据只有一处（那个采样口），不是两个参数碰巧配成一样。
//!
//! ## 两种「布局变了」不是同一件事，判据在画的那一侧
//!
//! [`Pump::replay_rows`] 的触发有两个（`app/update/instances/view_mode.rs`）：切视图、换磁贴尺寸。
//! 前者换**正文的结构**（该整块淡入），后者只换**同一份格子的分行**（容器一个像素都没动，
//! M461 的逐格错位淡入才是对的）。泵在 update 侧**看不见**这一次是哪一种：调用点只递
//! `List::Instances`，而新档位是写完 `prefs` 之后才生效的 ⇒ 判据放在**画的那一侧**：上一帧画的
//! 是哪一档（`motion::content::painted`）与这一帧的档位不同 ⇒ 切了视图，整块幕布接管；
//! 相同 ⇒ 换尺寸，逐格轨道照旧。
//!
//! ## 与行轨道同起同落
//!
//! 本轨道的跨度 = 行轨道整段（进场腿 `Short4` 200ms + 错位跨度 `min(在册格数−1, 3) × Short1`），
//! 起跑时刻与行轨道同一个 [`Pump::start_now`]。于是：
//!
//! - 两条轨道**同一帧到期** ⇒ 既不会在还没到位时被掐掉，也不会留下一段「什么也不变却还在
//!   要帧」的尾巴（M461 把那条钉成了反例：`no_scale_replays_zero_frames`）；
//! - 到期即删之后采样退化成 [`ContentFrame::STILL`]（`progress = 1.0`）⇒ 界面不会停在半透明。
//!
//! ## `MotionScale::NONE`
//!
//! [`Pump::replay_rows`] 在 `is_off()` 时连本轨道一起不起 ⇒ `content_frame` 恒 `STILL`
//! （`progress = 1.0`、`covering = false`）⇒ 页面一个 quad 都不画、`needs_frames()` 恒假。
//! 这就是任务书要的「零帧直接到终态」，不是「跑一遍 0 时长动画」。
//!
//! ## 时长为什么是 350ms（超过 §7-1 的 300ms 线）
//!
//! 350 = `Short4`(200) + 3 × `Short1`(50)，两个都是既有令牌，**本轨道没有新造任何常数**。
//! 它**等于 M461 逐格淡入的整段跨度**：切视图从点下到收尾的感知总时长与改造前**一模一样**，
//! 只是那段时间里动的是整块而不是逐格。压到 200ms 会把行轨道甩在后面 150ms（那段像素不变、
//! 帧照烧），所以选「同起同落」。

use unlucky_design::motion::Easing;

use super::super::content::Layout;
use super::{leg_fraction, Pump};

/// 一帧正文采样（视图只看这两个数，**不含任何时长**）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContentFrame {
    /// `0` = 整块还压着（幕布最浓），`1` = 到位（静息，一个 quad 都不画）。
    pub progress: f32,
    /// 这一帧该不该把正文盖住（`false` = 这一次不是「切视图」，逐格轨道照常画）。
    pub covering: bool,
}

impl ContentFrame {
    /// 静息：到位、不盖（`MotionScale::NONE` 与「没在动」恒为它）。
    pub const STILL: Self = Self {
        progress: 1.0,
        covering: false,
    };
}

/// 一条正在跑的整块轨道（`0 → 1`，单向）。
#[derive(Debug, Clone, Copy)]
struct BlockTrack {
    /// 起跑那一刻**画**的是哪一档（`None` = 之前没画过实例页）。
    from: Option<Layout>,
    /// 起手进度（`0` = 从"完全盖住"起；连点两次时接着上一轨的采样走，不闪回全盖）。
    ///
    /// 与行轨道那条「退场中途回来接着当前采样走」同一条理由（`pump/rows.rs` 的模块文档）：
    /// 起手值取**当前采样**而不是恒 0，连点两次视图 chip 才不会先跳成全不透明再淡。
    from_progress: f32,
    /// 起跑时刻（钉住相位时恒为 0）。
    start_ms: f64,
    /// 这条腿的时长（已按 `MotionScale` 缩放，= 行轨道整段）。
    duration_ms: f64,
    /// 这条腿的曲线（`transition::content_easing`：`Standard`，理由在那一处）。
    easing: Easing,
}

impl BlockTrack {
    /// `elapsed` 毫秒之后的进度（终点**逐位**是 1，起点**逐位**是 `from_progress`）。
    fn sample(&self, elapsed_ms: f64) -> f32 {
        let t = leg_fraction(elapsed_ms, self.duration_ms);
        if t >= 1.0 {
            1.0
        } else if t <= 0.0 {
            self.from_progress
        } else {
            self.from_progress + (1.0 - self.from_progress) * self.easing.sample(t)
        }
    }

    /// 这条腿走完了。
    fn done(&self, now_ms: f64) -> bool {
        now_ms - self.start_ms >= self.duration_ms
    }

    /// 这条轨道在**盖着**吗（`key` = 画这一侧当前的档位）。
    fn covers(&self, key: Layout) -> bool {
        self.from.is_some_and(|from| from != key)
    }
}

/// 整块淡入的账：起手那一档 +（可能有的）那条腿。
#[derive(Debug, Clone, Copy)]
pub(crate) struct Content {
    track: Option<BlockTrack>,
}

impl Content {
    /// 出厂态：没有轨道。
    pub(super) const fn new() -> Self {
        Self { track: None }
    }

    /// 定档 / 复位：忘掉在跑的轨道（换档之后的第一帧不该淡入）。
    pub(super) fn clear(&mut self) {
        self.track = None;
    }

    /// 布局换了：记「起手那一档」并起跑。返回 `true` = 真的插了轨道。
    ///
    /// `from` 是**画那一侧**记下的「上一帧是哪一档」（`motion::content::painted`）：
    /// 泵在 update 侧看不到新档位，所以判断「是不是切了视图」只能在采样时做（见模块文档）。
    /// `off`（`MotionScale::NONE`）时**不插轨道**——零帧到终态，不是 0 时长动画。
    ///
    /// `now_ms` 只用来算「上一轨走到的采样」：连点两次视图 chip 时上一轨还在跑，起手值接着它走
    /// （判据见 [`BlockTrack::covers`]：上一轨自己得是**在盖着**的那一种，换尺寸不算）。
    pub(super) fn play(
        &mut self,
        from: Option<Layout>,
        now_ms: f64,
        start_ms: f64,
        duration_ms: f64,
        easing: Easing,
        off: bool,
    ) -> bool {
        // 上一轨在盖着 ⇒ 从它的当前采样接着走；否则从"完全盖住"起。
        //
        // `from` 既是这一轨的起手档位，也是**上一帧画出来的**档位：上一轨的 `covers(from)`
        // 问的正是「它当时是不是在盖着」。
        let from_progress = match self.track {
            Some(track) if from.is_some_and(|from| track.covers(from)) => {
                track.sample(now_ms - track.start_ms)
            }
            _ => 0.0,
        };
        self.track = None;
        if off || duration_ms <= 0.0 {
            return false;
        }
        self.track = Some(BlockTrack {
            from,
            from_progress,
            start_ms,
            duration_ms,
            easing,
        });
        true
    }

    /// 这一帧该画成什么样（**只采样、无副作用**）。
    ///
    /// `key` = 这一帧的档位。`from == None`（起跑前还没画过实例页）时**不盖**：宁可不动，
    /// 也不许在没画过的屏上凭空淡入一次。
    pub(super) fn frame(&self, now_ms: f64, key: Layout) -> ContentFrame {
        let Some(track) = self.track else {
            return ContentFrame::STILL;
        };
        ContentFrame {
            progress: track.sample(now_ms - track.start_ms),
            covering: track.covers(key),
        }
    }

    /// 有没有腿在跑（= 要不要订阅帧）。
    pub(super) fn is_animating(&self) -> bool {
        self.track.is_some()
    }

    /// 到期即删（`Pump::expire` 调）。
    pub(super) fn expire(&mut self, now_ms: f64) {
        if let Some(track) = self.track {
            if track.done(now_ms) {
                self.track = None;
            }
        }
    }
}

impl Pump {
    /// 这一帧的正文采样（**只采样、无副作用**）：`key` = 这一帧画的是哪一档。
    pub fn content_frame(&self, key: Layout) -> ContentFrame {
        self.content.frame(self.elapsed_ms(), key)
    }

    /// 整块轨道在不在跑（日志与断言用；`needs_frames` 走 `Pump::is_animating`）。
    ///
    /// **只给测试**（M543 定桶）：零生产调用者，所以是 `cfg(test)` 而不是 `allow(dead_code)`。
    #[cfg(test)]
    pub fn content_animating(&self) -> bool {
        self.content.is_animating()
    }
}
