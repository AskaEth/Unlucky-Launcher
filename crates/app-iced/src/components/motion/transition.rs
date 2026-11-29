//! 动效**规格表**与位移数学（M256）：一次页面切换的方向/深度、两腿时长、模态的进出。
//!
//! 这一层是纯函数：不认识 iced、不认识时钟、不读环境变量。改观感只改这里的一张表。
//!
//! 唯一会写东西的是 [`log_page_start`]（M542）：一次换页一行 `[motion]` 日志——判据（`app/diag.rs` 的
//! 「用户动作的结果」那一格）、1 MiB 预算与落点都在那个函数的文档里。它不读时钟、不读环境变量，
//! 所以本层仍然可以离线复算。
//!
//! ## 为什么要有「方向」和「两腿」
//!
//! M192 只做了一次「新页从下方归位」（三个槽一张表）。M3 Expressive 的页面过渡不是这样：
//! 它是 **shared-axis**——同级换页走水平轴、进深层走纵深轴，而且**旧页反向退场**（两腿同时跑）。
//! 所以本表对每种切换给出四件东西：进场腿、退场腿、新页起点位移、旧页终点位移。
//!
//! | 切换 | 轴 | 新页从哪来 | 旧页去哪 | 进场 / 退场 |
//! |---|---|---|---|---|
//! | [`Kind::Boot`] 首屏 | 纵向 | 下方 `+X4`（16） | —— | `medium2` 300 / —— |
//! | [`Kind::Peer`] 同级换页 | 水平 | 右/左 `±X3`（±12） | 反向 `∓X2`（∓8） | `medium2` 300 / `medium1` 250 |
//! | [`Kind::Push`] 进深层（列表→详情） | 纵向 | 下方 `+X4`（16） | 上方 `-X2`（-8） | `medium1` 250 / `short4` 200 |
//! | [`Kind::Pop`] 出深层（详情→列表） | 纵向 | 上方 `-X4`（-16） | 下方 `+X2`（8） | `medium1` 250 / `short4` 200 |
//!
//! 三条口径（都有守卫）：①**进略长于出**（300>250、250>200）——M3 的进场要看得清，退场只是让位；
//! ②幅度全部落在 4px 栅格上（`Space` 令牌，不新造数字），且退场幅度**小于**进场幅度；
//! ③进/退曲线不同：进场 `Standard`（屏内元素起止都平滑），退场 `StandardAccelerate`
//! （M3 的「离场加速」口径，让旧页干脆地让出注意力）。

use unlucky_design::motion::{DurationToken, Easing, DIALOG_ENTER_SCALE};
use unlucky_design::spacing::Space;

/// 一次页面切换的方向与深度来源（判据在 `Pump::observe`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// 首屏进入：进程内第一次看到归 pages 画的屏。没有旧页。
    Boot,
    /// **同级**换页：新页在导航表里更靠右（`forward`）或更靠左。外屏（账户 / AI）来回也走这一档。
    Peer {
        /// `true` = 新页在导航顺序里更靠后（向右推进）。
        forward: bool,
    },
    /// **进深层**：同一屏里从列表进详情（导航深度 +1）。
    Push,
    /// **出深层**：详情退回列表（导航深度 -1）。
    Pop,
}

impl Kind {
    /// 稳定名字（日志 / 断言失败信息用；产品路径的消费点在 [`log_page_start`]）。
    pub const fn name(self) -> &'static str {
        match self {
            Kind::Boot => "boot",
            Kind::Peer { forward: true } => "peer-forward",
            Kind::Peer { forward: false } => "peer-back",
            Kind::Push => "push",
            Kind::Pop => "pop",
        }
    }

    /// 这一档有没有旧页参与退场（首屏没有）。产品路径的消费点在
    /// `app/update/motion_sync.rs`（M277：首屏必须丢掉 `previous_view`，否则闪一张幽灵页）。
    pub const fn has_old_page(self) -> bool {
        !matches!(self, Kind::Boot)
    }
}

/// 一次换页的 `[motion]` 行正文（纯函数：用例直接断言它，不必去截 stderr）。
///
/// 三个入参就是 [`Kind`] 的三条判据输入（`screen` / `rank` / `detail`，见 `Pump::observe`）——
/// 一行里把「结论 + 判据」都写下来：方向或深度判反了，靠这三个数就能复算，而不是只看到「换了一页」。
pub(crate) fn page_log_line(
    kind: Kind,
    screen: Option<u64>,
    rank: Option<u8>,
    detail: Option<&str>,
) -> String {
    format!(
        "page={} screen={screen:?} rank={rank:?} detail={detail:?}",
        kind.name()
    )
}

/// 记一行 `[motion]`：一次换页**起跑**时写一次——落点是
/// [`observe`](crate::app::components::motion::observe)，`kind` 为 `None`（这一拍没插轨道）时不写。
///
/// ## 为什么这一行该进日志（判据是 `app/diag.rs` 的那张表）
///
/// 它是**用户动作的结果**（一次换页 = 一次导航点击 / 一次进详情），**不是逐帧度量**：一行约 60 字节
/// ⇒ `launcher.log` 的 1 MiB 上限要 ≈1.5 万次换页才滚一次。要抓的事故是「换页方向 / 深度判错了」
/// （`shell::nav::NavItem::ALL` 与 `pages::Screen::ALL` 的次序不同，镜像过一次）——那种事故唯一
/// 可复算的证据就是这一行里的三个输入。
///
/// 写在 `motion` 这一层而不是 [`Kind`] 的方法里：`Kind` 保持纯数据；而「什么时候该落笔」是
/// **起跑成功**那一拍才知道的事，只有列表层（[`observe`](crate::app::components::motion::observe)）有那个时机。
pub(crate) fn log_page_start(
    kind: Option<Kind>,
    screen: Option<u64>,
    rank: Option<u8>,
    detail: Option<&str>,
) {
    let Some(kind) = kind else { return };
    crate::app::diag::emit(&format!(
        "[motion] {}",
        page_log_line(kind, screen, rank, detail)
    ));
}

/// 一条腿：时长档 × 缓动档（两个都是 design 令牌，不是毫秒字面量）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Leg {
    /// 时长档（经 `MotionScale` 缩放后生效）。
    pub duration: DurationToken,
    /// 缓动曲线。
    pub easing: Easing,
}

/// 一次页面切换的完整规格。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSpec {
    /// 新页那一腿。
    pub enter: Leg,
    /// 旧页那一腿（退场）。
    pub exit: Leg,
    /// 新页的**起点**位移（终点恒为 `(0, 0)`）；正值 = 内容先被推到右下再归位。
    pub enter_from: (f32, f32),
    /// 旧页的**终点**位移（起点恒为 `(0, 0)`）。
    pub exit_to: (f32, f32),
}

/// 切换 → 规格（**唯一**一张页面动效表）。
pub const fn page_spec(kind: Kind) -> PageSpec {
    // 进场腿：屏内整块内容换人，用 Standard（起止都平滑）；退场腿用 StandardAccelerate
    // （M3 的离场加速，旧页干脆让位）。
    const ENTER: Leg = Leg {
        duration: DurationToken::Medium1,
        easing: Easing::Standard,
    };
    const EXIT: Leg = Leg {
        duration: DurationToken::Short4,
        easing: Easing::StandardAccelerate,
    };
    const PEER_ENTER: Leg = Leg {
        duration: DurationToken::Medium2,
        easing: Easing::Standard,
    };
    const PEER_EXIT: Leg = Leg {
        duration: DurationToken::Medium1,
        easing: Easing::StandardAccelerate,
    };

    // 幅度：只从间距令牌取（4 的倍数），退场幅度**小于**进场幅度（M3：退场不跟进场抢注意力）。
    let far = Space::X4.dp(); // 16
    let near = Space::X3.dp(); // 12
    let short = Space::X2.dp(); // 8

    match kind {
        Kind::Boot => PageSpec {
            enter: PEER_ENTER,
            exit: PEER_EXIT,
            enter_from: (0.0, far),
            exit_to: (0.0, 0.0),
        },
        Kind::Peer { forward: true } => PageSpec {
            enter: PEER_ENTER,
            exit: PEER_EXIT,
            enter_from: (near, 0.0),
            exit_to: (-short, 0.0),
        },
        Kind::Peer { forward: false } => PageSpec {
            enter: PEER_ENTER,
            exit: PEER_EXIT,
            enter_from: (-near, 0.0),
            exit_to: (short, 0.0),
        },
        Kind::Push => PageSpec {
            enter: ENTER,
            exit: EXIT,
            enter_from: (0.0, far),
            exit_to: (0.0, -short),
        },
        Kind::Pop => PageSpec {
            enter: ENTER,
            exit: EXIT,
            enter_from: (0.0, -far),
            exit_to: (0.0, short),
        },
    }
}

/// 模态的进 / 出两腿。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModalSpec {
    /// 进场：强调减速（M3 里"出现在屏上"的主曲线）。
    pub enter: Leg,
    /// 退场：强调加速，且**短于**进场。
    pub exit: Leg,
}

/// 模态规格（唯一来源）。
///
/// 时长取 `short4`（200ms）/ `short3`（150ms）：对话框是「用户刚做了一件事的回应」，
/// 属于 M3 的短档；比起页面切换它必须更短，否则会觉得界面在拖。
#[allow(clippy::missing_const_for_fn)]
pub const fn modal_spec() -> ModalSpec {
    ModalSpec {
        enter: Leg {
            duration: DurationToken::Short4,
            easing: Easing::EmphasizedDecelerate,
        },
        exit: Leg {
            duration: DurationToken::Short3,
            easing: Easing::EmphasizedAccelerate,
        },
    }
}

/// 右栗折叠的进 / 出两腿（M257 / A2，唯一来源）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RailSpec {
    /// 展开（进）：`medium1` 250ms + `Emphasized`（M3E 强调曲线；进略长于出）。
    pub enter: Leg,
    /// 收起（出）：`short4` 200ms + `EmphasizedAccelerate`（退场比进场短 50ms，不拖）。
    pub exit: Leg,
}

/// 右栗折叠规格。
///
/// 时长口径：`14-motion-and-animation.md` §3 的 A2 行点名 `Medium1`（250）——展开用它；
/// 收起取下一档 `Short4`（200），落实 §7-1 的「进略长于出」。两条都 ≤300ms（§7-1 的硬线）。
/// 曲线取 `Emphasized*` 而不是 `Standard*`：宽度变化是「注意力转移」，不是屏内元素的常规起止。
pub const fn rail_spec() -> RailSpec {
    RailSpec {
        enter: Leg {
            duration: DurationToken::Medium1,
            easing: Easing::Emphasized,
        },
        exit: Leg {
            duration: DurationToken::Short4,
            easing: Easing::EmphasizedAccelerate,
        },
    }
}

/// **列表行增删**的规格（M305，唯一来源）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowSpec {
    /// 入场一条腿（行从「收起到静息」）。
    pub enter: Leg,
    /// 退场一条腿（行从「静息到收起」）——**必须短于**进场，退场只是让位。
    pub exit: Leg,
    /// 相邻两行的起跑间隔（错位入）。
    pub stagger: DurationToken,
    /// 最多错位几档：列表很长时不许「越往后越等」。
    pub max_stagger: u8,
    /// 进出时的纵向滑动幅度（正 = 入场从下方浮上来、退场上卷）。
    pub slide: Space,
}

/// 列表行规格。
///
/// 三条口径：①`Short4`(200) 进 / `Short3`(150) 出，都在 M3E 短档内且**进略长于出**；
/// ②错位一档 `Short1`(50)，最多 3 档（后续行 150ms 后一起走完，8 行的列表总共 350ms）；
/// ③滑动幅度取 `Space::X2`(8)——落在 4px 栅格上，且**小于**页面切换的 12/16（列表是局部变化，
/// 幅度不能盖过整屏切换）。
pub const fn row_spec() -> RowSpec {
    RowSpec {
        enter: Leg {
            duration: DurationToken::Short4,
            easing: Easing::EmphasizedDecelerate,
        },
        exit: Leg {
            duration: DurationToken::Short3,
            easing: Easing::EmphasizedAccelerate,
        },
        stagger: DurationToken::Short1,
        max_stagger: 3,
        slide: Space::X2,
    }
}

/// **进度插值**的规格（M305，唯一来源）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgressSpec {
    /// 追值那一腿（真实进度一跳，画出来的值沿这条腿追上去）。
    pub advance: Leg,
    /// 到达后的**一次**强调收束（脉冲：0→1→0，不循环）。
    pub arrive: Leg,
}

/// 进度插值规格。
///
/// 为什么追值用 `Standard` 而不是弹簧：进度是**单调读数**，回弹会让「99%」倒退回「98%」，
/// 用户读到的是「卡了」。收束用 `Emphasized` 的脉冲（见 `pump/progress.rs`）：
/// 到 100% 时亮一下再落回静息色，一次就够（循环会变成「一直在闪」）。
pub const fn progress_spec() -> ProgressSpec {
    ProgressSpec {
        advance: Leg {
            duration: DurationToken::Short4,
            easing: Easing::Standard,
        },
        arrive: Leg {
            duration: DurationToken::Short3,
            easing: Easing::Emphasized,
        },
    }
}

/// **启动成败交叉淡入**的规格（M314 / A6，唯一来源）。
///
/// 时长取 `14-motion-and-animation.md` §3 的 A6 行点名的 `medium1`（250ms ⇒ 62.5Hz 采样下
/// 15~16 帧）；曲线取 `Standard` 而**不是** `Emphasized`：A6 那句话是单向阅读的一条状态行，
/// 回弹（过冲）读起来像「又变了一次」，而 `Emphasized` 是带空间感的口径。
/// 两个值都是既有令牌，本表**没有为本轨道新造任何时长 / 曲线常数**。
pub const fn status_spec() -> Leg {
    Leg {
        duration: DurationToken::Medium1,
        easing: Easing::Standard,
    }
}

/// **正文进场淡入**的曲线（M468，唯一来源）：`Easing::Standard`。
///
/// 为什么不是行轨道进场腿那条 `EmphasizedDecelerate`（`row_spec().enter`）：那条曲线是给
/// **位置**设计的，起步就冲到 ~40%——拿它做整块**透明度**会在第一帧就把幕布砍掉近三分之二
/// （实测 `progress = 0.425 @ 16ms`），观感是"一帧跳完、剩 15% 拖两百多毫秒"。`Standard`
/// 两端缓、中段陡，既没有那一跳，也不会拖出一条看得见的淡尾；这与 [`page_spec`] 的进场腿
/// 同一条口径（`transition.rs` 里那句「屏内整块内容换人，用 `Standard`」）。
///
/// **时长不在本表**：跨度必须等于行轨道整段（`Short4` 进场腿 + 错位档 × `Short1`），
/// 由 `pump/layout.rs::replay_rows` 现算（两条轨道同起同落，见 `pump/content.rs` 的模块文档）。
pub const fn content_easing() -> Easing {
    Easing::Standard
}

/// 一帧页面采样（**只读**：`pages/render.rs::render` 每帧取一次，不起轨道）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageFrame {
    /// 新页位移（终点恒 `(0,0)`）。
    pub enter: (f32, f32),
    /// 旧页位移（起点恒 `(0,0)`）。
    pub exit: (f32, f32),
    /// 旧页是否还该被画出来（退场腿没走完）。`false` ⇒ 调用方**不要**再画旧页。
    pub exiting: bool,
}

impl PageFrame {
    /// 静息：新页在位、没有旧页。`MotionScale::NONE` 下**恒为**这个值（位移严格 0）。
    pub const STILL: Self = Self {
        enter: (0.0, 0.0),
        exit: (0.0, 0.0),
        exiting: false,
    };
}

/// 一帧模态采样。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModalFrame {
    /// 要不要把这一层画出来（`false` ⇒ 不画遮罩也不画卡片）。
    pub visible: bool,
    /// `0` = 刚起手（缩小 + 遮罩最淡），`1` = 完全展开（缩放 1.0 + 遮罩最浓）。
    pub progress: f32,
}

impl ModalFrame {
    /// 没有弹窗。
    pub const HIDDEN: Self = Self {
        visible: false,
        progress: 0.0,
    };
}

/// 模态的起始缩放（design 令牌 `DIALOG_ENTER_SCALE` 的再导出：视图侧只认这一条路径）。
pub const MODAL_SCALE_FROM: f32 = DIALOG_ENTER_SCALE;

/// 模态当前缩放：`progress = 0` 时是 [`MODAL_SCALE_FROM`]，`1` 时是 1.0。
pub fn modal_scale(progress: f32) -> f32 {
    let p = progress.clamp(0.0, 1.0);
    MODAL_SCALE_FROM + (1.0 - MODAL_SCALE_FROM) * p
}

/// 端点固定的线性插值：`progress = 0` → `from`，`progress = 1` → `0`。取整到整像素。
///
/// 为什么取整：整页位移落在整像素上，动画期间文字不会因亚像素采样而发虚（M192 的同一口径）；
/// 末帧恒为 `(0, 0)` ⇒ 与静息逐像素相同。
pub fn enter_offset(from: (f32, f32), progress: f32) -> (f32, f32) {
    let remaining = 1.0 - progress.clamp(0.0, 1.0);
    ((from.0 * remaining).round(), (from.1 * remaining).round())
}

/// 从 `(0, 0)` 走到 `to` 的位移（旧页退场）。取整口径同上。
pub fn exit_offset(to: (f32, f32), progress: f32) -> (f32, f32) {
    let done = progress.clamp(0.0, 1.0);
    ((to.0 * done).round(), (to.1 * done).round())
}
