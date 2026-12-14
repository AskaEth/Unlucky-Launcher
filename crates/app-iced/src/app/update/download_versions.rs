//! M697：`download.prefetch_versions=false` 时，第一次进版本管理页补一次 `ListVersions`。
//!
//! ## 为什么在这里做
//!
//! 启动段不拉清单的决定在 presenter（`host/accounts/startup_net.rs`），但「用户第一次进版本管理页」
//! 是**页面事实**——只有 app 知道路由变了。这里不新造命令：派的仍是既有的
//! `AppCommand::ListVersions`（下载页的分类 chip / 「刷新」用的是同一条）。
//!
//! ## 判据保守，不做第二份真相
//!
//! 两个条件同时成立才补拉：① 快照里 `download.prefetch_versions` 是关着的；② 手里还没有清单
//! （`state.versions` 为空）。预取开着时**一律不碰**——启动那一拍已经在拉，重复派会多一条并发
//! 请求。没有快照（harness / 首帧之前）时也不补：那一刻连开关值都不知道，猜一个比不拉更糟。
//!
//! 补拉失败（清单仍为空）时，下一次进页会再试一次；成功之后 `state.versions` 非空，不再重复。

use unlucky_core::download::config::KEY_PREFETCH_VERSIONS;
use unlucky_presenter::dto::{AppCommand, VersionCategory};

use super::*;

impl App {
    /// 进版本管理页时的一次补拉判定（`on_download` 的 `Navigate` 分支调；不改变任何状态）。
    pub(super) fn ensure_versions_loaded(&mut self) {
        if !self.state.versions.is_empty() {
            return;
        }
        let prefetch_off = self
            .state
            .settings_groups
            .iter()
            .flat_map(|group| group.rows.iter())
            .find(|row| row.key == KEY_PREFETCH_VERSIONS)
            .is_some_and(|row| !row.flag);
        if !prefetch_off {
            return;
        }
        self.dispatch(AppCommand::ListVersions(VersionCategory::Release));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use unlucky_presenter::dto::{
        AppEvent, Backend, CoreEvent, SettingGroupView, SettingRowView, VersionCategory,
    };
    use unlucky_presenter::router::Route;
    use unlucky_presenter::settings_bridge::SettingsBridge;

    use super::*;

    /// 只记账、不回事件的后端（同 `download_wiring.rs`）：命令出了 UI 层，状态一个字节都不许变。
    struct Recorder(Rc<RefCell<Vec<AppCommand>>>);

    impl Backend for Recorder {
        fn drain_events(&mut self) -> Vec<AppEvent> {
            Vec::new()
        }
        fn dispatch(&mut self, command: AppCommand) {
            self.0.borrow_mut().push(command);
        }
    }

    fn app() -> (App, Rc<RefCell<Vec<AppCommand>>>) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let families = crate::theme::Families {
            text: "Segoe UI",
            display: "Segoe UI",
            mono: "Consolas",
        };
        let app = App::with_presenter(
            crate::cli::Options::default(),
            families,
            SchemeFlavor::Light,
            Box::new(Recorder(Rc::clone(&log))),
            SettingsBridge::memory_only(),
        );
        (app, log)
    }

    /// 给 app 灌一份「下载组带预取开关」的快照。
    fn snapshot(prefetch: bool) -> Vec<SettingGroupView> {
        vec![
            SettingGroupView::new("download", "").with(SettingRowView::toggle(
                KEY_PREFETCH_VERSIONS,
                "",
                "",
                prefetch,
            )),
        ]
    }

    /// 预取关掉 + 手里没清单 ⇒ 进版本管理页派一条 `ListVersions`。
    ///
    /// 变异证明：把 `prefetch_off` 判据删掉（永远补拉）⇒ 开关开着的用例红；把 `versions.is_empty()`
    /// 判据删掉 ⇒ 已有清单仍会重复派（本用例的「第二次进页」断言会红）。后者由下面的
    /// `an_already_loaded_list_is_not_requested_again` 单独钉住。
    #[test]
    fn entering_versions_with_prefetch_off_requests_the_list() {
        let (mut app, log) = app();
        app.state
            .apply(AppEvent::Core(CoreEvent::SettingsChanged(snapshot(false))));

        let _ = app.on_page(pages::Message::Navigate(Route::Download));

        assert_eq!(
            *log.borrow(),
            vec![AppCommand::ListVersions(VersionCategory::Release)],
            "预取关着、清单为空 ⇒ 进页补一条既有命令"
        );
    }

    /// 预取开着 ⇒ 进页什么都不派（启动段已经在拉；重复派会多一条并发请求）。
    #[test]
    fn entering_versions_with_prefetch_on_dispatches_nothing() {
        let (mut app, log) = app();
        app.state
            .apply(AppEvent::Core(CoreEvent::SettingsChanged(snapshot(true))));

        let _ = app.on_page(pages::Message::Navigate(Route::Download));

        assert!(log.borrow().is_empty(), "预取开着时页面不再补拉：{log:?}");
    }

    /// 清单已经到手 ⇒ 即使预取关着也不重复派。
    #[test]
    fn an_already_loaded_list_is_not_requested_again() {
        let (mut app, log) = app();
        app.state
            .apply(AppEvent::Core(CoreEvent::SettingsChanged(snapshot(false))));
        app.state
            .apply(AppEvent::Core(CoreEvent::VersionListChanged(vec![
                unlucky_presenter::dto::VersionSummary {
                    id: "1.21.9".to_string(),
                    kind: unlucky_presenter::dto::VersionKind::Release,
                    released: "2026-09-20".to_string(),
                    installed: false,
                },
            ])));

        let _ = app.on_page(pages::Message::Navigate(Route::Download));

        assert!(
            log.borrow().is_empty(),
            "已有清单说明启动段或上一次补拉已经拿到：{log:?}"
        );
    }

    /// 没有快照（harness / 首帧之前）⇒ 不猜开关值、不补拉。
    #[test]
    fn no_snapshot_means_no_extra_request() {
        let (mut app, log) = app();

        let _ = app.on_page(pages::Message::Navigate(Route::Download));

        assert!(
            log.borrow().is_empty(),
            "不知道开关值时不许凭猜发请求：{log:?}"
        );
    }
}
