//! 启动期的取证环境变量解析（`ULL_START_ROUTE` / 动效三个开关）。
//!
//! 从 `app/update.rs` 原样搬出（那个文件在 M105/M106/M109/M113 之后贴着 400 行硬线）：
//! **纯函数、无状态**，只是取值表长到了十条。M192 在这里加的是动效那一组
//! （[`motion_scale`] / [`env_motion_pin`] / [`env_motion_fixture`]）：档位策略只有这一处，
//! 帧泵自己不读环境变量。

use unlucky_design::motion::{MotionScale, Spring, SPRING_EXPRESSIVE_SPATIAL_DEFAULT};
use unlucky_presenter::router::Route;

// M602：启动那一拍的事实入日志（纯搬出）
mod boot_log;

pub(crate) use boot_log::record_boot_log;

/// 取证开关 `ULL_START_ROUTE` 的取值解析（`settings` / `instances` / `download` / `content` / `logs`）。
///
/// 为什么是环境变量：`crates/app-iced/src/cli.rs` 不在 M93 的 scope，而外观矩阵必须在**设置页**上
/// 出图。语义与 `ULL_APPEARANCE_*` / `ULL_TICK_TRACE` 一致：只影响这一次进程。
pub(super) fn env_start_route() -> Option<Route> {
    match std::env::var("ULL_START_ROUTE").ok()?.trim() {
        "instances" => Some(Route::Instances),
        "download" => Some(Route::Download),
        "logs" => Some(Route::Logs),
        "settings" => Some(Route::Settings),
        // M104：AI 独立页也要能直达（三态矩阵的 Detached 那张）
        "agent" => Some(Route::Agent),
        // M109：内容库（截图矩阵要能直达；页面内的四条侧栏不在路由里）
        "content" => Some(Route::Content),
        // M114：账户页的 D30 矩阵要能直达（`cli.rs` 不在本 mission 的 scope）
        "accounts" => Some(Route::Accounts),
        _ => None,
    }
}

/// 动效档位与相位钉住（M192）：帧泵**只在产品的 `on_boot` 里定档**。
///
/// ## 为什么档位在这里算
///
/// 三个输入只有启动这一拍齐全：①是不是截图通道（`--screenshot`）②实际渲染后端
/// （`backend::effective_kind()`，不是 `--renderer` 的请求值）③`ULL_MOTION` 的强制值。
/// 帧泵自己（`components::motion`）不读环境变量，它只接受一个 [`MotionScale`]——这样动效策略
/// 只有一处，测试也不必摆环境变量。
///
/// | 条件 | 档位 | 为什么 |
/// |---|---|---|
/// | `ULL_MOTION=off` | `NONE` | 一键关（排障 / 想量基线时用） |
/// | 截图通道，且没给 `ULL_MOTION_AT` | `NONE` | D30：出图不许有动画（否则第 3 帧抓到中间态，图就不可复现） |
/// | CPU 渲染（`tiny-skia`） | `HALF` | 时长减半 = 帧数减半。位移是**布局量**，CPU 档最贵的就是逐帧重排 |
/// | 其余（`wgpu`） | `STANDARD` | —— |
/// | `ULL_MOTION=half` / `full` | 强制 | 覆盖上表（出图矩阵要在 GPU 上量同一段动效） |
///
/// 「减少动效」的用户开关**还不存在**（`core/src/setting` 里没有 animation key，见报告 follow-up），
/// 所以本函数只认上面这些来源。
pub(super) fn motion_scale(screenshot: bool, gpu: bool, pinned: bool) -> MotionScale {
    match std::env::var("ULL_MOTION").ok().as_deref().map(str::trim) {
        Some("off") | Some("none") => return MotionScale::NONE,
        Some("half") => return MotionScale::HALF,
        Some("full") => return MotionScale::STANDARD,
        _ => {}
    }
    if pinned {
        // 取证相位优先于「截图必须静」，否则多帧序列图一张都出不来。
        return MotionScale::STANDARD;
    }
    if screenshot {
        return MotionScale::NONE;
    }
    if gpu {
        MotionScale::STANDARD
    } else {
        MotionScale::HALF
    }
}

/// 页面进场腿的弹簧（M466）：设置位 + 取证开关 → `motion::use_page_spring` 的实参。
///
/// ## 为什么判据在这里
///
/// 与 [`motion_scale`] 同一条纪律：帧泵自己不读环境变量，也不读配置——它只接受「用哪根弹簧」
/// 这一个决定。设置位从 `pages::appearance::State::page_spring` 来（落盘键 `ui.motion.page_spring`），
/// 环境变量 `ULL_MOTION_SPRING` 是**取证用**的旁路（D30：同一个二进制要能只靠环境变量跑成两种
/// 样子，比如给 `ULL_MOTION_AT` 那套多帧序列图分别拍开 / 关两版）。
///
/// | 输入 | 结果 |
/// |---|---|
/// | `ULL_MOTION_SPRING=off` / `none` | `None`（强制关：临时排查用） |
/// | `ULL_MOTION_SPRING=on` | 默认弹簧（**覆盖**设置位） |
/// | 其它 / 没设 | 设置位为真 ⇒ 默认弹簧，为假 ⇒ `None` |
///
/// 「默认弹簧」是 [`SPRING_EXPRESSIVE_SPATIAL_DEFAULT`]：M432 量过它在这四个位移幅度上的稳定时间
/// （12px 236.5ms / 16px 255.0ms，都没破 M3E 的 300ms 硬线），且欠阻尼的过冲在半像素取整后看不
/// 见——数字与推导在 `pump/spring_leg.rs` 的模块文档里。
pub(super) fn page_spring(enabled: bool) -> Option<Spring> {
    match std::env::var("ULL_MOTION_SPRING")
        .ok()
        .as_deref()
        .map(str::trim)
    {
        Some("off") | Some("none") => None,
        Some("on") => Some(SPRING_EXPRESSIVE_SPATIAL_DEFAULT),
        _ if enabled => Some(SPRING_EXPRESSIVE_SPATIAL_DEFAULT),
        _ => None,
    }
}

/// `ULL_MOTION_AT=<ms>`：把动画时钟钉在某一毫秒（多帧序列图取证）。
///
/// 语义与 `ULL_APPEARANCE_*` / `ULL_DIALOG_FIXTURE` 一致：只影响这一次进程。没有它，第 3 帧落在
/// 动画的哪个相位取决于这台机器的渲染速度 —— 那样「0% / 50% / 100% 三张图」是抓阄抓出来的。
pub(super) fn env_motion_pin() -> Option<f64> {
    std::env::var("ULL_MOTION_AT")
        .ok()?
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|ms| ms.is_finite() && *ms >= 0.0)
}

/// `ULL_MOTION_FIXTURE`：第 1 帧之后**真的**做一次状态变化（多帧序列图靠它）。
///
/// 为什么要制造变化：页面主体的入场只在「内容标识变了」时起跑（`motion::observe`），而截图通道
/// 从第一帧起画的就是同一页——不制造一次真实的路由变化，就没有可拍的动效。
#[derive(Debug, Clone)]
pub(super) enum MotionFixture {
    /// 跳到一个一级页（走「换页」那一档）。
    Route(Route),
    /// 「列表 → 详情」：先回列表（第 1 帧），再点进第一条实例（第 2 帧）。
    Detail,
}

/// `ULL_MOTION_FIXTURE=<instances|download|logs|settings|content|detail>`。
pub(super) fn env_motion_fixture() -> Option<MotionFixture> {
    Some(match std::env::var("ULL_MOTION_FIXTURE").ok()?.trim() {
        "instances" => MotionFixture::Route(Route::Instances),
        "download" => MotionFixture::Route(Route::Download),
        "logs" => MotionFixture::Route(Route::Logs),
        "settings" => MotionFixture::Route(Route::Settings),
        "content" => MotionFixture::Route(Route::Content),
        "detail" => MotionFixture::Detail,
        _ => return None,
    })
}

/// `ULL_MOTION_FIXTURE_AT=<秒>`：启动后第 N 次心跳（≈第 N 秒）**真的**导航一次。
///
/// ## 为什么需要它（真机空闲取证）
///
/// 复审 r1 要求「空闲 ≥10 s 后点一次导航轨，看 `[tick] motion=` 涨多少」。本机工作区所在会话
/// 没有前台窗口（`GetForegroundWindow()==0`），合成鼠标事件（`mouse_event` 与
/// `PostMessage(WM_LBUTTONDOWN)` 都试过）递不进 iced 的输入层，所以这里换一条**同构**的路：
/// 由 1 Hz 心跳（空闲态本来就有的消息）在第 N 秒做一次真实的路由跳转。
///
/// 两条路在 `update` 之后**完全同一段代码**：消息 → `sync_motion`（起跑）→ `subscription()`
/// （同一拍看见轨道）→ `frames()`。差别只在「消息是谁产生的」，而这正是 P1 要验的那一段。
pub(super) fn env_motion_fixture_at() -> Option<u32> {
    std::env::var("ULL_MOTION_FIXTURE_AT")
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|beats| *beats > 0)
}

/// `ULL_PERF_WALK=<步数>`：空闲态按 1 Hz 依次发**真实消息**（M580 的流程取证，见 `update/perf_walk.rs`）。
///
/// 本机递不进合成鼠标输入（`GetForegroundWindow()==0`，见 [`env_motion_fixture_at`] 的文档），
/// 所以「切三页 + 点两次按钮 + 进一次详情」由这一条走同一条 `Message` 通路。只影响这一次进程。
pub(super) fn env_perf_walk() -> Option<u32> {
    std::env::var("ULL_PERF_WALK")
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|steps| *steps > 0)
}

/// `ULL_MOTION_FIXTURE_CLOSE_AT=<帧号>`：第 N 帧**真的**把一个浮层关掉（M549，M559 扩到对话框）。
///
/// ## 为什么需要它（M547 点名的唯一硬缺口）
///
/// 到 M545 为止一共六条浮层 / 动效钩子，没有一条能在第 N 帧**关**一个浮层：
///
/// | 钩子 | 它做的唯一一件事 | 为什么关不掉浮层 |
/// |---|---|---|
/// | `ULL_MOTION_AT` | 把泵时钟钉在某一毫秒（[`env_motion_pin`]） | 只钉时钟，不产生任何状态变化 |
/// | `ULL_MOTION_FIXTURE` / `_AT` | 一次路由跳（[`env_motion_fixture`] / [`env_motion_fixture_at`]） | 只改屏键，浮层开关不在路由里 |
/// | `ULL_NAV_COLLAPSED` | 把左轨**起点**钉在折叠端（[`env_nav_collapsed`]） | 只写 `prefs.nav_collapsed`，不是浮层 |
/// | `ULL_NAV_FOLD_FIXTURE` | 发一条 `Message::ToggleNav`（[`env_nav_fold_fixture`]） | 同上：碰的是左轨宽度 |
/// | `ULL_DIALOG_FIXTURE` | **开**一个崩溃弹窗（`app/update/dialog_fixture.rs`） | 只有「开」；关由本条变量管（M559 起） |
/// | `ULL_ADOPT_STATE` | 造一张向导在位的**静态**图（`app/adopt/`） | 只造在位状态，不产生开关变化 |
///
/// 后果就是本条 mission 之前的状态：**退场腿的单调性只有单测证据、没有像素证据**（单测能证明
/// 采样序列递减，证明不了那一帧真的被画到屏幕上）。
///
/// ## 两个消费者（同一个帧号、同一个变量）
///
/// 「第 N 帧真的关掉一个浮层」只定义一次，两个浮层各判各的前提、各发各的真实关闭消息：
///
/// | 消费者 | 定义处 | 命中条件 | 发出的消息 |
/// |---|---|---|---|
/// | `App::adopt_close_fixture` | `app/update/motion_sync.rs` | `adopt_form.open` | `Message::Adopt(Close)` |
/// | `App::dialog_close_fixture` | `app/update/dialog/close_fixture.rs` | `state.dialogs.current().is_some()` | `Message::Dialog(Dismiss)` |
///
/// 同一帧两个浮层都开着 ⇒ **各关各的**：两条并列轨道（`pump/adopt.rs` / `pump/modal.rs`）、
/// 两份互不相干的待关（`take_adopt_closed` / `take_modal_closed`），两条消息也各自只碰自己那层。
/// 共用而不是各开一个变量的理由：一份出图命令里两个浮层的关帧不该各漂各的，纪律（帧号、闸门、
/// 不写泵状态）也该只写一遍。
///
/// ## 为什么单位是**帧号**
///
/// 出图通道里泵时钟通常被 `ULL_MOTION_AT` **钉住**（`Pump::elapsed_ms` 恒为钉住值）⇒ 任何按毫秒 /
/// 秒计的触发条件都永远不会到点。会前进的量只有帧计数（`App::frames`，`on_frame` 每帧 +1），
/// `CAPTURE_AT_FRAME` 也只数帧。所以这条钩子的单位只能是帧号——写成「第 2 帧」时，钉住相位的
/// 那一帧就能稳定拍到退场途中。
///
/// ## 纪律：与 [`env_nav_fold_fixture`] 同一族
///
/// 只影响这一次进程。**产品路径读不到它**：两个消费点的第一句都是
/// `if !self.has_screenshot() { return false; }`（与 `app/update/nav/fixture.rs` 同一个谓词、
/// 同一条口径）。夹具关浮层走的是用户点关闭 / 点遮罩的同一条落点（`Form::close` →
/// `motion::begin_adopt_close` / `on_dialog` → `close` → `motion::begin_modal_close`），
/// 不直接写泵的状态。
pub(in crate::app) fn env_motion_fixture_close_at() -> Option<u32> {
    std::env::var("ULL_MOTION_FIXTURE_CLOSE_AT")
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|frames| *frames > 0)
}

/// `ULL_DL_PROGRESS_FIXTURE=<from>,<to>`：出图通道在**落在下载页上的第一帧**报两次安装进度（M663）。
///
/// 为什么需要它：进度条唯一的绘制点是 `pages/download/install.rs` 的 `motion::progress::frame`，
/// 轨道只由 update 侧 `Download::from_snapshot` 的 `observe` 起跑；真读数来自后端事件，而截图
/// 通道在第 3 帧落盘——事件来不及，`state.install` 到那一帧还是 `None`，面板连「进度已知」都进不去。
///
/// 两次读数走产品同一个落点：消费点 `capture.rs::download_progress_fixture` 只写
/// `state.install` + `refresh_view()`，于是同一拍里 `from` 认条、`to` 起一腿 200ms 的追值轨道，
/// 中间值由泵算而不是塞进模型。**不按帧号判进度**：实测第 1 帧可能早于 `ULL_START_ROUTE` 的导航。
///
/// 纪律：只影响这一次进程（消费点第一句是 `has_screenshot()`）；**不改主题 / 尺寸 / 路由**——要拍
/// 进度条用 `ULL_START_ROUTE=download`。泵时钟被 `ULL_MOTION_AT` 钉住，所以不能用毫秒/秒触发。
pub(in crate::app) fn env_download_progress_fixture() -> Option<(f32, f32)> {
    parse_download_progress_fixture(std::env::var("ULL_DL_PROGRESS_FIXTURE").ok()?.as_str())
}

/// [`env_download_progress_fixture`] 的**纯解析**（用例直接喂字符串，不碰进程环境）。
///
/// 语义只有一条：两个 `0..=1` 的有限小数、且 `from < to`。其余一律 `None`。
pub(in crate::app) fn parse_download_progress_fixture(raw: &str) -> Option<(f32, f32)> {
    let (from, to) = raw.split_once(',')?;
    let from: f32 = from.trim().parse().ok()?;
    let to: f32 = to.trim().parse().ok()?;
    (from.is_finite()
        && to.is_finite()
        && (0.0..=1.0).contains(&from)
        && (0.0..=1.0).contains(&to)
        && from < to)
        .then_some((from, to))
}

/// `ULL_NAV_COLLAPSED=1`：出图通道直接把左轨钉在**折叠档**（M300）。
///
/// ## 为什么出图必须靠它，而不是靠配置文件
///
/// 截图通道**不读用户配置**（D30：同一份代码在两台机器上要出同一张图，见 `construct.rs` 里
/// 外观/语言/主题那几处同样的处理）。而折叠态与展开态是两张必须同页同主题的交付图 ⇒ 需要一条
/// 只影响这一次进程的显式开关，与 `ULL_APPEARANCE_*` / `ULL_TOAST_FIXTURE` 同族。
///
/// 产品路径读不到它：只有 `--screenshot` 时 `construct.rs` 才会问这个函数。
pub(in crate::app) fn env_nav_collapsed() -> bool {
    matches!(
        std::env::var("ULL_NAV_COLLAPSED").ok().as_deref(),
        Some("1" | "true" | "yes")
    )
}

/// `ULL_NAV_FOLD_FIXTURE=collapse|expand`：出图通道**真的**把左轨走到这一端（M545）。
///
/// ## 为什么需要它（四条现有钩子合起来也拍不到「折叠途中」）
///
/// 左轨那条宽度轨道只有一个起跑点：`motion::observe_nav`，而它只有 `Message::ToggleNav` 的落点
/// （`app/update/nav.rs:47`）会调。四条现有钩子没有一条碰它：`ULL_MOTION_AT` 只钉时钟、
/// `ULL_NAV_COLLAPSED` 只在 `app/state/construct.rs:212` 里把起点定在某一端、
/// `ULL_MOTION_FIXTURE` / `ULL_MOTION_FIXTURE_AT` 只做一次路由跳
/// （`app/update/motion_sync.rs:103` / `:136`）。于是取证进程里泵的 `nav` 轨道**恒为 `None`**，
/// `Pump::nav_progress` 只能给严格 0.0 / 1.0 ⇒ 像素上只剩 64 / 88 两个端值。
///
/// ## 纪律：与 [`env_nav_collapsed`] 同一族
///
/// 只影响这一次进程。**产品路径读不到它**：唯一读处是 `app/update/nav/fixture.rs`，而那里第一句
/// 就是 `if !self.has_screenshot() { return false; }`（与 `construct.rs:211` 那处
/// `if app.options.screenshot.is_some()` 同一条口径）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum NavFoldFixture {
    /// 走到折叠档（64）。
    Collapse,
    /// 走到展开档（88）。
    Expand,
}

impl NavFoldFixture {
    /// 词表解析（`collapse` / `expand`，与文档、日志里那两个词逐字相同）。
    pub(in crate::app) fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "collapse" => Some(Self::Collapse),
            "expand" => Some(Self::Expand),
            _ => None,
        }
    }

    /// 日志与文档用的那个词。
    pub(in crate::app) const fn key(self) -> &'static str {
        match self {
            Self::Collapse => "collapse",
            Self::Expand => "expand",
        }
    }

    /// **终点**是不是折叠档（`true` = 64）。
    ///
    /// 起跑方向就是「从当前档走到这一端」：`app/update/nav/fixture.rs` 用它判那一拍要不要发
    /// `Message::ToggleNav`（发出去一定朝这一端走，因为 `ToggleNav` 是翻档）。
    pub(in crate::app) const fn target_collapsed(self) -> bool {
        match self {
            Self::Collapse => true,
            Self::Expand => false,
        }
    }
}

/// `ULL_NAV_FOLD_FIXTURE` 的薄壳（词表在 [`NavFoldFixture::parse`]）。
pub(in crate::app) fn env_nav_fold_fixture() -> Option<NavFoldFixture> {
    NavFoldFixture::parse(std::env::var("ULL_NAV_FOLD_FIXTURE").ok()?.as_str())
}

/// `ULL_INSTANCE_VIEW=tiles|list` / `ULL_INSTANCE_TILE=small|medium|large`：出图通道把实例页的
/// 两个档位钉死（M455）。
///
/// 与 [`env_nav_collapsed`] 同一族、同一条纪律：截图通道不读用户配置（D30），而
/// 「List / Tiles × 三档尺寸」是四张必须可复现的交付图 ⇒ 需要一条只影响这一次进程的显式开关。
/// 词表与 `presenter::prefs::{InstanceView, TileSize}` 的落盘词**逐字相同**（那边是唯一真源），
/// 认不出的值一律退回出厂（`tiles` / `medium`）——出图变量写错时宁可给一张默认图，也不要
/// 因为一个拼写错误让进程起不来。
pub(in crate::app) fn env_instance_view() -> unlucky_presenter::prefs::InstanceView {
    use unlucky_presenter::prefs::InstanceView;

    std::env::var("ULL_INSTANCE_VIEW")
        .ok()
        .map_or(InstanceView::default(), |raw| {
            InstanceView::from_key_value(raw.trim())
        })
}

/// `ULL_INSTANCE_QUERY=<文本>`：出图通道把实例页**搜索框**里的关键词钉死（M457）。
///
/// 四张交付图（列表 / 磁贴 × 有结果 / 空结果）里有两张必须**有一个非空关键词**，而
/// 「打开启动器后像用户一样打字」在离屏截图通道里做不到 ⇒ 需要这条只影响这一次进程的开关。
///
/// 与另外两条不同的是：它**没有词表**。关键词是任意文本，认不出的值也没有「退回出厂」的
/// 说法——空串就是出厂（不过滤），其余原样进搜索框。空值（`ULL_INSTANCE_QUERY=`）等价于不设。
pub(in crate::app) fn env_instance_query() -> String {
    std::env::var("ULL_INSTANCE_QUERY").unwrap_or_default()
}

/// 磁贴尺寸的取证开关（词表同 `ui.instances.tile_size`：`small` / `medium` / `large`）。
pub(in crate::app) fn env_tile_size() -> unlucky_presenter::prefs::TileSize {
    use unlucky_presenter::prefs::TileSize;

    std::env::var("ULL_INSTANCE_TILE")
        .ok()
        .map_or(TileSize::default(), |raw| {
            TileSize::from_key_value(raw.trim())
        })
}

/// `ULL_CRASH_WINDOW=1`：出图通道直接开一扇崩溃报告窗（M604），内容用 `pages/logs` 的内嵌
/// 崩溃样例。
///
/// ## 为什么需要这条夹具
///
/// 「主窗 + 崩溃窗同屏」是 M604 的**视觉取证**要求（PlanDoc/15 §4.7），而真崩溃要跑一场游戏、
/// 在本机不可复现。这条开关只打开**窗口与内容**，判据（只有崩溃类结局才开窗）仍由
/// `app/crash_window.rs::is_crash_class` 守着——它不走收尾事件链，产品路径不读它
/// （不设这个变量时一个分支都不进）。
///
/// 与 `ULL_DIALOG_FIXTURE` / `ULL_LOGS_FIXTURE` 同一族：只影响这一次进程，用于出图 / 冒烟。
pub(in crate::app) fn crash_window_fixture() -> bool {
    matches!(
        std::env::var("ULL_CRASH_WINDOW").ok().as_deref(),
        Some("1" | "true" | "yes")
    )
}
