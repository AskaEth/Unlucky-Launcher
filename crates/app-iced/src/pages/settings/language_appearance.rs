//! 设置页 language+appearance 线的**消息口 + 状态口**（M101 `SETTINGSMSG`）。
//!
//! 为什么另开一个文件而不是塞进 `general.rs`：这一条线管**两个分组**（General 的语言 / 主题 /
//! 启动页 / 关闭按钮，Appearance 的密度 / 圆角 / 动效 / 文字缩放）。两个分组各有自己的正文文件
//! （`settings/general.rs`、`settings/appearance.rs`），消息与状态却只能有一个类型挂到
//! [`GroupMessage::LanguageAppearance`](super::GroupMessage::LanguageAppearance) /
//! [`Groups::language_appearance`](super::Groups) 上——否则 `GroupMessage` 与 `Groups` 会多出第五个
//! 槽位，本线就要改 `settings/message.rs` / `settings/state.rs`（共享文件）。
//!
//! ## 本线的文件集合（只归本线，四条线两两不相交）
//!
//! | 文件 | 作用 |
//! |---|---|
//! | 本文件 | 消息枚举 + 状态结构（加一支消息 / 一个字段只改这里） |
//! | `settings/general.rs` / `settings/appearance.rs` | 两个分组各自的 `GROUP`（名字 / 图标 / 行 / body） |
//! | `settings/tests/general_section.rs` / `settings/tests/appearance_section.rs` | 两组的独立断言 |
//! | `crates/i18n/src/catalog/settings/general.rs` / `appearance.rs` | 两组的文案 key |
//! | `crates/app-iced/src/app/update/settings/language_appearance.rs` | 消息的落点 |
//!
//! 真控件那半边在 `pages/appearance/section/`（`appearance.rs` 只负责把 `body` 挂上去）。

/// 关闭动作两档（M740）：`ui.window.close` 的界面值。
///
/// 自绘关闭键与 `CloseRequested`（Alt+F4 / 任务栏关闭）走**同一个判定**（`app/update/window.rs`
/// 的 `App::apply_close`）。`Exit` 是出厂值，与改前逐字同行为；`Minimize` 只是把窗口最小化到
/// 任务栏，进程继续运行。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloseAction {
    /// 直接退出进程（出厂，与改前逐字同行为）。
    #[default]
    Exit,
    /// 最小化主窗到任务栏（进程继续运行）。
    Minimize,
}

impl CloseAction {
    /// 对应的 schema 键名（`core::setting::keys::ui::KEY_WINDOW_CLOSE`）。
    pub const KEY: &'static str = unlucky_core::setting::keys::ui::KEY_WINDOW_CLOSE;

    /// 落盘 / 词表用的稳定串（与 `core::setting::keys::ui::CLOSE_ACTIONS` 逐字相同）。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Exit => "exit",
            Self::Minimize => "minimize",
        }
    }

    /// 反向解析；词表外的串返回 `None`（调用方回落到出厂 `Exit`，不 panic）。
    #[must_use]
    pub fn from_key(value: &str) -> Option<Self> {
        match value {
            "exit" => Some(Self::Exit),
            "minimize" => Some(Self::Minimize),
            _ => None,
        }
    }
}

/// 启动页两键（M740）：`ui.startup.remember_last` + `ui.startup.page` 的界面值。
///
/// `remember_last = true` 时 `page` 由导航写入（记录上次离开的页面，`Detail` 按
/// `Screen::of` 归到实例页）；关掉「记住」后它保留下来当固定启动页。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StartupPrefs {
    /// 打开时回到上次离开的页面（出厂 `false`）。
    pub remember_last: bool,
    /// 固定启动页 / 记住值（出厂：实例页）。
    pub page: crate::pages::Screen,
}

impl Default for StartupPrefs {
    fn default() -> Self {
        Self {
            remember_last: false,
            page: crate::pages::Screen::Instances,
        }
    }
}

/// 语言 + 外观线的状态（**只归本线**）。
///
/// 外观那份运行期状态是 `pages::appearance::State`（M93），走 `States::appearance` 那条既有通道，
/// 不在这里。本结构只装**分组自己的**档位：M229 起主题三档（Ink / Silver / 跟随系统）住这儿，
/// 由 `app` 在启动与切换时同步（唯一写者见 `app/state/theme.rs::set_theme_mode`）。
///
/// 初值 `Auto`：harness / 演示路径没有配置可读，跟随系统正是出厂值。
/// M740 起关闭动作（`ui.window.close`）也住这儿：启动时由 `on_boot` 从设置文件读回，切换时由
/// `app/update/settings/language_appearance.rs` 写状态 + 落盘。
#[derive(Debug, Default)]
pub struct State {
    /// 当前主题档（Ink = `Dark` / Silver = `Light` / 跟随系统 = `Auto`）。
    pub theme: unlucky_presenter::prefs::ThemeMode,
    /// 关闭按钮 / Alt+F4 的动作档（M740）。出厂 `Exit` = 改前行为。
    pub close: CloseAction,
    /// 启动页两键（M740）。出厂 `false` + 实例页 = 改前行为。
    pub startup: StartupPrefs,
}

/// 语言 + 外观线的消息（**只归本线**）。
#[derive(Debug, Clone)]
pub enum Message {
    /// M740：设置页「关闭按钮」换成某一档（状态 + 落盘 `ui.window.close`）。
    Close(CloseAction),
    /// M740：设置页「启动页」的「记住上次打开时所在的页面」开关（落盘 `ui.startup.remember_last`）。
    RememberLast(bool),
    /// M740：设置页「启动页」的固定页面 chip（落盘 `ui.startup.page`）。
    StartupPage(crate::pages::Screen),
}
