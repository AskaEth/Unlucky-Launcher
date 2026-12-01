//! 窗口事件与自绘标题栏三键（从 `app/update.rs` 纯搬出，M602：那边正好 400 行）。
//!
//! 本文件只做两件事：把**窗口级事件**落进状态（[`App::on_window`]），把标题栏的
//! 拖动 / 缩放 / 最小化 / 最大化 / 关闭翻成 `window::*` 动作（五个 `on_*` 方法）。
//! 事件与动作的分界线就是「消息带不带窗口归属」：`Message::Window` 带 `Id`，
//! 动作则显式取状态里的**对应那扇窗**（`Windows::id(kind)`，不是全局、不猜窗口）。
//!
//! ## M604：两扇窗
//!
//! - 主窗事件（`Resized` / 文件拖入）照旧落主窗布局；崩溃窗的 `Resized` **只改它自己的尺寸**
//!   （`M601 §2 第 10 行` 预埋的那个坑：任一窗 resize 都改 `self.width/height` 会让主窗按错的宽度重排）；
//! - 关闭：主窗 ⇒ `iced::exit()`（崩溃窗开着也一样），崩溃窗 ⇒ 只关它自己（报告留着可重开）。

use iced::{window, Task};

use crate::app::diag::diag;
use crate::app::message::Message;
use crate::app::state::App;
use crate::app::windows::WindowKind;

impl App {
    /// 一个窗口事件进来：取证日志（`ULL_PERF_LOG`）+ 按 id 落状态。
    ///
    /// 事件来自未知窗口（已关闭的窗还在重绘）时只留在 `[win]` 时间线里，不碰任何布局输入。
    pub(super) fn on_window(&mut self, id: window::Id, event: window::Event) -> Task<Message> {
        crate::app::window_probe::log_event(id, &event); // M580（B）：窗口事件时间线
        match self.windows.kind_of(id) {
            Some(WindowKind::Main) => self.on_main_window_event(event),
            Some(WindowKind::Crash) => {
                if let window::Event::Resized(size) = event {
                    if let Some(crash) = self.crash.as_mut() {
                        crash.size = (size.width, size.height);
                    }
                }
                Task::none()
            }
            None => Task::none(),
        }
    }

    /// 主窗事件（M90 起的既有语义，一行未动）。
    fn on_main_window_event(&mut self, event: window::Event) -> Task<Message> {
        match event {
            window::Event::Resized(size) => {
                self.width = size.width;
                // 高度是背景平铺网格的视口判据之一（宽度早就有），以前只记宽是因为没有背景层。
                self.height = size.height;
                self.view_dirty = true;
                self.refresh_view();
            }
            // M113: import/export —— 拖入整合包（本版唯一的选文件通道；窗口级事件，
            // 所以入口收起时也照样接得住。细节在 `on_pack_dropped` / `on_pack_hover`）
            window::Event::FileDropped(path) => return self.on_pack_dropped(path),
            window::Event::FileHovered(_) => return self.on_pack_hover(true),
            window::Event::FilesHoveredLeft => return self.on_pack_hover(false),
            _ => {}
        }
        Task::none()
    }

    /// 一扇窗真的关了（`window::close_events()` 的落点）。
    ///
    /// ## 为什么这条必须存在（M602 最容易翻车的一条）
    ///
    /// daemon **不会**因「所有窗口关闭」而退出（`iced-0.14.0/src/daemon.rs:19-24`，机制在
    /// `iced_winit-0.14.1/src/lib.rs:1044-1054`：`is_daemon` 跳过「最后一窗 Destroyed → Exit」）。
    /// 而 `Settings::exit_on_close_request` 的默认 `true` 只让 iced_winit 关掉**那一扇窗**
    /// （同文件 `1085-1106` → `Action::Close(id)`），不碰进程。
    ///
    /// 链路：Alt+F4 / 任务栏关闭 ⇒ winit `CloseRequested` ⇒（`exit_on_close_request: true`）
    /// `Action::Close(id)` ⇒ 窗口移除 + `Event::Closed` 广播 ⇒ `window::close_events()`
    /// ⇐ [`Message::WindowClosed`] ⇒ 本分支。
    ///
    /// M604：**主窗关闭 ⇒ `iced::exit()`（崩溃窗开着也一样）**；崩溃窗关闭 ⇒ 只清它自己。
    pub(super) fn on_window_closed(&mut self, id: window::Id) -> Task<Message> {
        let kind = self.windows.kind_of(id);
        diag!(
            "[window] closed id={id} kind={}",
            kind.map_or("unknown", WindowKind::name)
        );
        match kind {
            Some(WindowKind::Main) => iced::exit(),
            Some(WindowKind::Crash) => {
                self.on_crash_window_closed(id);
                Task::none()
            }
            None => Task::none(),
        }
    }

    /// 按住标题栏 ⇒ 拖窗。
    pub(super) fn on_drag_window(&mut self) -> Task<Message> {
        match self.windows.id(WindowKind::Main) {
            Some(id) => window::drag(id),
            None => Task::none(),
        }
    }

    /// 边缘热区 ⇒ 开始缩放。
    pub(super) fn on_resize_start(&mut self, direction: window::Direction) -> Task<Message> {
        match self.windows.id(WindowKind::Main) {
            Some(id) => window::drag_resize(id, direction),
            None => Task::none(),
        }
    }

    /// 标题栏最小化键。
    pub(super) fn on_minimize(&mut self) -> Task<Message> {
        match self.windows.id(WindowKind::Main) {
            Some(id) => window::minimize(id, true),
            None => Task::none(),
        }
    }

    /// 标题栏最大化 / 还原键。
    pub(super) fn on_toggle_maximize(&mut self) -> Task<Message> {
        match self.windows.id(WindowKind::Main) {
            Some(id) => window::toggle_maximize(id),
            None => Task::none(),
        }
    }

    /// 标题栏关闭键：**显式退进程**（与改前逐字相同；Alt+F4 那一条走
    /// `Message::WindowClosed`，见上面那条文档）。
    pub(super) fn on_close_window(&mut self) -> Task<Message> {
        iced::exit()
    }
}

#[cfg(test)]
mod tests {
    //! M602/M604 的**退出条件**用例（daemon 不会因空窗退出，所以这两条必须是代码 + 断言，不是注释）。
    //!
    //! 抓得住：主窗 `Closed` 被写成一枚 `Task::none()`（「Alt+F4 后进程常驻」正是那个症状）；
    //! 「任何窗口关闭都退进程」写成不判 `Id`；崩溃窗关闭把主窗一起带走。
    //! 抓不住：`iced::exit()` 的 Task 是否真的让进程退出（那要真开窗发 `WM_CLOSE`，见报告
    //! 「真 GUI 关闭实验」那一节）。

    use super::*;
    use crate::cli::Options;
    use crate::theme::Families;
    use unlucky_design::color::SchemeFlavor;
    use unlucky_presenter::mock::MockBackend;
    use unlucky_presenter::settings_bridge::SettingsBridge;

    const FAMILIES: Families = Families {
        text: "Segoe UI",
        display: "Segoe UI",
        mono: "Consolas",
    };

    fn headless() -> App {
        App::with_presenter(
            Options::default(),
            FAMILIES,
            SchemeFlavor::Light,
            Box::new(MockBackend::new()),
            SettingsBridge::memory_only(),
        )
    }

    /// 主窗 `Closed` ⇒ 一个真实动作（`iced::exit()` 的 Task 有 1 个 unit）；别的窗口 ⇒ 零动作。
    #[test]
    fn closing_the_main_window_exits_the_daemon() {
        let mut app = headless();
        let main = window::Id::unique();
        app.set_main_window(main);

        let task = app.update(Message::WindowClosed(main));
        assert!(
            task.units() > 0,
            "主窗 Closed 必须产生动作（daemon 不会自己退出 ⇒ 不回 iced::exit() 就是常驻）"
        );

        let other = window::Id::unique();
        let task = app.update(Message::WindowClosed(other));
        assert_eq!(task.units(), 0, "非主窗关闭不该退进程");
    }

    /// **主窗关闭 + 崩溃窗开着 ⇒ 照样退进程**（M604 的硬规则：崩溃窗不延长进程寿命）。
    #[test]
    fn closing_the_main_window_exits_even_with_the_crash_window_open() {
        let mut app = headless();
        let main = window::Id::unique();
        let crash = window::Id::unique();
        app.set_main_window(main);
        app.windows.set_id(WindowKind::Crash, Some(crash));

        let task = app.update(Message::WindowClosed(main));
        assert!(task.units() > 0, "崩溃窗开着也不能留下无主窗的常驻进程");
    }

    /// **崩溃窗关闭 ⇒ 只关它自己**：不退进程、主窗身份不动、报告留着（主窗入口可重开）。
    #[test]
    fn closing_the_crash_window_only_closes_itself() {
        let mut app = headless();
        let main = window::Id::unique();
        let crash = window::Id::unique();
        app.set_main_window(main);
        app.windows.set_id(WindowKind::Crash, Some(crash));

        let task = app.update(Message::WindowClosed(crash));
        assert_eq!(task.units(), 0, "崩溃窗关闭不许退进程");
        assert_eq!(app.windows.id(WindowKind::Main), Some(main), "主窗必须还在");
        assert_eq!(app.windows.id(WindowKind::Crash), None, "崩溃窗身份要清掉");
    }

    /// 事件按 `Id` 取窗：崩溃窗的 resize 只改它自己的尺寸，**不许**改主窗布局输入。
    #[test]
    fn events_from_another_window_do_not_touch_the_layout() {
        let mut app = headless();
        let main = window::Id::unique();
        app.set_main_window(main);
        let before = (app.width, app.height);

        let other = window::Id::unique();
        let _ = app.update(Message::Window(
            other,
            window::Event::Resized(iced::Size::new(400.0, 300.0)),
        ));
        assert_eq!(
            (app.width, app.height),
            before,
            "非主窗的 Resized 改掉了主窗布局输入"
        );

        let _ = app.update(Message::Window(
            main,
            window::Event::Resized(iced::Size::new(900.0, 700.0)),
        ));
        assert_eq!(
            (app.width, app.height),
            (900.0, 700.0),
            "主窗事件必须照旧生效"
        );
    }
}
