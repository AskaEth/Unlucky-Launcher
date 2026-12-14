//! 应用消息：单一大枚举。
//!
//! 纪律：本枚举是**唯一**的消息类型，`view` 产出的所有回调都必须落到这里；组件库与页面层
//! 各自用自己的 `Message`（组件契约 §2 的泛型纪律），由 `view` 做一次 `.map` 接上。
//!
//! ## 三类输入（M90）
//!
//! | 来源 | 变体 | 落点 |
//! |---|---|---|
//! | 窗口/框架 | `Boot` / `WindowReady` / `Window(Id, Event)` / `WindowClosed` / `Frame` / `Captured` / 三个 caption | [`super::update`] 直接处理 |
//! | **时间** | `Frame`（忙碌，33 ms 闸门）+ `Heartbeat`（空闲，1 Hz） | presenter 的 TICK 节拍：`backend.tick` + `drain_events` + `apply` |
//! | **页面** | `Page(pages::Message)` | 导航 → `AppState::navigate`；启动/停止 → `AppCommand` |

use iced::{window, window::Direction};

use unlucky_presenter::router::Route;

use crate::pages;
use crate::shell::NavItem;

use super::components;

/// 崩溃窗自绘标题栏 / 缩放热区的动作（M604）。
///
/// 与无参的 [`Message::DragWindow`] / [`Message::Minimize`] / [`Message::ToggleMaximize`] /
/// [`Message::Close`] 一一对应，只是落点换成**崩溃窗** `Id`（`App::windows.crash`）。
#[derive(Debug, Clone, Copy)]
pub enum CrashChrome {
    /// 按住标题栏拖窗。
    Drag,
    /// 边缘热区开始缩放。
    ResizeStart(Direction),
    /// 最小化。
    Minimize,
    /// 最大化 / 还原。
    ToggleMaximize,
    /// 关闭这一扇窗（**不退进程**）。
    Close,
}

/// 消息（单一大枚举）。
#[derive(Debug, Clone)]
pub enum Message {
    /// 启动即发一次（daemon 的 boot 返回的 `Task` 里，排在 `window::open` 之后）。
    Boot,
    /// 一扇窗真的开了：`window::open_events()` 的落点（M602）。
    ///
    /// 生产路径只发 `Some(id)`；`None` 臂保留给「身份未知」这一诊断档（与改前 `window::latest()`
    /// 的返回值同形）。**这里只认领、不猜**（M604）：身份由 `window::open` 的返回值写进状态
    /// （`App::set_main_window` / 崩溃窗开窗那一拍），本消息只打「这扇窗是 main 还是 crash，
    /// 还是未知」那一行日志。未知 id 不会被当成主窗——PlanDoc/15 §2.2 明令禁止「第一个窗口
    /// 就是主窗」这种猜测。
    WindowReady(Option<window::Id>),
    /// 系统主题探测结果（只可能在**交互模式**出现，截图模式必有主题）。
    SystemTheme(iced::theme::Mode),
    /// 一帧画完。**只在需要 33 ms 节拍时订阅**：截图通道 / 有 Busy-Running 实例 / 有未过期
    /// toast / 派发后的 3 s 观察窗（见 `subscription::needs_frames`）。
    Frame,
    /// **空闲态**的 1 Hz 心跳：`Task::perform(sleep(1s))` 的自续链，用来替代空闲时的帧循环
    /// （M90 r3 / P2-2）。它保证 `theme::config_poll_due` 仍按「30 × 33 ms ≈ 1 秒」的
    /// presenter 语义跑，外部 CLI/AI 改配置后主题 1 秒内生效。
    Heartbeat,
    /// 窗口事件（M90：`Resized` 决定布局档位，600 / 840 两条断点靠它生效）。
    ///
    /// M602：**带窗口归属**（PlanDoc/15 §2.3）。daemon 下 `window::events()` 本来就给 `(Id, Event)`，
    /// 这里只是把 `Id` 送进 `update`；落点按 `Id` 取主窗，不做「当前活动窗口」这种隐式全局。
    Window(window::Id, window::Event),
    /// 一扇窗被关闭（`window::close_events()` 的落点）。
    ///
    /// daemon **不会**因「所有窗口关闭」而退出（`iced-0.14.0/src/daemon.rs:19-24`），所以退出条件
    /// 必须显式写：**主窗 `Closed` ⇒ `iced::exit()`（崩溃窗开着也一样）**；崩溃窗关闭只关它
    /// 自己（`windows.crash` 清空、报告留着重开）。
    WindowClosed(window::Id),
    /// 窗口句柄（M93：`window::run` 探测出的 raw handle；`None` = 拿不到，整窗 α 无法下发）。
    ///
    /// M604：按 id 落到对应那扇窗（`Windows::set_hwnd`）——两扇窗各自下整窗 α / DWM 圆角，
    /// 不再只有主窗那一份句柄。
    WindowHandle(window::Id, Option<isize>),
    /// 页面消息（导航 / 启动 / 停止 / 占位动作）。
    Page(pages::Message),
    /// 中文字体就绪步骤回来了（M641）：载荷是这一步的终态（`Downloading` / `Ready` / `Failed`…）。
    ///
    /// 这一步在构造之后由应用显式发起（[`Message::Boot`] 与切语言各一次），执行体在 iced
    /// 执行器线程上（`app/update/font.rs::font_step`）。构造期一次都不发（债务台账 P18）。
    FontPrepared(crate::fonts::install::CjkInstall),
    /// **AI 助手栏 / 独立页**的消息（M104：三档状态、输入框、拖拽、键盘）。
    ///
    /// 为什么不走 `pages::Message`：助手栏是**外壳级视图**（它挂在任何页面右边），不是某一页的
    /// 消息；塞进页面枚举还要动 `app/update/page_messages.rs` 的穷尽 match（那个文件正被未合的
    /// M101 改），绕开它就少一处 rebase 面。落点是 `app/update/agent.rs`。
    Agent(crate::shell::agent::Message),
    /// 外壳导航轨点选（`src/shell/nav.rs` 的回调仍然发这一条；收到就翻成同一个路由跳转）。
    ///
    /// M90 起产品界面用 `pages` 里的真 `NavigationRail`，这条变体是给**外壳回退路径**
    /// （`Route::Agent`）留的——`shell` 不在本 mission 的 scope 里，不能删它的消息。
    Select(NavItem),
    /// 收起 / 展开左侧导航轨（**M300**）。
    ///
    /// 为什么不复用 [`Message::Select`]：那个变体的唯一语义是「导航项 → 路由」（`route_of` 是
    /// 全仓唯一的转换点）。把「折叠」塞进去会让 `route_of` 多出一条不是路由的分支，而它的
    /// 清白正是两条导航入口共用同一套页面语义的前提。落点在 `app/update/nav.rs`。
    ToggleNav,
    /// 按下标题栏 → 拖窗。
    DragWindow,
    /// 边缘热区：开始缩放（方向由坐标决定）。
    ResizeStart(Direction),
    /// 最小化。
    Minimize,
    /// 最大化/还原。
    ToggleMaximize,
    /// 关窗退出。
    Close,
    /// 崩溃窗的自绘标题栏 / 缩放热区动作（M604）。
    ///
    /// 为什么不复用上面那五个无参变体：那五个的落点按 `windows.main`（主窗身份）取 id，第二扇窗
    /// 点「关闭」会把**主窗**关掉。窗口归属必须进 payload（PlanDoc/15 §2.3），这里用一组
    /// 带角色的动作而不是给五个变体各加一个 `Id`（那样 `shell` 就要认识窗口身份）。
    CrashChrome(CrashChrome),
    /// 主窗入口：重新打开崩溃报告窗（M604；崩溃窗被用户关掉之后的那条路）。
    ///
    /// 只由主窗标题栏那一枚 chip 发出；落点是 `app/crash_window.rs::open_crash_report`。
    OpenCrashReport,
    /// 崩溃页的 AI 按钮（M605）：未分析 ⇒ 起一轮；已分析 ⇒ **只切到助手页**。
    ///
    /// 落点是 `app/crash_analysis.rs::on_crash_assistant`（判据与提示词都在那个文件里）。
    CrashAssistant,
    /// 展开 / 收起崩溃页的「分析没能开始」提示（M605）。
    ///
    /// 它只是一行可展开的提示：崩溃页在任何 AI 失败路径下都还是**同一页**，不变成错误页。
    CrashToggleFailure,
    /// 截图回来了。
    ///
    /// M604：带**目标窗角色**（`--screenshot-window`），取证日志才会写 `window=main|crash`。
    Captured(crate::cli::ShotWindow, window::Screenshot),
    /// gallery（组件库 harness）里的演示交互。
    Demo(components::gallery::DemoMessage),
    /// 模态对话框（M187）：主/次按钮、遮罩、展开、导出、打开文件夹、复制路径。
    Dialog(super::dialog::Message),
    /// 导入已有版本向导（M223）：打开 / 选版本 / 选目标 / 预检 / 确认 / 关闭。
    ///
    /// 落点是 `app/update/adopt.rs`。页面只发一条入口意图
    /// （`pages::Message::Action(pages::Action::Import)`），向导自己的四段状态都在这里收口。
    Adopt(super::adopt::AdoptMessage),
}

/// 外壳导航项 → 路由（导航项只在一级页之间有对应；AI 项对应 [`Route::Agent`]）。
///
/// 这是 `NavItem → Route` 的**唯一**转换点：外壳（`src/shell/nav.rs`）与页面导航轨（`NAV` 表在
/// `pages/nav.rs`；`pages` 的 `mod nav` 是私有的、也没再导出，所以 `app` 里写不出它的路径）最终都落到
/// 同一个 `Route`，所以两条入口不会各走一套页面语义。
pub(super) fn route_of(nav: NavItem) -> Route {
    match nav {
        NavItem::Instances => Route::Instances,
        NavItem::Download => Route::Download,
        NavItem::Logs => Route::Logs,
        NavItem::Settings => Route::Settings,
        NavItem::Ai => Route::Agent,
        // 轨底头像位（M114）：账户是一级页，但**不在主序列**里
        NavItem::Account => Route::Accounts,
    }
}

/// 路由 → 外壳导航项（[`route_of`] 的逆；外壳 rail 与 caption 键都按它高亮）。
///
/// `Route::Detail(_)` 高亮「实例」（与 `Route::nav()` 同源）。
pub(super) fn nav_item_of(route: &Route) -> NavItem {
    match route {
        Route::Instances | Route::Detail(_) => NavItem::Instances,
        // M109：内容库与版本管理共用「下载」那一个导航项（B1 裁定）
        Route::Download | Route::Content => NavItem::Download,
        Route::Logs => NavItem::Logs,
        Route::Settings => NavItem::Settings,
        Route::Agent => NavItem::Ai,
        Route::Accounts => NavItem::Account,
    }
}
