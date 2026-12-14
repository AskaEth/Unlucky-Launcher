//! 首屏骨架（**不做业务**）：自绘标题栏 + 左侧导航轨 + 内容区 + **右侧 AI 助手栏**（M104）。
//!
//! ## 与参考判据的对应（`research/12b-component-fidelity.md`）
//!
//! | 部件 | 参考 | 令牌落点 |
//! |---|---|---|
//! | 标题栏高度 | 16.2 桌面标题栏 **40**（登记偏离） | `LM.titlebar_height = 48`（M63 §1.4/R13 桌面档，令牌优先） |
//! | 标题栏按钮 | 16.5 官方图标 **24** → 本项目 **20**（M86 项目偏离，用户点名「图标稍大」） | `icons::CAPTION_PX`（令牌 `TITLEBAR_CAPTION_ICON_PX`）+ `LM.titlebar_button_width = 46` |
//! | 页头 | 16.1 官方 AppBar **64**；本项目 **56** | `LM.page_header_height = 56`（已有偏离登记） |
//! | 卡片 | 3.x Outlined，圆角取**规格卡 16**（`Large`；组件表 `OutlinedCard` 的官方值是 12）、`OutlineVariant` 1px、卡片层底 | `Ui::card_shape()` + `STROKE_PX` |
//! | 字级 | 16.4 标题 `TitleLarge`；卡片 `TitleMedium` / `BodySmall` | `Ui::style` / `Ui::emphasized` |
//!
//! 导航轨在 [`nav`] 子模块里（12b §5 的判据表也在那边）。
//!
//! 一屏只出现 4 档字号（22 / 16 / 14 / 12），且**没有实心 accent**（rubric K2：一屏最多一个实心
//! Primary，骨架期一个都不要）。阴影只给浮层，骨架里没有浮层，所以**全屏零阴影**（rubric K3）。

mod nav;
mod title_icon;
// M604：窗口级外壳（chrome 角色 / 无边框框架 / 崩溃窗整棵树）——从本文件搬出，给第二扇窗让位
mod window;

pub use window::crash_window;
pub(super) use window::Chrome;

/// AI 助手栏与 AI 独立页（M104）：**物理目录是 `crates/app-iced/src/pages/agent/`**，
/// 用 `#[path]` 挂到外壳的命名空间。
///
/// 为什么是 `#[path]` 而不是在 `pages/mod.rs` 加一行 `mod agent;`：`pages/mod.rs` 是四条页面线
/// 共用的声明文件（M104 的 scope 没给它），而右栏是**外壳的一部分**（它挂在任何页面右边）。
/// 先例是 `app/mod.rs` 挂 `../components/mod.rs`。物理路径只有一份，逻辑名字有两个用途：
/// 宿主（右栏）归外壳，视图（会话组件）归页面目录。
#[path = "../pages/agent/mod.rs"]
pub(crate) mod agent;

// M114：轨底账户头像位的状态也归外壳（`NavItem` + `RailAccount` 一起导出）。
pub use nav::{NavItem, RailAccount};

use iced::widget::text::LineHeight;
use iced::widget::{button, column, container, mouse_area, row, text};
use iced::Theme as IcedTheme;
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Pixels, Shadow};

use unlucky_design::color::Role;
use unlucky_design::elevation::MaterialLayer;
use unlucky_design::icons::IconKind;
use unlucky_design::typography::TypeRole;

use unlucky_i18n::Lang;

use crate::app::components::interaction::{self, Interaction};
use crate::app::Message;
use crate::cli::ForcedState;
use crate::icons;
use crate::theme::Ui;

/// 导航轨的一帧状态（M114）：主序列高亮项 + 轨底账户头像位。
///
/// 绑成一个结构体是为了让 [`view_with_account`] 的参数停在 8 个以内（clippy `too_many_arguments`），
/// 也把「这两个值永远一起传」这件事写进类型：谁加导航项都绕不开轨底那一格。
pub struct NavRail {
    /// 高亮哪个主序列项（账户页是 `NavItem::Account`）
    pub selected: NavItem,
    /// 轨底头像位的状态（**按值持有**：它是每帧现算的，引用会让整棵树的生存期挂到临时值上）
    pub account: nav::RailAccount,
}

/// 整棵树（**内容槽位版**）：外壳画标题栏 / 缩放热区 / 导航轨 / 右栏，中间那块交给调用方。
///
/// 产品页的唯一入口（M90 r2 / P1-1；M104 起多两样东西：右侧助手栏与拖拽取指针层；
/// M114 起导航轨还会画轨底的账户头像位）。
///
/// 分工写死：
///
/// - 本模块负责：标题栏（拖动面 = **整条 48px 栏里从窗口左缘到第一个 caption** 的 `mouse_area`，
///   没有单独的 8px 热区；三个 caption 键各 46×48）、东/南两条缩放热区（各 `Space::X1` = 4px）、
///   导航轨、右栏、根容器底色；
/// - 调用方负责：`content`（页面内容区）。它拿到的可用宽度是 `窗口宽 − rail 88 − 右栏`，
///   而页面自己的 `layout::frame_metrics` 仍以**中栏可用宽**为输入（M104 的 `content_width`）。
///
/// 面板 α（D36 / M93）不从这里传：它是**表面色**的属性，唯一施加点是 `Ui::layer`
/// （`crate::theme`）。外壳的根容器 / 标题栏 / 导航轨都走 `ui.layer(..)`，因此自动同源。
///
/// 产品页入口：**内容槽位 + 背景层 + 右栏 + 拖拽层 + 轨底账户头像位**。
///
/// `background` 由 `pages::appearance::layer` 产出（已与 `Message::Page` 映射过）；垫在 `stack!`
/// 最底层，于是「面板 α < 1」时能真的看见它——这就是 D34 在像素上的落点。
///
/// `notice` 是标题栏右边的可选入口（M604：崩溃报告窗关掉之后的「重新打开」）。`None` 时
/// 标题栏与 M602 逐节点相同。
// 10 个形参：M104 的 `right`/`overlay`、M106 的 `lang`（导航轨标签按语言取词），
// 加上 M114 把「高亮项 + 轨底账户态」捆成的 `NavRail`（捆它是为了少一个形参）。
// M604 再加 `notice` 这一格：它是标题栏里的一枚可选入口，不属于页面。
// 再拆就得动 `app/view.rs` / `account_page.rs` 的调用点，而那正是 M104/M105/M109 反复设锚点的
// 地方——先就地 `allow`（主线原本也在这条上 `allow`），等下次合流再结构体化。
#[allow(clippy::too_many_arguments)]
pub fn view_with_account<'a>(
    ui: &'a Ui,
    nav_state: NavRail,
    app_title: &'a str,
    background: Option<Element<'a, Message>>,
    content: Element<'a, Message>,
    right: Option<Element<'a, Message>>,
    overlay: Option<Element<'a, Message>>,
    notice: Option<Element<'a, Message>>,
    forced: Option<ForcedState>,
    lang: Lang,
) -> Element<'a, Message> {
    // 右栏（M104）是 `row` 的**第三个兄弟**而不是叠层：它是布局宽度的一部分，压在上面会让
    // 中栏以为自己还有那么宽（那就是任务里禁止的「溢出」）。它的宽度由 `agent::docked` 自己声明。
    // M106：导航轨标签按当前界面语言取词（`lang` 一路从 `App::lang()` 递进来）。
    // M114：`nav_state` 只影响轨底那一格，`right`/`overlay` 的语义一字未动。
    let mut work = row![
        nav::rail(ui, nav_state.selected, &nav_state.account, forced, lang),
        content
    ]
    .width(Length::Fill)
    .height(Length::Fill);
    if let Some(right) = right {
        work = work.push(right);
    }

    let work_area = column![titlebar(ui, app_title, forced, Chrome::Main, notice), work]
        .width(Length::Fill)
        .height(Length::Fill);

    window::window_frame(ui, background, work_area.into(), overlay, Chrome::Main)
}

// ---------------------------------------------------------------- 标题栏

/// 自绘标题栏：`[品牌标记] [标题]` + 三个 caption 键。
///
/// ## 品牌标记（M379）放在**拖动热区里层**
///
/// 左侧那一段（标记 + 标题）整体是拖动面（`mouse_area(..).on_press(DragWindow)`）。标记刻意画在
/// **这个 `mouse_area` 的内部**，而不是并排成第二个兄弟：`iced_widget` 的 `image` 不实现
/// `on_event`（对鼠标事件返回 `Ignored`），所以事件会冒到拖动层——点图标也能拖窗，热点区
/// 与加标记前逐像素相同（从窗口左缘到第一个 caption 键）。
///
/// 标记的边长与间距取 `Component::TopAppBar` 的微度量（见 [`title_icon`]），栏内左内边距同源：
/// 加标记之前那个 `ui.space(Space::X4)` 现在从 `pad_start` 读，**值没变（16）**。
fn titlebar<'a>(
    ui: &'a Ui,
    title: &'a str,
    forced: Option<ForcedState>,
    chrome: Chrome,
    notice: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let metrics = ui.metrics();
    let bar_metrics = title_icon::metrics();

    // 拖动热区：从窗口左缘到第一个按钮（按钮自己不能被拖区吞掉，所以只包左侧一段）。
    // 标记与标题同在一个 `row` 里、`align_y(Center)` 让两者的盒子在 48px 带子里居中；
    // 标记边长 == 标题行高（都是 20），所以基线对齐是结构性的，不靠额外偏移去凑。
    let drag_area = mouse_area(
        container(
            row![
                title_icon::view(),
                label(
                    ui,
                    TypeRole::LabelLarge,
                    true,
                    title,
                    ui.color(Role::OnSurface),
                ),
            ]
            .spacing(bar_metrics.gap)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Alignment::Center)
        .padding(Padding::from([0.0, bar_metrics.pad_start])),
    )
    .on_press(chrome.drag());

    let mut bar = row![drag_area];
    // M604：主窗标题栏右边可以带一枚「重新打开崩溃报告」的入口（`chrome == Main` 时才由调用方传）；
    // 崩溃窗自己不会再放这枚入口（`notice = None`）。
    if let Some(notice) = notice {
        bar = bar.push(notice);
    }
    let bar = bar
        .push(caption(ui, IconKind::Minimize, chrome.minimize(), forced))
        .push(caption(
            ui,
            IconKind::Maximize,
            chrome.toggle_maximize(),
            forced,
        ))
        .push(caption(ui, IconKind::Close, chrome.close(), forced))
        .width(Length::Fill)
        .height(metrics.titlebar_height)
        .align_y(Alignment::Center);

    container(bar)
        .width(Length::Fill)
        .height(metrics.titlebar_height)
        .style(move |_theme| filled(ui.layer(MaterialLayer::Canvas)))
        .into()
}

/// 标题栏按钮（自绘最小化/最大化/关闭）。
///
/// 图标必须**再包一层固定尺寸的容器**：iced 的 `button` 在 layout 里给内容 Fill 约束，
/// 直接把 `svg(...).width(24)` 塞进 button，usvg 会按 Contain 撑满内区（实测渲染盒 46 → 视觉线宽
/// 从 1.5 变 2.9，视觉复审 P2-2）。Container 尊重子元素的 Length，所以这层是「锁尺寸」用的。
///
/// **图标尺寸 = [`icons::CAPTION_PX`]（20，项目偏离；官方 24），容器 46×48 不动**（M86）：
/// 用户原话是「保持其容器尺寸不变的前提下把图标改小些」，所以缩放只落在图标盒与 SVG 位图上，
/// `metrics.titlebar_button_width` / `titlebar_height` 一个都不许跟着改。
fn caption<'a>(
    ui: &'a Ui,
    kind: IconKind,
    message: Message,
    forced: Option<ForcedState>,
) -> Element<'a, Message> {
    let metrics = ui.metrics();
    // 用 `center(Length::Fill)` 而不是只设 `width(20).height(20)`：后者会让容器缩到 20×20 并贴到
    // button 内容的左上角（button 不居中「收缩后」的内容，r1 实测图标跑到 cell 左上 (left+11.5, 11.5)）；
    // `center(Fill)` = 撑满按钮内容区 + **两轴**居中，字形仍是 20 盒、命中区仍是 46×48（Q21：
    // 只设 `align_y` 不设 `align_x` 会让图标贴左）。
    let icon = container(icons::view_at::<Message>(
        kind,
        ui.color(Role::OnSurfaceVariant),
        icons::CAPTION_PX,
    ))
    .width(icons::CAPTION_PX)
    .height(icons::CAPTION_PX)
    .center(Length::Fill);

    let element: Element<'a, Message> = button(icon)
        .width(metrics.titlebar_button_width)
        .height(metrics.titlebar_height)
        .padding(0)
        .style(caption_style(ui, forced))
        .on_press(message)
        .into();
    // A8（M538）：`forced` 是取证开关，那张图要端点，不许出中间帧。
    if forced.is_none() {
        interaction::tracked(element, true)
    } else {
        element
    }
}

/// 标题栏 caption 的样式闭包（独立成函数是为了让单测**直接**喂 `button::Status`：`Element`
/// 没有样式内省，闭包写在控件里时「hover / pressed 是什么色」只能靠出图）。
///
/// A8（M538）：入口是 [`interaction::layer_color`]（带时间轴）。这三枚键**该有**过渡——它们有真的
/// hover / pressed 分支（`OnSurface` 的 8% / 10% 叠在 `Surface` 上），静止态才不画；硬切只是旧
/// 入口 `ui.state_over` 绕过 `layer_color` 的副作用。判断与「端点逐位不变」的完整理由见
/// `shell::tests::the_titlebar_captions_fade_instead_of_snapping`。
pub(super) fn caption_style<'a>(
    ui: &'a Ui,
    forced: Option<ForcedState>,
) -> impl Fn(&IcedTheme, button::Status) -> button::Style + 'a {
    move |_theme: &IcedTheme, status| button::Style {
        background: interaction::layer_color(
            ui,
            Interaction::from_status(overridden(forced, status)),
            Role::OnSurface,
            Role::Surface,
        )
        .map(Background::Color),
        text_color: ui.color(Role::OnSurfaceVariant),
        border: Border::default(),
        shadow: Shadow::default(),
        snap: true,
    }
}

// ---------------------------------------------------------------- 小工具

/// 一个文字元素：字号/行高/字重全部来自令牌排版档。
pub(super) fn label<'a>(
    ui: &'a Ui,
    role: TypeRole,
    emphasized: bool,
    content: &'a str,
    color: Color,
) -> Element<'a, Message> {
    let style = if emphasized {
        ui.emphasized(role)
    } else {
        ui.style(role)
    };

    text(content)
        .size(style.size_px)
        .line_height(LineHeight::Absolute(Pixels(style.line_height_px)))
        .font(ui.font_of(style))
        .color(color)
        .into()
}

/// 取证用的状态覆盖（`--force-state`）：只改画出来的状态，不动任何状态机。
pub(super) fn overridden(forced: Option<ForcedState>, status: button::Status) -> button::Status {
    match forced {
        // `Rest` = 取证图的常态：**明确**画成 Active，把系统光标带来的 hover/pressed 压掉。
        // 截图通道默认就是它（见 `cli::Options::parse` 的尾部），否则同一份代码会因指针位置出不同的图。
        Some(ForcedState::Rest) => button::Status::Active,
        Some(ForcedState::Hover) => button::Status::Hovered,
        Some(ForcedState::Pressed) => button::Status::Pressed,
        None => status,
    }
}

pub(super) fn filled(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
// M604：标题栏的两条结构判据（tests.rs 碰 400 行后搬出）
#[cfg(test)]
#[path = "titlebar_tests.rs"]
mod titlebar_tests;
