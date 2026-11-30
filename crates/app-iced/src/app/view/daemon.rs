//! daemon 的**按窗回调**（M602）：`view` / `title` / `theme` 的 `Fn(&State, window::Id)` 形态。
//!
//! iced 0.14 的 daemon 要求这三个回调带窗口 `Id`（`iced-0.14.0/src/daemon.rs:393-416/369-387/426-447`），
//! 而 `builder` 的 boot 拿不到 `Id`（`application.rs:535-573`：`Fn() -> impl IntoBoot`）——所以
//! 窗口身份只能由 `window::open` 的返回值写进状态（[`App::set_main_window`] / 崩溃窗开窗那一拍）。
//!
//! ## M604：按 `Id` 分派到两棵树
//!
//! | `Id` | 树 |
//! |---|---|
//! | `windows.main` | 产品外壳 + 页面（[`App::view`]） |
//! | `windows.crash` | 崩溃报告（`pages/logs` 的诊断组件 + 自绘标题栏，[`App::crash_view`]） |
//! | 未知 | **空树 + 一行日志**（PlanDoc/15 §2.2：不许 `unwrap`、不许猜「第一个窗口就是主窗」） |
//!
//! ## 为什么无参本体还在
//!
//! `App::view` / `App::title` / `App::theme` 是**单测与 `pages/harness`** 的入口（它们跑
//! `iced::application`，没有 `Id` 可传）。本 mission 的纪律是「动效用例一行不改」，所以 daemon
//! 适配层单独放这里：校验窗口身份，然后转给对应本体。

use iced::{window, Element, Theme};

use crate::app::message::Message;
use crate::app::state::App;
use crate::app::windows::WindowKind;

impl App {
    /// daemon 的按窗 `view`：主窗产品树、崩溃窗报告树、未知 id 空树。
    ///
    /// PlanDoc/15 §2.2：取不到 id 时渲染空 `Element` 并**只记一条**日志——不许 `unwrap`、
    /// 不许猜「第一个窗口就是主窗」。
    pub(in crate::app) fn view_for(&self, window: window::Id) -> Element<'_, Message> {
        match self.windows.kind_of(window) {
            Some(WindowKind::Main) => self.view(),
            Some(WindowKind::Crash) => self.crash_view(),
            None => {
                note_unknown_window(window, &self.windows);
                iced::widget::Space::new().into()
            }
        }
    }

    /// daemon 的按窗标题：主窗是产品名，崩溃窗是「崩溃报告」。
    pub(in crate::app) fn title_for(&self, window: window::Id) -> String {
        match self.windows.kind_of(window) {
            Some(WindowKind::Crash) => self.crash_title().to_owned(),
            _ => self.title(),
        }
    }

    /// daemon 的按窗主题：两个窗共用同一份 `Ui`（`.theme()` 的旧签名语义原样）。
    pub(in crate::app) fn theme_for(&self, _window: window::Id) -> Theme {
        self.theme()
    }
}

/// 「未知窗口 `Id`」只记一条日志（`view` 每帧都跑，不能按帧刷屏；PlanDoc/15 §2.2 要求「只记一条」）。
///
/// 进程级一次性 ⇒ `AtomicBool::swap`（不持锁、不阻塞 UI 线程）。正常永不触发；留着是为了让
/// 「已关闭的窗还在重绘」永远有一行可读的现场，并且**带上是哪一扇**（`main=` / `crash=`）。
static UNKNOWN_WINDOW_LOGGED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn note_unknown_window(window: window::Id, windows: &crate::app::windows::Windows) {
    if !UNKNOWN_WINDOW_LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        crate::app::diag::diag!(
            "[window] view unknown id={window} main={:?} crash={:?}（按 PlanDoc/15 §2.2 渲染空树，只记这一条）",
            windows.id(WindowKind::Main),
            windows.id(WindowKind::Crash)
        );
    }
}
