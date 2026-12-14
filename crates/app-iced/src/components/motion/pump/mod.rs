//! 帧泵的**纯逻辑**：时间轴 / 页面切换轨道 / 模态轨道 / 采样。
//!
//! 这一层不认识 iced、不认识线程、不读环境变量——那些都在 [`super`]。分开的理由很实际：
//! 「帧间隔上限」「结束后必须清空」这两条守卫是**算术性质**，用本地 `Pump` 直接摆时间轴就能判死，
//! 不必起窗口、不必等真实时间（那两条最容易写成「看起来在跑」的假绿）。
//!
//! ## 四条轨道（M256 / M257 / M300）：页面两腿 + 模态进出 + 两条宽度轨，各走各的时间轴（互不替代）
//!
//! | 轨道 | 触发 | 结束 |
//! |---|---|---|
//! | 页面 | 内容标识变了（[`Pump::observe`]） | 两腿里长的那条走完 |
//! | 模态 | 弹窗开 / 关（[`Pump::observe_modal`] / [`Pump::begin_modal_close`]） | 进场转 [`Modal::Open`]（**不再要帧**）、退场转 [`Modal::Hidden`] |
//! | 向导浮层（M549） | 导入向导开 / 关（[`Pump::observe_adopt`] / [`Pump::begin_adopt_close`]） | 同上（进稳态不占帧）；**与模态并列的第二条浮层轨**，理由见 `pump/adopt.rs` |
//! | 右栗折叠（M257） | 右栗档位变（[`Pump::observe_rail`]，拆出档走 [`Pump::snap_rail`]） | 主进度走完一条腿（`medium1` / `short4`） |
//! | 左轨折叠（M300） | 导航轨折叠档变（[`Pump::observe_nav`]，启动按落盘档对表走 [`Pump::snap_nav`]） | 同上（**同一张** [`super::transition::rail_spec`]） |
//! | 主题淡入（M313） | 换浅 / 深色（[`Pump::observe_theme`]） | 一条腿走完（复用模态进场 `short4`，不新造常数） |
//! | 布局（M461） | 切视图 / 换磁贴尺寸（[`Pump::replay_rows`]，**复用行轨道那一份账**） | 最后一行（含错位）的进场腿走完 |
//! | 正文（M468） | 同上（同一次 `replay_rows`，判据是**切了视图**） | 与行轨道**同一帧**到期（跨度 = 行轨道整段） |
//!
//! D31：时长/缓动是**表**（[`super::transition`]），页面只许按表取——它只能说「我要换页了」。
//!
//! M432：页面切换的**进场腿**可以改由 design 的 `Spring` 驱动（公式与阈值口径在 `pump/spring_leg.rs`，
//! 起跑 / 采样 / 到期的时间轴在 `pump/page.rs`）。**默认关闭**——只有调用方显式
//! [`Pump::use_page_spring`] 才走那条腿；退场腿与其它轨道不受影响。
//!
//! 页面那一段（结构体 + 起跑 / 采样 / 到期判据）拆在 `pump/page.rs`：本文件收工在 400 行硬线上。

use unlucky_design::motion::{DurationToken, MotionScale, Spring};

// M549：导入向导浮层的**独立轨道**（不进模态那台单例单主的状态机，理由见 `pump/adopt.rs`）。
mod adopt;
// M468：切视图时**正文**整块淡入的轨道（与行轨道同起同落，见 `pump/content.rs`）。
mod content;
mod launch;
mod layout;
mod lists;
mod modal;
mod page;
mod progress;
mod rail;
mod rows;
mod spring_leg;
mod theme;

use super::transition::{modal_spec, Kind};
pub(crate) use adopt::Adopt;
pub(crate) use content::Content;
pub use content::ContentFrame;
pub use launch::{Launch, LaunchFrame};
pub use lists::List;
pub(crate) use lists::Lists;
pub(crate) use modal::Modal;
pub(crate) use page::PageTrack;
pub(crate) use progress::{Progress, ProgressFrame};
pub(crate) use rail::RailTrack;
pub(crate) use rows::RowFrame;
pub(crate) use spring_leg::SpringLeg;
pub(crate) use theme::Theme;
pub use theme::ThemeFrame;

/// 逐帧**推进时间轴**的最短间隔（16 ms ≈ 60 次/秒）。
///
/// ⚠️ **这只卡「采样与布局推进」，不卡整窗重绘。** 两个频率必须分开看：
///
/// | 什么 | 频率 | 由谁决定 |
/// |---|---|---|
/// | 时间轴推进 / 位移采样（本常量） | ≤62.5 次/秒 | 这里 |
/// | **整窗重绘** | **跟随渲染器**：软件渲染实测 ≈**970 帧/秒**（一次 300 ms 的换页 ≈**290 次整窗重绘** ≈ **0.30 核·秒**）；GPU 档被 AutoVsync 限到 40~60 | `window::frames()` 一订阅，iced_winit 每条消息后都 `request_redraw()`（iced_winit-0.14.1 `src/lib.rs:1222-1240`） |
pub const FRAME_MS: f64 = 16.0;

/// 单次推进的**最大步进**（4 帧 = 64 ms）。
///
/// 为什么需要它：`advance` 的 dt 来自「上一帧到现在」，而空闲期根本没有帧——醒来的第一帧如果
/// 按真实流逝（秒~分钟级）结算，`duration` 当场就被跨过 ⇒ 到期轨道被立刻删除 ⇒ 动画一帧走完
/// （M192 r1 复审 P1-1 就是这么暴露的）。起点由 `motion::observe` 重置，这里再兜一道：
/// **任何一次采样最多只吃掉 4 帧的时长**，掉帧/被挂起时宁可把动画放慢，也不许把它一次性抹掉。
pub const MAX_STEP_MS: f64 = FRAME_MS * 4.0;

/// 帧泵：一条时间轴 + 最多一条页面轨道 + 一个模态状态机。
///
/// **默认是关的**（`MotionScale::NONE`）：产品启动时由 `App::on_boot` 按档位打开，而
/// `pages_demo` 这类截图 harness 从不打开——D30 的「同一份代码出同一张图」因此不受动效影响。
#[derive(Debug)]
pub struct Pump {
    scale: MotionScale,
    /// `Some(ms)` = 钉住相位（多帧序列图取证；见 `ULL_MOTION_AT`）。
    pin: Option<f64>,
    now_ms: f64,
    pending_ms: f64,
    page: Option<PageTrack>,
    /// 页面切换**进场腿**的弹簧（M432）：`None` = 令牌时长 + 缓动（旧路径，默认）。
    page_spring: Option<Spring>,
    modal: Modal,
    /// 右栗折叠轨道（M257）：`Some` = 宽度正在 `48 ⇄ 展开档` 之间走。
    rail: Option<RailTrack>,
    /// 右栗的目标档（`true` = 展开）。没有轨道时进度就是它的终值。
    rail_open: bool,
    /// 左轨（导航轨）折叠轨道（M300）：与右栗**并列**的另一条宽度轨（`64 ⇄ 88`）。
    nav: Option<RailTrack>,
    /// 左轨的目标档（`true` = 展开 88）。出厂展开；启动时按落盘档由 [`Pump::snap_nav`] 对表。
    nav_open: bool,
    /// 导入向导浮层的轨道（M549）：与模态**并列**的另一条浮层轨（弹窗与向导会叠着开），
    /// 见 `pump/adopt.rs`。
    adopt: Adopt,
    /// 列表行增删的轨道（M305/M313）：按列表分账的两份清单 + 在跑的可见度轨道，
    /// 见 `pump/rows.rs` 与 `pump/lists.rs`。
    rows: Lists,
    /// 主题交叉淡入（M313）：两块板之间那条腿，见 `pump/theme.rs`。
    theme: Theme,
    /// 启动成败交叉淡入（M314 / A6），见 `pump/launch.rs`。
    launch: Launch,
    /// 正文整块淡入（M468）：切视图时的那一层幕布，见 `pump/content.rs`。
    content: Content,
    /// 进度插值 + 收束脉冲（M305），见 `pump/progress.rs`。
    progress: Progress,
    /// 退场走完了、等调用方真正关掉那个框（[`Pump::take_modal_closed`] 取走一次）。
    close_pending: bool,
    screen: Option<u64>,
    /// 该屏在**导航轨**上的次序（`shell::nav::NavItem::ALL` 下标；`None` = 不在轨上）。
    rank: Option<u8>,
    detail: Option<String>,
    painted: bool,
    samples: u64,
}

impl Pump {
    /// 出厂态：关着、没跑过、没有轨道。
    pub const fn new() -> Self {
        Self {
            scale: MotionScale::NONE,
            pin: None,
            now_ms: 0.0,
            pending_ms: 0.0,
            page: None,
            page_spring: None,
            modal: Modal::Hidden,
            rail: None,
            rail_open: false,
            nav: None,
            nav_open: true,
            adopt: Adopt::new(),
            rows: Lists::new(),
            theme: Theme::new(),
            launch: Launch::new(),
            content: Content::new(),
            progress: Progress::new(),
            close_pending: false,
            screen: None,
            rank: None,
            detail: None,
            painted: false,
            samples: 0,
        }
    }

    /// 定档（启动一拍调一次）。
    ///
    /// 顺带**重置内容标识**：iced 会在处理 `Boot` 之前先问一次 `view()`（实测：那一帧早于
    /// `on_boot` 的日志），于是「第一帧」发生在档位还没定下来的时候。不重置的话首屏入场就被那次
    /// 预渲染吃掉了（`painted = true`），之后标识再没变过 ⇒ Boot 槽永远不跑。
    pub fn configure(&mut self, scale: MotionScale, pin: Option<f64>) {
        self.scale = scale;
        self.pin = pin;
        self.painted = false;
        self.screen = None;
        self.rank = None;
        self.detail = None;
        self.pending_ms = 0.0;
        self.modal = Modal::Hidden;
        // 定档时右栗按出厂档（收起）复位：定档之后的第一帧画的就是 48，不会先画一次展开态。
        self.rail = None;
        self.rail_open = false;
        // 左轨出厂是**展开**（`UiPrefs::nav_collapsed` 的出厂值 false）。落盘过折叠档的会话由
        // `app/update/motion_sync.rs` 在定档之后 `snap_nav` 对表（那里的判据是「没有轨在跑」）。
        self.nav = None;
        self.nav_open = true;
        // M549：向导浮层同样复位（换档之后的第一帧不该接着上一档的进度画）。
        self.adopt = Adopt::new();
        // M305：定档即复位两条新轨道。行清单**不**在这里猜（第一次观察只对表，见 `rows.rs`）。
        self.reset_rows();
        self.reset_progress();
        // M313：主题淡入同样复位（换档之后的第一帧不该淡入）。
        self.theme.clear();
        self.launch.clear();
        // M468：正文整块淡入同样复位（换档之后的第一帧不该淡入）。
        self.content.clear();
        self.close_pending = false;
        if scale.is_off() {
            // 关掉动效 = 直接落终态：把在跑的轨道清掉，而不是让它跑一遍 0 时长。
            self.page = None;
        }
    }

    /// 当前档位。
    pub fn scale(&self) -> MotionScale {
        self.scale
    }

    /// 已推进的帧数（守卫与 `ULL_TICK_TRACE` 用）。
    pub fn samples(&self) -> u64 {
        self.samples
    }

    /// 时间轴（毫秒）。
    #[cfg(test)]
    pub fn now_ms(&self) -> f64 {
        self.now_ms
    }

    /// 现在有没有动画在跑（= 要不要订阅帧）。
    pub fn is_animating(&self) -> bool {
        self.page.is_some()
            || self.rail.is_some()
            || self.nav.is_some()
            || self.rows.any_animating()
            || self.progress.is_animating()
            || self.theme.is_animating()
            || self.launch.is_animating()
            || self.content.is_animating()
            || self.adopt.animating()
            || matches!(self.modal, Modal::Opening { .. } | Modal::Closing { .. })
    }

    /// 左轨的宽度轨道是否在跑（`motion_sync` 用它判「该不该按落盘档对表」）。
    pub fn nav_animating(&self) -> bool {
        self.nav.is_some()
    }

    /// 轨道起点的口径：钉住相位时恒为 0（进度只取决于钉住值，与"谁在第几帧起跑"无关）。
    fn start_now(&self) -> f64 {
        if self.pin.is_some() {
            0.0
        } else {
            self.now_ms
        }
    }

    /// 当前动画时刻（钉住相位时恒为钉住值）。
    fn elapsed_ms(&self) -> f64 {
        self.pin.unwrap_or(self.now_ms)
    }

    /// 把某一档时长换算成实际毫秒（`MotionScale` 是唯一缩放口）。
    fn leg_ms(&self, duration: DurationToken) -> f64 {
        f64::from(self.scale.ms(duration))
    }

    // ------------------------------------------------------------ 页面切换（`page.rs`）

    /// 内容**标识**变了就起跑对应的一档；**必须在 update 侧调**（见 `App::sync_motion`）。
    ///
    /// 三条判据（顺序即优先级）：
    /// 1. 第一次看到**归 pages 画的屏** → [`Kind::Boot`]；
    /// 2. 屏变了 → [`Kind::Peer`]，方向由**屏在导航表里的先后**决定（更靠后的屏 = 向右推进）；
    /// 3. 屏没变但详情变了 → 列表→详情 = [`Kind::Push`]（深一层）、详情→列表 = [`Kind::Pop`]，
    ///    两个不同的详情之间横跳按同级处理。
    ///
    /// `screen == None`（账户页 / AI 独立页：它们不走 `pages/render.rs::render`）**只记标识、不起跑**。
    ///
    /// 返回 `true` = 真的起跑了新轨道（调用方要重置帧基准，见 [`MAX_STEP_MS`]）。
    pub fn observe(&mut self, screen: Option<u64>, rank: Option<u8>, detail: Option<&str>) -> bool {
        let kind = if !self.painted {
            self.painted = true;
            screen.map(|_| Kind::Boot)
        } else if self.screen != screen {
            match (self.screen, screen, self.rank, rank) {
                // 左右方向 = **用户在导航轨上看到的次序**（`rank`），不是内部屏键的大小：
                // 两者顺序不同（`Screen::ALL` 里 Settings 在 Logs 前，导航轨里 Logs 在 Settings
                // 前）⇒ 用屏键会把 Logs↔Settings 镜像。同 rank（Download / Content 共用导航项）
                // 时退到屏键比大小，方向仍是"向后 / 向前"。
                (Some(old_key), Some(new_key), Some(old_rank), Some(new_rank)) => {
                    Some(Kind::Peer {
                        forward: (new_rank, new_key) > (old_rank, old_key),
                    })
                }
                // 从「不归 pages 画」的屏回来：没有旧页可退，按首屏那一档的入场方向。
                (_, Some(_), _, _) => Some(Kind::Boot),
                _ => None,
            }
        } else if screen.is_some() && self.detail.as_deref() != detail {
            Some(match (self.detail.is_some(), detail.is_some()) {
                (false, true) => Kind::Push,
                (true, false) => Kind::Pop,
                // 两个不同的详情之间横跳：深度没变，按同级换内容处理。
                _ => Kind::Peer { forward: true },
            })
        } else {
            None
        };

        self.screen = screen;
        self.rank = rank;
        if self.detail.as_deref() != detail {
            self.detail = detail.map(str::to_owned);
        }
        kind.is_some_and(|kind| self.play_page(kind))
    }

    // ------------------------------------------------------------ 模态

    // ------------------------------------------------------------ 时间轴

    /// 推进时间轴。返回 `true` = 这一帧真的推进了（进度变了 ⇒ 要重画）。
    ///
    /// 四步：①不满 [`FRAME_MS`] 就不动（采样上限）②**单次最多吃 [`MAX_STEP_MS`]**（掉帧 /
    /// 被挂起 / 空闲醒来的第一帧都不许一次性跨过时长）③到期的轨道**当场删除**（这是「空闲不烧帧」
    /// 的唯一出口）④钉住相位时时间轴不前进（取证专用）。
    pub fn advance(&mut self, dt_ms: f64) -> bool {
        if !self.is_animating() {
            self.pending_ms = 0.0;
            return false;
        }
        if dt_ms.is_finite() && dt_ms > 0.0 {
            // ②：上限不是「省事」，是正确性——stale 的帧基准（空闲整段）会把轨道一帧杀完。
            self.pending_ms += dt_ms.min(MAX_STEP_MS);
        }
        if self.pending_ms < FRAME_MS {
            return false;
        }
        let step = std::mem::take(&mut self.pending_ms);
        if self.pin.is_none() {
            self.now_ms += step;
        }
        self.samples += 1;
        self.expire();
        true
    }

    /// 到期轨道当场清掉（③）。
    fn expire(&mut self) {
        let now = self.elapsed_ms();
        // 页面：到期判据问腿自己——弹簧活多久由 `settle_ms(阈值)` 决定，不由令牌时长决定
        // （按令牌判会把还在走的弹簧当场掐掉，见 `page.rs`）。
        if let Some(track) = self.page {
            if now - track.start_ms >= self.page_lifetime_ms(&track) {
                self.page = None;
            }
        }
        if let Some(track) = self.rail {
            if now - track.start_ms >= track.duration_ms {
                self.rail = None;
            }
        }
        if let Some(track) = self.nav {
            if now - track.start_ms >= track.duration_ms {
                self.nav = None;
            }
        }
        // M305：行与进度各自清理（各自的「到期即删」出口，见两个子模块）。
        self.expire_rows(now);
        self.expire_progress(now);
        // M313：主题淡入的腿（记的两块板留着，见 `pump/theme.rs` 的模块文档）。
        self.theme.expire(now);
        self.launch.expire(now);
        // M549：向导浮层（进 / 出两腿共用一条轨道；到期结局见 `Adopt::expire`）。
        self.adopt.expire(now);
        // M468：正文幕布与行轨道同起同落（跨度由 `replay_rows` 算成同一段）。
        self.content.expire(now);
        let spec = modal_spec();
        match self.modal {
            Modal::Opening { start_ms } if now - start_ms >= self.leg_ms(spec.enter.duration) => {
                self.modal = Modal::Open
            }
            Modal::Closing { start_ms, .. }
                if now - start_ms >= self.leg_ms(spec.exit.duration) =>
            {
                self.modal = Modal::Hidden;
                self.close_pending = true;
            }
            _ => {}
        }
    }
}

/// `elapsed / duration` 夹到 `0..=1`（`duration <= 0` ⇒ 直接到位，不产生 NaN）。
fn leg_fraction(elapsed: f64, duration: f64) -> f32 {
    if duration <= 0.0 {
        return 1.0;
    }
    (elapsed / duration).clamp(0.0, 1.0) as f32
}

impl Default for Pump {
    fn default() -> Self {
        Self::new()
    }
}
