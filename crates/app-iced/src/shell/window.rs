//! 窗口级外壳（M604）：chrome 角色 / 无边框框架 / 崩溃窗整棵树。
//!
//! ## 为什么从 `shell/mod.rs` 搬出来
//!
//! 「第二扇窗」让原来那套无参消息（`DragWindow` / `Minimize` / `ToggleMaximize` / `Close` /
//! `ResizeStart`）不再够用：它们按主窗身份取 id，崩溃窗的标题栏若沿用就会**打到主窗上**。
//! 这一层把「窗口角色 → 该发哪条消息」收成一个 [`Chrome`]，`titlebar` 与缩放热区只问它。
//!
//! ## 视觉三件（PlanDoc/15 §4.5）
//!
//! | 项 | 崩溃窗 | 落点 |
//! |---|---|---|
//! | 自绘标题栏 | **享有**：与主窗同一个 `titlebar` 画法（品牌标记 + 标题 + 三键），`decorations: false` 同源设置 | 本文件 [`crash_window`] + `shell/mod.rs::titlebar` |
//! | DWM 圆角 | **享有**：`Message::WindowHandle(crash_id, hwnd)` 之后与主窗同一判据、同一 FFI（按窗一份指纹） | `app/update/appearance.rs` |
//! | 整窗 α | **享有**：同一 `appearance.window_opacity`，按窗下 `SetLayeredWindowAttributes` | `app/appearance.rs` |
//!
//! 本机是 Windows Server SKU，DWM 圆角本来就不画（M599 分类 `server_sku`）——崩溃窗那条结论
//! 因此是「与主窗同源、同口径」，不是崩溃窗自己的缺陷。

use iced::widget::{column, container, mouse_area, space, stack};
use iced::{window::Direction, Alignment, Element, Length};

use unlucky_design::elevation::MaterialLayer;
use unlucky_design::spacing::Space;

use crate::app::{CrashChrome, Message};
use crate::cli::ForcedState;
use crate::theme::Ui;

use super::{filled, titlebar};

/// 一扇窗的外壳角色（决定标题栏 / 缩放热区发哪一族消息）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Chrome {
    /// 主窗：沿用 M90 以来的无参消息。
    Main,
    /// 崩溃报告窗：动作带 `CrashChrome` 负载，落点按崩溃窗 `Id`。
    Crash,
}

impl Chrome {
    /// 拖动标题栏。
    pub(super) fn drag(self) -> Message {
        match self {
            Chrome::Main => Message::DragWindow,
            Chrome::Crash => Message::CrashChrome(CrashChrome::Drag),
        }
    }

    /// 最小化。
    pub(super) fn minimize(self) -> Message {
        match self {
            Chrome::Main => Message::Minimize,
            Chrome::Crash => Message::CrashChrome(CrashChrome::Minimize),
        }
    }

    /// 最大化 / 还原。
    pub(super) fn toggle_maximize(self) -> Message {
        match self {
            Chrome::Main => Message::ToggleMaximize,
            Chrome::Crash => Message::CrashChrome(CrashChrome::ToggleMaximize),
        }
    }

    /// 关闭这一扇窗（主窗的落点显式退进程；崩溃窗只关它自己）。
    pub(super) fn close(self) -> Message {
        match self {
            Chrome::Main => Message::Close,
            Chrome::Crash => Message::CrashChrome(CrashChrome::Close),
        }
    }

    /// 边缘热区开始缩放。
    pub(super) fn resize(self, direction: Direction) -> Message {
        match self {
            Chrome::Main => Message::ResizeStart(direction),
            Chrome::Crash => Message::CrashChrome(CrashChrome::ResizeStart(direction)),
        }
    }
}

/// 崩溃报告窗的整棵树：自绘标题栏 + 内容槽位（`pages/logs` 的诊断组件）。
///
/// 标题栏、缩放热区、根容器底色与主窗是**同一套代码**（[`titlebar`] / [`window_frame`]），
/// 只有消息族不同（[`Chrome::Crash`]）。没有背景图层：崩溃窗不铺用户的背景图。
pub fn crash_window<'a>(
    ui: &'a Ui,
    title: &'a str,
    forced: Option<ForcedState>,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    let work_area = column![titlebar(ui, title, forced, Chrome::Crash, None), content]
        .width(Length::Fill)
        .height(Length::Fill);
    window_frame(ui, None, work_area.into(), None, Chrome::Crash)
}

/// 无边框窗口的「外壳壳子」：背景层 + 工作区 + 两条缩放热区 + 根容器底色。
///
/// ## 圆角生效时**不**内缩热区（M116）
///
/// Win11 / Server 2025 的 DWM 圆角是**合成层**的裁切：它只改「画出来的像素」，**不改窗口矩形**，
/// 也不改命中测试（`WM_NCHITTEST` / 我们的 `mouse_area` 走的仍是整窗矩形）。所以：
///
/// - 标题栏拖动面、三个 caption 键（46×48）、东/南两条 4px 缩放热区**都不动**；
/// - 角上那一小块（圆角弧以外的像素）在屏幕上看不见，但仍会响应——落在南侧热区里就是缩放、
///   落在标题栏里就是拖动。两者都是无害的常规操作，比「内缩后角上出现 4px 死区」更好；
/// - 反过来**不能**把根容器改成圆角容器来「配合」外框：那只会在四角露出底色方块
///   （背景图/画布被裁成圆弧而外框仍然方），是自绘圆角的经典失败形态。
///
/// ⚠️ 上一条是本机**读不到**的部分：RDP 断连导致抓屏失效（见 `DevDocs/artifacts/m116/README.md`），
/// 「角上那块到底响不响应」没有任何像素证据，只有「DWM 不改窗口矩形」这条 API 事实。
/// 真机验收时请按 M116 报告里的清单补一条「在圆角窗口上拖边缩放仍命中」的手测。
pub(super) fn window_frame<'a>(
    ui: &'a Ui,
    background: Option<Element<'a, Message>>,
    work_area: Element<'a, Message>,
    overlay: Option<Element<'a, Message>>,
    chrome: Chrome,
) -> Element<'a, Message> {
    // 无边框窗口没有系统缩放边框 → 自己给两条热区（东/南）。
    // **必须叠层而不是兄弟列**：当兄弟列会吃掉 4px 布局宽（右留白变 28、caption 按钮离窗角 4px，
    // 视觉复审 P3-1）。叠层容器自己铺满，再用 align 把 4px 热区贴到边上，布局宽保持 1180。
    // 东侧热区从标题栏下方开始，避免吃掉三个 caption 按钮最右 4px 的点击区。
    let thickness = ui.space(Space::X1);

    let east = container(
        column![
            space::vertical().height(ui.metrics().titlebar_height),
            resize_edge(
                (Length::Fixed(thickness), Length::Fill),
                iced::mouse::Interaction::ResizingHorizontally,
                chrome.resize(Direction::East),
            ),
        ]
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::End);

    let south = container(resize_edge(
        (Length::Fill, Length::Fixed(thickness)),
        iced::mouse::Interaction::ResizingVertically,
        chrome.resize(Direction::South),
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_y(Alignment::End);

    // 背景在最底层（M93 / D34）。有背景层时**根容器不再盖实色画布**：否则那张不透明的
    // `Canvas` 会把背景图整块挡住（r2 实测：panel α=1 时背景完全看不见）。
    // 各面板（标题栏 / 导航轨 / 卡片 / 页头带）自己画底色，空隙里露出的就是背景图。
    // 拖拽层（M104）压在最上面：它只在「按下右栗分隔条」期间存在，作用是把指针 x 变成拖拽消息
    // （`mouse_area::on_move` 只在自己的边界内回报坐标，所以这一层必须铺满整窗）。
    let has_background = background.is_some();
    let shell = match (background, overlay) {
        (Some(layer), Some(overlay)) => stack![layer, work_area, east, south, overlay],
        (Some(layer), None) => stack![layer, work_area, east, south],
        (None, Some(overlay)) => stack![work_area, east, south, overlay],
        (None, None) => stack![work_area, east, south],
    };

    container(shell)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_theme| {
            if has_background {
                container::Style::default()
            } else {
                filled(ui.layer(MaterialLayer::Canvas))
            }
        })
        .into()
}

/// 窗口缩放热区（透明；玻璃/底色由根容器提供）。
///
/// 拖动时调 `window::drag_resize(id, direction)`——Windows/X11 走 winit 原生实现，
/// **macOS 返回 `NotSupported`**（M60 Q4），如实登记在交接文档里。
fn resize_edge<'a>(
    size: (Length, Length),
    interaction: iced::mouse::Interaction,
    message: Message,
) -> Element<'a, Message> {
    let (width, height) = size;

    mouse_area(container(space::horizontal()).width(width).height(height))
        .interaction(interaction)
        .on_press(message)
        .into()
}
