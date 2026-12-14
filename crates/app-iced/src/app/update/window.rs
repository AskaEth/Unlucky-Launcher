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
//! - 关闭（M740）：主窗按 `ui.window.close` 两档走——自绘键与 `CloseRequested`（Alt+F4 /
//!   任务栏关闭）走同一个 `apply_close`；默认 `exit` = `iced::exit()`（与改前逐字同行为），
//!   `minimize` = 最小化到任务栏。崩溃窗 ⇒ 只关它自己（报告留着可重开）。

use iced::{window, Task};

use crate::app::diag::diag;
use crate::app::message::Message;
use crate::app::state::App;
use crate::app::windows::WindowKind;
use crate::pages::settings::language_appearance::CloseAction;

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
            // M740：主窗 `exit_on_close_request: false`（见 `boot/diagnostics.rs`），Alt+F4 /
            // 任务栏关闭原样下发到这里，与自绘关闭键走同一个判定 `apply_close`。
            window::Event::CloseRequested => return self.on_close_requested(),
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
    /// 链路（M740 起）：Alt+F4 / 任务栏关闭 ⇒ winit `CloseRequested` ⇒ 主窗
    /// `exit_on_close_request: false`，事件原样下发 ⇒ [`App::on_close_requested`]（与自绘关闭键
    /// 同一个 `apply_close`；默认 `exit` 直接 `iced::exit()`，所以下面这条 `Closed` 分支在默认档
    /// 不再是正常路径）。`Closed` 仍然保留：窗口真的被关掉时按原语义收尾。
    ///
    /// 崩溃窗的 `exit_on_close_request` 仍由 `crash_window_settings` 覆盖回 `true`，所以崩溃窗关闭
    /// 照旧走 `Action::Close(id)` ⇒ `Closed` ⇒ 本分支。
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

    /// 当前关闭动作档（设置页「通用 → 关闭按钮」，`ui.window.close`）。
    ///
    /// 两条关闭入口（自绘键 + `CloseRequested`）都先问这里，再交给 [`App::apply_close`]。
    pub(super) fn close_action(&self) -> CloseAction {
        self.settings.language_appearance.close
    }

    /// 标题栏关闭键（`Message::Close`）：按 [`App::close_action`] 走同一判定。
    pub(super) fn on_close_window(&mut self) -> Task<Message> {
        let action = self.close_action();
        diag!("[window] close button → {}", action.as_str());
        self.apply_close(action)
    }

    /// `CloseRequested`（Alt+F4 / 任务栏关闭）：与自绘关闭键**走同一个判定**。
    fn on_close_requested(&mut self) -> Task<Message> {
        let action = self.close_action();
        diag!("[window] close requested → {}", action.as_str());
        self.apply_close(action)
    }

    /// 关闭动作的唯一落点（M740）。
    ///
    /// `Exit` = 今天的 `iced::exit()`（默认档，升级零行为变化）；`Minimize` = 最小化主窗到任务栏，
    /// 进程继续运行（不是隐藏、不是托盘）。将来加档只在这里加臂。
    fn apply_close(&mut self, action: CloseAction) -> Task<Message> {
        match action {
            CloseAction::Exit => iced::exit(),
            CloseAction::Minimize => self.on_minimize(),
        }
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

    /// M740 A：默认档（`Exit`）⇒ 自绘关闭键走 `iced::exit()`。
    ///
    /// 抓得住：默认档被判成 `Minimize`——最小化分支要主窗身份，没有身份时 `Task::none()`（0 units），
    /// 而 `iced::exit()` 不管有没有窗口都是 1 unit。
    /// 抓不住：`iced::exit()` 真让进程退出（那要真开窗发 `WM_CLOSE`）。
    #[test]
    fn default_close_button_exits_the_process() {
        let mut app = headless();
        assert_eq!(app.close_action(), CloseAction::Exit, "出厂必须是 exit");
        let task = app.update(Message::Close);
        assert_eq!(
            task.units(),
            1,
            "默认档自绘关闭键必须走 iced::exit()（不是 minimize 分支）"
        );
    }

    /// M740 A：默认档 ⇒ `CloseRequested`（Alt+F4 / 任务栏关闭）走 `iced::exit()`。
    ///
    /// 抓得住：`CloseRequested` 分支被写成 `_ => {}`（正则停住：Task::none() ⇒ 0 units）或
    /// 主窗 `exit_on_close_request` 留在 `true`（那条由 `boot/tests.rs` 钉住）。
    /// 抓不住：`iced::exit()` 真让进程退出。
    #[test]
    fn default_close_requested_exits_the_process() {
        let mut app = headless();
        let main = window::Id::unique();
        app.set_main_window(main);
        assert_eq!(app.close_action(), CloseAction::Exit, "出厂必须是 exit");
        let task = app.update(Message::Window(main, window::Event::CloseRequested));
        assert_eq!(
            task.units(),
            1,
            "默认档 CloseRequested 必须走 iced::exit()（不是被吞掉）"
        );
    }

    /// M740 B：`Minimize` 档 ⇒ 两条入口都走最小化、**不退出**。
    ///
    /// 抓得住：`apply_close` 的 Minimize 臂仍调 `iced::exit()`（自绘键在没有主窗身份时也会是
    /// 1 unit——只有最小化分支才返回 0）；`close_action` 读错档位（判定仍回到 Exit）。
    /// 抓不住：窗口真的最小化到任务栏 / 能恢复（那要真开窗看 `Mode` 变化，见报告未验）。
    #[test]
    fn minimize_action_minimizes_instead_of_exiting() {
        let mut app = headless();
        app.settings.language_appearance.close = CloseAction::Minimize;
        assert_eq!(app.close_action(), CloseAction::Minimize, "档位必须被读到");

        // 没有主窗身份 ⇒ 最小化分支返回 Task::none()（0 units）；Exit 绝不会是 0。
        let task = app.update(Message::Close);
        assert_eq!(
            task.units(),
            0,
            "Minimize 档的自绘关闭键必须进最小化分支（0 = 没退进程），不许是 iced::exit()"
        );

        // 有主窗身份：两条入口都产生动作（minimize 的 Task），且都不退出。
        let main = window::Id::unique();
        app.set_main_window(main);
        let button = app.update(Message::Close);
        assert!(button.units() > 0, "有主窗时最小化要发出动作");
        let requested = app.update(Message::Window(main, window::Event::CloseRequested));
        assert!(requested.units() > 0, "CloseRequested 也要发出最小化动作");
        assert_eq!(app.close_action(), CloseAction::Minimize);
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
