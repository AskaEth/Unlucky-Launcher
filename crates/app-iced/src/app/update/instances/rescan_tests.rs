//! M655：重扫入口的**连点只发一趟**与**两种清标记**。
//!
//! | 用例 | 抓得住 | 抓不住 |
//! |---|---|---|
//! | [`a_double_click_dispatches_only_one_scan`] | 在飞守卫被删 / 放到守卫后面 ⇒ 两趟全量扫盘（presenter 的 `retry_scan` 每趟都破闸门、新起一条线程） | 真鼠标（这里从消息起跑） |
//! | [`the_snapshot_clears_the_pending_flag`] | 清标记的来源 ①（正常完成）被删 ⇒ 按钮永远停在「扫描中…」 | 真线程什么时候回来 |
//! | [`the_window_expiry_releases_the_button`] | 清标记的来源 ②（观察窗到期）被删 ⇒ 扫描挂死后按钮**永久禁用**（M302 r2 之后已就绪态没有 `Stalled` 屏可点） | 真实 15 s（把起跑时刻拨到窗口外，不 sleep） |

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use unlucky_design::color::SchemeFlavor;
use unlucky_presenter::dto::{AppCommand, AppEvent, Backend, CoreEvent};
use unlucky_presenter::settings_bridge::SettingsBridge;

use crate::app::state::App;
use crate::cli::Options;
use crate::pages::model::ScanPhase;
use crate::pages::InstanceMessage;
use crate::theme::Families;

use super::rescan::RESCAN_BUSY_WINDOW;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

/// 记账 + 可注入事件的后端（与 `scan_phase.rs` 的 `Recorder` 同一个形状；事件队列按拍补）。
#[derive(Debug, Default)]
struct Scripted {
    dispatched: Rc<RefCell<Vec<AppCommand>>>,
    queued: Rc<RefCell<Vec<AppEvent>>>,
}

impl Backend for Scripted {
    fn drain_events(&mut self) -> Vec<AppEvent> {
        std::mem::take(&mut self.queued.borrow_mut())
    }

    fn dispatch(&mut self, command: AppCommand) {
        self.dispatched.borrow_mut().push(command);
    }
}

/// 两个可观测句柄：派发记录 + 可补的事件队列。
type Handles = (Rc<RefCell<Vec<AppCommand>>>, Rc<RefCell<Vec<AppEvent>>>);

/// 已就绪、列表里有实例的实例页（= 页头那颗按钮可点的真实场景）。
fn ready_app() -> (App, Handles) {
    let dispatched = Rc::new(RefCell::new(Vec::new()));
    let queued = Rc::new(RefCell::new(Vec::new()));
    let mut app = App::with_presenter(
        Options::default(),
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(Scripted {
            dispatched: Rc::clone(&dispatched),
            queued: Rc::clone(&queued),
        }),
        SettingsBridge::memory_only(),
    );
    app.state
        .navigate(unlucky_presenter::router::Route::Instances);
    // 首份快照：页面从 `Scanning` 翻到 `Ready`（**有实例**）。
    queued
        .borrow_mut()
        .push(AppEvent::Core(CoreEvent::InstancesChanged(
            unlucky_presenter::mock_data::mock_instances(),
        )));
    app.pump();
    app.refresh_view();
    assert_eq!(
        app.view.instances.scan,
        ScanPhase::Ready,
        "前提：首份快照已落地"
    );
    assert!(
        !app.view.instances.rows.is_empty(),
        "前提：这是「Ready 态 + 有实例」"
    );
    (app, (dispatched, queued))
}

/// 派出去过几趟 `RefreshInstances`。
fn scans(dispatched: &Rc<RefCell<Vec<AppCommand>>>) -> usize {
    dispatched
        .borrow()
        .iter()
        .filter(|command| **command == AppCommand::RefreshInstances)
        .count()
}

/// **连点两次只发一趟**：第一下置「在飞」并派发；第二下在守卫处被丢弃。
#[test]
fn a_double_click_dispatches_only_one_scan() {
    let (mut app, (dispatched, _queued)) = ready_app();

    let _ = app.on_instance_message(InstanceMessage::RetryScan);
    app.refresh_view();
    assert_eq!(scans(&dispatched), 1, "第一下必须派一趟");
    assert!(
        app.view.instances.rescan_pending,
        "点下去之后按钮必须画成忙碌（禁用）"
    );

    let _ = app.on_instance_message(InstanceMessage::RetryScan);
    app.refresh_view();
    assert_eq!(
        scans(&dispatched),
        1,
        "连点不许发第二趟扫描（presenter 每趟都会破闸门、新起一条线程）"
    );
}

/// **来源 ①（正常完成）**：`InstancesChanged` 落地就清标记；之后按钮恢复可点。
#[test]
fn the_snapshot_clears_the_pending_flag() {
    let (mut app, (dispatched, queued)) = ready_app();
    let _ = app.on_instance_message(InstanceMessage::RetryScan);
    app.refresh_view();
    assert!(app.view.instances.rescan_pending);

    queued
        .borrow_mut()
        .push(AppEvent::Core(CoreEvent::InstancesChanged(
            unlucky_presenter::mock_data::mock_instances(),
        )));
    app.pump();
    app.refresh_view();
    assert!(
        !app.view.instances.rescan_pending,
        "快照落地必须清在飞标记（来源 ①）"
    );
    assert_eq!(scans(&dispatched), 1, "清标记不是再派一趟");

    // 恢复可点：下一趟真的能派出去。
    let _ = app.on_instance_message(InstanceMessage::RetryScan);
    assert_eq!(scans(&dispatched), 2, "清标记之后按钮必须恢复可点");
}

/// **来源 ②（观察窗到期）**：扫描挂死、快照永不回来 ⇒ 到期必须兜底放开，否则按钮永久禁用。
///
/// ## 判据必须绑住产品路径（r1 复审 P2-1）
///
/// 旧写法只断言 `!view.instances.rescan_pending`，而 [`App::rescan_pending`] **自己**就带 15s
/// 时长判断：把 `rescan_since` 拨到窗口外之后，字段有没有被 `expire_rescan_if_due` **真清掉**
/// 根本看不出来（删掉整个调用照样绿）。又因为这一拍 `advance` 多半本来就要刷新（进场动效 /
/// toast 能让 `view_dirty` 为真），「置脏重画」那一行删掉也看不出来。
///
/// 现在先让动效跑到静止，再拨表、走**一拍** `advance`，断言两条产品路径：
/// ① `rescan_since.is_none()`——抓「到期清标记的调用被删」；
/// ② 模型里的 `rescan_pending` 跟着翻假且 `refreshes` 增加——抓「只清字段、不置脏重画」。
///
/// 两条变异都实测过会红（删 `expire_rescan_if_due` 调用 / 只删 `view_dirty = true`）。
#[test]
fn the_window_expiry_releases_the_button() {
    let (mut app, (dispatched, _queued)) = ready_app();
    let _ = app.on_instance_message(InstanceMessage::RetryScan);
    app.refresh_view();
    assert!(app.view.instances.rescan_pending);

    // 先把启动残留的动效 / 一次性状态刷新跑完：连续一拍不再置脏，才说明管线真的静止
    // （复审实测：进场主题淡入 / toast 会让这一拍本来就要刷新，不静止就分不清「到期置的脏」）。
    for _ in 0..300 {
        app.advance(Duration::from_millis(33));
        if !app.view_dirty {
            break;
        }
    }
    assert!(
        !app.view_dirty,
        "前提：动效没有在 10 s 内静止，下面的差分测不到东西"
    );
    // 再确认「静止之后的一拍」确实不刷新（否则 `refreshes` 的增量就证明不了是到期那条路径）。
    let quiet = app.refreshes;
    app.advance(Duration::from_millis(33));
    assert_eq!(
        app.refreshes, quiet,
        "前提：静止之后的一拍不该再刷新；否则「到期置脏」与「本来就要重画」分不开"
    );
    assert!(
        app.view.instances.rescan_pending,
        "前提：窗口还没到，按钮仍是忙碌"
    );

    // 拨表到窗口之外（不 sleep）。
    app.rescan_since = Some(Instant::now() - RESCAN_BUSY_WINDOW - Duration::from_millis(1));
    let refreshes = app.refreshes;
    app.advance(Duration::from_millis(33));

    assert!(
        app.rescan_since.is_none(),
        "观察窗到期必须**真正清掉**在飞标记（来源 ②）；只看 `rescan_pending` 会被它自带的时长判断骗过"
    );
    assert!(
        !app.view.instances.rescan_pending,
        "到期清标记之后必须置脏重画：按钮不能停在「扫描中…」等一条无关事件来救"
    );
    assert!(
        app.refreshes > refreshes,
        "到期这一拍必须真的重建视图模型（`view_dirty = true` 被删时会停在旧模型）"
    );
    assert_eq!(scans(&dispatched), 1, "放行不是派发：不许多打一趟");

    let _ = app.on_instance_message(InstanceMessage::RetryScan);
    assert_eq!(scans(&dispatched), 2, "到期之后按钮必须恢复可点");
}
