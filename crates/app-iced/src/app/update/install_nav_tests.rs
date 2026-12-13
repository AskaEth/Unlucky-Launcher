//! M722（NAVDEAD ①-B）：安装成功 → 实例页并选中新实例。
//!
//! | 用例 | 抓得住 |
//! |---|---|
//! | [`a_successful_install_selects_the_new_instance`] | `InstanceInstalled` 到了却不导航 / 只跳列表不选详情 |
//! | [`a_failed_install_does_not_navigate`] | 把「仅成功跳」扩成「任何终态跳」（失败也把人拽走） |
//! | [`a_cancelled_install_does_not_navigate`] | 取消（`InstallCancelled` 或 `Cancelled` 终态）被当成成功 |
//!
//! 抓不住：presenter 是否在成功分支真的发了那条事件（那由 `presenter/host/install.rs` 的成功分支
//! 与本文件的成功用例共同钉住：事件不发，成功用例红；发到失败分支，后两条用例红）。

use std::cell::RefCell;
use std::rc::Rc;

use unlucky_design::color::SchemeFlavor;
use unlucky_presenter::dto::{
    AppCommand, AppEvent, Backend, CoreEvent, InstallProgressView, InstallStage, InstanceRuntime,
    InstanceSummary, LaunchArgsView, LoaderInfo,
};
use unlucky_presenter::router::{NavSection, Route};
use unlucky_presenter::settings_bridge::SettingsBridge;

use crate::app::state::App;
use crate::cli::Options;
use crate::theme::Families;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

/// 可注入事件的假后端：`dispatch` 只记账，`drain_events` 一次性交出共享队列里的事件。
struct Seeded {
    events: Rc<RefCell<Vec<AppEvent>>>,
    commands: Rc<RefCell<Vec<AppCommand>>>,
}

impl Backend for Seeded {
    fn drain_events(&mut self) -> Vec<AppEvent> {
        std::mem::take(&mut *self.events.borrow_mut())
    }

    fn dispatch(&mut self, command: AppCommand) {
        self.commands.borrow_mut().push(command);
    }
}

fn instance(id: &str) -> InstanceSummary {
    InstanceSummary {
        id: id.to_string(),
        name: id.to_string(),
        mc_version: "1.20.1".to_string(),
        loader: LoaderInfo::default(),
        last_played: None,
        runtime: InstanceRuntime::Idle,
        icon: None,
        isolation: "isolated".to_string(),
        version_id: "1.20.1".to_string(),
        version_present: true,
        launch: LaunchArgsView::default(),
        source: unlucky_presenter::dto::InstanceSource::Configured,
        root_path: std::path::PathBuf::from("/tmp/ull/.minecraft"),
    }
}

/// 停在下载页的 App + 一个能往里塞事件的队列。
fn app() -> (App, Rc<RefCell<Vec<AppEvent>>>) {
    let events = Rc::new(RefCell::new(Vec::new()));
    let commands = Rc::new(RefCell::new(Vec::new()));
    let mut app = App::with_presenter(
        Options::default(),
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(Seeded {
            events: Rc::clone(&events),
            commands,
        }),
        SettingsBridge::memory_only(),
    );
    app.state.navigate(Route::Download);
    app.refresh_view();
    (app, events)
}

fn progress(stage: InstallStage) -> InstallProgressView {
    InstallProgressView {
        version: "1.20.1".to_string(),
        instance: "demo".to_string(),
        stage,
        ..InstallProgressView::new()
    }
}

#[test]
fn a_successful_install_selects_the_new_instance() {
    let (mut app, events) = app();
    // 事件顺序与真 host 一致：先快照，再成功事件（`InstallDone` → `refresh_instances` 是异步的，
    // 但两条最终都会到；这里把快照放前面，断言的是「事件到了就按 id 选中」）。
    *events.borrow_mut() = vec![
        AppEvent::Core(CoreEvent::InstancesChanged(vec![instance("fresh")])),
        AppEvent::Core(CoreEvent::InstanceInstalled("fresh".to_string())),
    ];
    app.pump();

    assert_eq!(
        app.state.route(),
        &Route::Detail("fresh".to_string()),
        "成功安装必须选中新实例（详情路由），而不是停在下载页"
    );
    assert_eq!(
        app.state.route().nav(),
        Some(NavSection::Instances),
        "选中的导航项必须是实例页"
    );
    assert_eq!(
        app.view
            .instances
            .detail
            .as_ref()
            .map(|detail| detail.id.as_str()),
        Some("fresh"),
        "视图模型也要已经换成新实例的详情"
    );
}

#[test]
fn a_failed_install_does_not_navigate() {
    let (mut app, events) = app();
    *events.borrow_mut() = vec![AppEvent::Core(CoreEvent::InstallProgress(Some(progress(
        InstallStage::Failed,
    ))))];
    app.pump();
    assert_eq!(
        app.state.route(),
        &Route::Download,
        "失败终态不许导航（用户还该看见下载页上的失败原因）"
    );
}

#[test]
fn a_cancelled_install_does_not_navigate() {
    let (mut app, events) = app();
    *events.borrow_mut() = vec![
        AppEvent::Core(CoreEvent::InstallCancelled),
        AppEvent::Core(CoreEvent::InstallProgress(Some(progress(
            InstallStage::Cancelled,
        )))),
    ];
    app.pump();
    assert_eq!(
        app.state.route(),
        &Route::Download,
        "取消不许导航（面板要停在原处等用户重新选）"
    );
}
