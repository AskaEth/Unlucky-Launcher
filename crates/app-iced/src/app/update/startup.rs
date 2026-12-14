//! 启动页两键的运行期落点（M740）：启动落点判定 + 导航记录。
//!
//! ## 读点
//!
//! 与取证开关 `ULL_START_ROUTE` 共用 `on_boot` 那一条直达链（环境变量优先级仍最高，只在测试 /
//! 取证用）。[`App::startup_route`] 只在配置页**不是**出厂实例页时给出路由：实例页走原有的
//! `auto_select`（打开首条实例详情），不导航，于是默认档行为与改前逐字相同。
//!
//! ## 写点
//!
//! [`App::remember_startup_page`]：只在 `remember_last = true` 时记录 `Screen::of(current)`；
//! `Route::Detail(_)` 由 `Screen::of` 归到 `instances`，**从不落盘 Detail**；同页不写盘。

use unlucky_presenter::router::Route;

use crate::app::diag::diag;
use crate::app::state::App;
use crate::pages::settings::general::startup;
use crate::pages::Screen;

impl App {
    /// 设置文件配置的启动落点：`None` = 出厂实例页（不导航，交给 `auto_select`）。
    pub(super) fn startup_route(&self) -> Option<Route> {
        let page = self.settings.language_appearance.startup.page;
        (page != Screen::Instances).then(|| route_of_screen(page))
    }

    /// 启动落点的优先级：取证环境变量（`ULL_START_ROUTE`）> 设置文件 > 默认（`None`）。
    ///
    /// 环境值由调用点传进来（不在这里读 `std::env`，用例才能确定性地验优先级）。
    pub(super) fn boot_route(&self, env: Option<Route>) -> Option<Route> {
        env.or_else(|| self.startup_route())
    }

    /// 导航之后记录当前页（只在 `remember_last = true`；同页不写盘）。
    pub(super) fn remember_startup_page(&mut self) {
        if !self.settings.language_appearance.startup.remember_last {
            return;
        }
        // `Account` / `Agent` 不是可配启动页（`Screen::of` 返回 None）：不覆盖既有固定页。
        let Some(screen) = Screen::of(self.state.route()) else {
            return;
        };
        if screen == self.settings.language_appearance.startup.page {
            return;
        }
        self.settings.language_appearance.startup.page = screen;
        let saved = startup::write_page(self.bridge.path(), screen);
        diag!("[startup] remembered page={} saved={saved}", screen.slug());
    }
}

/// `Screen` → `Route` 的 5 臂对照（不碰 presenter 的 `Route` 序列化形状）。
pub(crate) fn route_of_screen(page: Screen) -> Route {
    match page {
        Screen::Instances => Route::Instances,
        Screen::Download => Route::Download,
        Screen::Content => Route::Content,
        Screen::Logs => Route::Logs,
        Screen::Settings => Route::Settings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::message::Message;
    use crate::cli::Options;
    use crate::pages::settings::language_appearance::{Message as LineMessage, StartupPrefs};
    use crate::pages::settings::GroupMessage;
    use crate::theme::Families;
    use unlucky_design::color::SchemeFlavor;
    use unlucky_presenter::mock::MockBackend;
    use unlucky_presenter::settings_bridge::SettingsBridge;

    const FAMILIES: Families = Families {
        text: "Segoe UI",
        display: "Segoe UI",
        mono: "Consolas",
    };

    fn temp_path(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ull-m740-boot-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir.join("launcher.json")
    }

    fn app_with(path: &std::path::Path) -> App {
        App::with_presenter(
            Options::default(),
            FAMILIES,
            SchemeFlavor::Light,
            Box::new(MockBackend::new()),
            SettingsBridge::with_path(path),
        )
    }

    fn send_line(app: &mut App, message: LineMessage) {
        let _ = app.update(Message::Page(crate::pages::Message::Settings(
            GroupMessage::LanguageAppearance(message),
        )));
    }

    /// 五个 `Screen` 往返 `Screen::of(route_of_screen(x)) == Some(x)`。
    #[test]
    fn every_screen_round_trips_through_a_route() {
        for page in Screen::ALL {
            assert_eq!(Screen::of(&route_of_screen(page)), Some(page));
        }
    }

    /// 详情页（可能指向已删实例）归到实例页，不产生别的启动页。
    #[test]
    fn a_detail_route_is_never_a_startup_page() {
        let route = Route::Detail("deleted-instance".to_string());
        assert_eq!(Screen::of(&route), Some(Screen::Instances));
    }

    /// M740 C：`remember_last=false` + 固定页 = 设置页 ⇒ 启动落设置页；默认档（实例页）不导航。
    #[test]
    fn a_fixed_page_is_the_startup_route_and_instances_is_left_to_auto_select() {
        let path = temp_path("fixed");
        let mut app = app_with(&path);
        assert_eq!(
            app.boot_route(None),
            None,
            "出厂实例页不导航（auto_select 照旧）"
        );

        send_line(&mut app, LineMessage::StartupPage(Screen::Settings));
        assert_eq!(app.boot_route(None), Some(Route::Settings));
        assert_eq!(
            startup::read(Some(&path)).page,
            Screen::Settings,
            "固定页必须落盘"
        );

        // 真走一遍 `Message::Boot`（读点 → 路由）：新进程落设置页。
        let mut fresh = app_with(&path);
        let _ = fresh.update(Message::Boot);
        assert_eq!(fresh.state.route(), &Route::Settings);
    }

    /// M740 C：`remember_last=true` ⇒ 导航记进 `ui.startup.page`，重开沿同一份文件回到上次页面；
    /// 关掉「记住」保留已选固定页（不丢值）。
    #[test]
    fn remember_last_records_navigation_and_keeps_the_page_when_turned_off() {
        let path = temp_path("remember");
        let mut app = app_with(&path);
        send_line(&mut app, LineMessage::RememberLast(true));
        let _ = app.update(Message::Page(crate::pages::Message::Navigate(Route::Logs)));
        assert_eq!(app.settings.language_appearance.startup.page, Screen::Logs);
        assert_eq!(
            startup::read(Some(&path)).page,
            Screen::Logs,
            "导航写点必须落盘"
        );

        // 「重开」：新 App 真走 `Message::Boot` 从同一份文件读回 ⇒ 落上次页面。
        let mut fresh = app_with(&path);
        let _ = fresh.update(Message::Boot);
        assert_eq!(fresh.state.route(), &Route::Logs);
        assert_eq!(fresh.boot_route(None), Some(Route::Logs));

        // 关掉「记住」：值还在，它变成固定页。
        send_line(&mut fresh, LineMessage::RememberLast(false));
        assert_eq!(
            fresh.settings.language_appearance.startup.page,
            Screen::Logs
        );
        assert_eq!(fresh.boot_route(None), Some(Route::Logs));
        assert_eq!(startup::read(Some(&path)).page, Screen::Logs);
    }

    /// M740 C：`remember_last=false` 时导航**不写** `ui.startup.page`（固定页不被导航改掉）。
    #[test]
    fn navigation_is_not_recorded_while_remembering_is_off() {
        let path = temp_path("no-record");
        let mut app = app_with(&path);
        send_line(&mut app, LineMessage::StartupPage(Screen::Download));
        let _ = app.update(Message::Page(crate::pages::Message::Navigate(
            Route::Settings,
        )));
        assert_eq!(
            app.settings.language_appearance.startup.page,
            Screen::Download
        );
        assert_eq!(startup::read(Some(&path)).page, Screen::Download);
        assert_eq!(app.boot_route(None), Some(Route::Download));
    }

    /// M740 C：`ULL_START_ROUTE` 仍然覆盖配置（环境值优先）。
    #[test]
    fn the_evidence_env_route_still_wins_over_the_configured_page() {
        let path = temp_path("env");
        let mut app = app_with(&path);
        send_line(&mut app, LineMessage::StartupPage(Screen::Settings));
        assert_eq!(
            app.boot_route(Some(Route::Logs)),
            Some(Route::Logs),
            "环境变量优先级最高"
        );
        assert_eq!(app.boot_route(None), Some(Route::Settings));
    }

    /// M740 D：`Detail`（哪怕指向已删实例）不落盘，归到实例页；写的是 `instances` slug。
    #[test]
    fn a_detail_route_is_recorded_as_instances() {
        let path = temp_path("detail");
        let mut app = app_with(&path);
        app.settings.language_appearance.startup = StartupPrefs {
            remember_last: true,
            page: Screen::Settings,
        };
        let _ = app.update(Message::Page(crate::pages::Message::Navigate(
            Route::Detail("deleted-instance".to_string()),
        )));
        assert_eq!(
            app.settings.language_appearance.startup.page,
            Screen::Instances
        );
        assert_eq!(
            startup::read(Some(&path)).page,
            Screen::Instances,
            "Detail 不落盘，落的是 instances"
        );
        assert_eq!(app.boot_route(None), None, "实例页交给 auto_select");
    }
}
