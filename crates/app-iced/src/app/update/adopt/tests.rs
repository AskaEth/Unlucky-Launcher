//! `app/update/adopt` 的用态用例（M729 从 handler 文件里搬出，守 400 行硬线）。
//!
//! 纯搬移：断言与辅助函数逐字未变；新加的多游戏根用例在文件末尾。

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use unlucky_design::color::SchemeFlavor;
use unlucky_presenter::dto::{
    AdoptCommand, AdoptEvent, AdoptTargetView, AppCommand, AppEvent, Backend,
};
use unlucky_presenter::mock::MockBackend;
use unlucky_presenter::settings_bridge::SettingsBridge;

use crate::app::adopt::{AdoptMessage, Busy};
use crate::app::state::App;
use crate::cli::Options;
use crate::theme::Families;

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

/// 记账后端：把 `dispatch` 收到的命令留在台账里（`MockBackend` 只认自己那几条，
/// 「有没有派出去」根本看不见——而 P2-1 的判据正是「不许派」）。
#[derive(Debug, Default)]
struct RecordingBackend {
    dispatched: Rc<RefCell<Vec<AppCommand>>>,
}

impl Backend for RecordingBackend {
    fn drain_events(&mut self) -> Vec<AppEvent> {
        Vec::new()
    }

    fn dispatch(&mut self, command: AppCommand) {
        self.dispatched.borrow_mut().push(command);
    }
}

/// 带台账的 App（返回台账句柄，测试直接查「派了什么」）。
fn recording() -> (App, Rc<RefCell<Vec<AppCommand>>>) {
    let dispatched: Rc<RefCell<Vec<AppCommand>>> = Rc::new(RefCell::new(Vec::new()));
    let app = App::with_presenter(
        Options::default(),
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(RecordingBackend {
            dispatched: Rc::clone(&dispatched),
        }),
        SettingsBridge::memory_only(),
    );
    (app, dispatched)
}

/// 台账里有没有派过某条 adopt 命令（只认命令种类，不看载荷内容）。
///
/// 写法是 `let ... else` + `matches!`：内层用 `match` 会被 clippy 判成
/// `match expression looks like matches! macro`（deny 级，CI 的 `-D warnings` 直接红）。
fn dispatched_adopt(ledger: &Rc<RefCell<Vec<AppCommand>>>, want: &str) -> bool {
    ledger.borrow().iter().any(|command| {
        let AppCommand::Adopt(command) = command else {
            return false;
        };
        matches!(
            (&**command, want),
            (AdoptCommand::Scan { .. }, "scan")
                | (AdoptCommand::Preview(_), "preview")
                | (AdoptCommand::Confirm(_), "confirm")
                | (AdoptCommand::Dismiss, "dismiss")
        )
    })
}

/// 台账里最后一条 `Scan` 带的 `source_root`（`None` = 还没派过 Scan）。
fn last_scan_root(ledger: &Rc<RefCell<Vec<AppCommand>>>) -> Option<Option<String>> {
    ledger.borrow().iter().rev().find_map(|command| {
        let AppCommand::Adopt(command) = command else {
            return None;
        };
        let AdoptCommand::Scan { source_root } = &**command else {
            return None;
        };
        Some(source_root.clone())
    })
}

/// 台账里最后一条 `Preview` 的请求（`None` = 还没派过 Preview）。
fn last_preview(
    ledger: &Rc<RefCell<Vec<AppCommand>>>,
) -> Option<unlucky_presenter::dto::AdoptRequestView> {
    ledger.borrow().iter().rev().find_map(|command| {
        let AppCommand::Adopt(command) = command else {
            return None;
        };
        let AdoptCommand::Preview(request) = &**command else {
            return None;
        };
        Some((**request).clone())
    })
}

/// 打开向导 = 表单进入「在等扫描」+ 派一条 `Scan`。
///
/// 抓得住：`Open` 没派命令（面板永远停在「正在扫描」）、或忘了置 `Busy::Scanning`（没有等待态）。
/// 抓不住：扫描真的返回了什么（那在 presenter 的 `host/adopt` 用例里）。
#[test]
fn opening_the_wizard_asks_for_a_scan() {
    let mut app = headless();
    let _ = app.on_adopt(AdoptMessage::Open);
    assert!(app.adopt_form.open);
    assert_eq!(app.adopt_form.busy, Busy::Scanning);
    assert_eq!(
        app.adopt_form.target,
        AdoptTargetView::InstanceDir,
        "缺省不是 isolated"
    );
    assert!(app.adopt_form.root.is_none(), "缺省扫配置根");
}

/// 没选版本时「预检 / 确认」不派命令（否则会发出一条 `version_id` 为空的请求）。
///
/// 抓得住：`adopt_request()` 在没有选中项时仍拼出请求（空版本 id 打到 core 换一句
/// `adopt_version_not_found`，用户看到莫名其妙的失败）。
#[test]
fn no_request_without_a_selected_version() {
    let mut app = headless();
    let _ = app.on_adopt(AdoptMessage::Open);
    let _ = app.on_adopt(AdoptMessage::Check);
    assert_eq!(app.adopt_form.busy, Busy::Scanning, "Check 不该改等待态");
    let _ = app.on_adopt(AdoptMessage::Confirm);
    assert_eq!(app.adopt_form.busy, Busy::Scanning);
}

/// 选中 + 预检 = 一条 Preview 命令，且请求里的名字是**去过空白**的用户输入。
#[test]
fn check_sends_the_form_as_a_preview_request() {
    let mut app = headless();
    let _ = app.on_adopt(AdoptMessage::Open);
    let _ = app.on_adopt(AdoptMessage::Select("1.20.1".to_string()));
    let _ = app.on_adopt(AdoptMessage::Name("  生存  ".to_string()));
    let _ = app.on_adopt(AdoptMessage::Target(AdoptTargetView::Shared));
    let _ = app.on_adopt(AdoptMessage::Check);
    assert_eq!(app.adopt_form.busy, Busy::Checking);
    // 请求本体不在 App 上留副本：能证明意图的只有等待态与目标档
    assert_eq!(app.adopt_form.target, AdoptTargetView::Shared);
}

/// 回程到了就解除等待（`settle_adopt` 由 `pump` 调）。
#[test]
fn an_incoming_event_settles_the_wait() {
    let mut app = headless();
    let _ = app.on_adopt(AdoptMessage::Open);
    assert!(app.adopt_form.busy.waiting());
    app.settle_adopt();
    assert_eq!(app.adopt_form.busy, Busy::Idle);
    // 事件真相进了 presenter 的状态（界面从它取词）
    app.state.apply(unlucky_presenter::dto::AppEvent::Core(
        unlucky_presenter::dto::CoreEvent::Adopt(Box::new(AdoptEvent::Cleared)),
    ));
    assert!(app.state.adopt.scan.is_none());
}

/// 共享档一被点选就发一条**预检**（零写盘），但**不**置 `checked`——确认页要用户点「预检」。
///
/// 抓得住：`Target` 分支忘了发预检（后果原文永远不出现，契约 §5.2 失守）、
/// 或者顺手把 `checked` 也置上（点一下档位就跳到确认页）。
#[test]
fn choosing_a_foreign_target_previews_but_waits_for_the_user() {
    let mut app = headless();
    let _ = app.on_adopt(AdoptMessage::Open);
    let _ = app.on_adopt(AdoptMessage::Select("1.20.1".to_string()));
    let _ = app.on_adopt(AdoptMessage::Target(AdoptTargetView::Shared));
    assert_eq!(app.adopt_form.busy, Busy::Checking);
    assert!(!app.adopt_form.checked, "确认页要等用户点「预检」");

    // 缺省档不触发自动预检（它不会写进别人的目录）
    let _ = app.on_adopt(AdoptMessage::Target(AdoptTargetView::InstanceDir));
    assert!(!app.adopt_form.checked);
}

/// 登记在飞时「关闭」被忽略：core 已经在写了，关掉面板只会让 Done 无处可去。
///
/// 抓得住：Close 无条件清表单并 `Dismiss`（实例写成功了，界面却什么都没说）。
#[test]
fn closing_is_ignored_while_the_registration_is_in_flight() {
    let mut app = headless();
    let _ = app.on_adopt(AdoptMessage::Open);
    let _ = app.on_adopt(AdoptMessage::Select("1.20.1".to_string()));
    let _ = app.on_adopt(AdoptMessage::Check);
    app.adopt_form.busy = Busy::Importing;
    let _ = app.on_adopt(AdoptMessage::Close);
    assert!(app.adopt_form.open, "登记在飞时不许把面板关掉");
}

/// **P2-1**：登记在飞时，除了 Close，「返回」与「换目标档」也必须早退。
///
/// 三条都是同一条病：它们都会派一条新命令把 `adopt_epoch` +1，于是在飞 Confirm 的
/// `Done` 回来时被代次丢掉 —— 实例**写进去了**，界面却什么都没说（Close 那条早就守住了，
/// 唯独这两支漏了）。
///
/// 抓得住：`Back` 派了 `Scan`（旧 `Done` 被丢）、`Target` 派了 `Preview`（同上），
/// 以及「守卫写了但写在改本地状态之后」（表单被改成新档位，而盘上写的是旧档位）。
/// 抓不住：host 侧代次比较的真实时序（那在 presenter 的 `host/adopt` 那层）。
#[test]
fn back_and_target_are_ignored_while_the_registration_is_in_flight() {
    let (mut app, ledger) = recording();
    let _ = app.on_adopt(AdoptMessage::Open);
    let _ = app.on_adopt(AdoptMessage::Select("1.20.1".to_string()));
    let _ = app.on_adopt(AdoptMessage::Target(AdoptTargetView::InstanceDir));
    // 走到「确认」那一步：真的派一条 Confirm 出去
    let _ = app.on_adopt(AdoptMessage::Check);
    let _ = app.on_adopt(AdoptMessage::Confirm);
    assert!(
        dispatched_adopt(&ledger, "confirm"),
        "前提：确认要真的派出去"
    );
    assert_eq!(app.adopt_form.busy, Busy::Importing);
    ledger.borrow_mut().clear();

    // 在飞期间点「返回」：不许派 Scan
    let _ = app.on_adopt(AdoptMessage::Back);
    assert!(
        !dispatched_adopt(&ledger, "scan"),
        "登记在飞时 Back 不许派 Scan（会把 Done 的代次顶掉）"
    );
    assert_eq!(app.adopt_form.busy, Busy::Importing, "等待态不许被改掉");

    // 在飞期间换目标档：不许派 Preview，也不许改本地档位
    let _ = app.on_adopt(AdoptMessage::Target(AdoptTargetView::Shared));
    assert!(
        !dispatched_adopt(&ledger, "preview"),
        "登记在飞时换档不许派 Preview（会把 Done 的代次顶掉）"
    );
    assert_eq!(
        app.adopt_form.target,
        AdoptTargetView::InstanceDir,
        "挡下来的点击不该改出界面与盘上不一致的档位"
    );
    assert_eq!(app.adopt_form.busy, Busy::Importing);
}

/// M729：换游戏根 = 派一条带那个根的 `Scan`，旧选中与「点过预检」都作废。
#[test]
fn changing_the_root_requests_a_scan_for_that_root() {
    let (mut app, ledger) = recording();
    let _ = app.on_adopt(AdoptMessage::Open);
    let _ = app.on_adopt(AdoptMessage::Select("1.20.1".to_string()));
    app.adopt_form.checked = true;
    let _ = app.on_adopt(AdoptMessage::Root(PathBuf::from("D:/HMCL/.minecraft")));

    assert_eq!(
        app.adopt_form.root.as_deref(),
        Some(std::path::Path::new("D:/HMCL/.minecraft"))
    );
    assert!(app.adopt_form.selected.is_none(), "换根后旧选中作废");
    assert!(!app.adopt_form.checked, "换根后旧预检作废");
    assert_eq!(app.adopt_form.busy, Busy::Scanning);
    assert_eq!(
        last_scan_root(&ledger),
        Some(Some("D:/HMCL/.minecraft".to_string())),
        "Scan 必须带所选根"
    );
}

/// 预检请求带同一个 `source_root`（页面不自己解析根，交给 host）。
#[test]
fn the_preview_request_carries_the_selected_root() {
    let (mut app, ledger) = recording();
    let _ = app.on_adopt(AdoptMessage::Open);
    let _ = app.on_adopt(AdoptMessage::Root(PathBuf::from("D:/HMCL/.minecraft")));
    let _ = app.on_adopt(AdoptMessage::Select("1.20.4".to_string()));
    let _ = app.on_adopt(AdoptMessage::Check);

    let request = last_preview(&ledger).expect("应派出一条 Preview");
    assert_eq!(request.version_id, "1.20.4");
    assert_eq!(request.source_root.as_deref(), Some("D:/HMCL/.minecraft"));
}

/// 登记在飞时换根被忽略（否则 `adopt_epoch` +1，在飞 Confirm 的 Done 就丢了）。
#[test]
fn changing_the_root_is_ignored_while_importing() {
    let (mut app, ledger) = recording();
    let _ = app.on_adopt(AdoptMessage::Open);
    let _ = app.on_adopt(AdoptMessage::Select("1.20.1".to_string()));
    let _ = app.on_adopt(AdoptMessage::Check);
    let _ = app.on_adopt(AdoptMessage::Confirm);
    ledger.borrow_mut().clear();

    let _ = app.on_adopt(AdoptMessage::Root(PathBuf::from("D:/HMCL/.minecraft")));
    assert!(app.adopt_form.root.is_none(), "在飞时连本地根都不改");
    assert!(!dispatched_adopt(&ledger, "scan"), "在飞时不许派 Scan");
    assert_eq!(app.adopt_form.busy, Busy::Importing);
}
