//! M604 的**触发 / 去重**用例（PlanDoc/15 §4.1 / §4.2）。
//!
//! 从 `app/crash_window.rs` 搬出：那边加上用例会越过 400 行硬线（AGENTS.md §3-1）。
//! 抓得住：把「崩溃类」判据放宽到 `SilentFail` / `Ok`（正常退出也开窗）；把去重键从
//! `session id` 换成「窗口现在开没开」（用户关掉后同一场会自己弹回来）；把「用户停止」的判据
//! 从 `LaunchFinished.killed` 改成别的旁证（快照 / 退出码 / `failure`）；把 Busy 阶段的停止
//! 当成「我们发过 kill」（真崩溃的分离窗被静默压掉）。
//! 抓不住：真的 `window::open`（测试里 `Task` 不执行）——那由报告里的真机取证覆盖；也抓不住
//! presenter 把 `killed` 派生错的 bug（那由 core 的 `launcher_stopped` 用例与本单的变异负责）。

use std::time::Duration;

use super::*;
use unlucky_presenter::dto::InstanceRuntime;
use unlucky_presenter::dto::LaunchFinished;
use unlucky_presenter::dto::LogOutcome;

use crate::app::windows::WindowKind;

fn app() -> App {
    headless(Options::default(), SchemeFlavor::Light)
}

/// 某实例现在的运行时是不是满足 `want`（夹具断言用）。
fn runtime_is(app: &App, id: &str, want: impl Fn(&InstanceRuntime) -> bool) -> bool {
    app.state
        .instances
        .iter()
        .find(|row| row.id == id)
        .is_some_and(|row| want(&row.runtime))
}

/// 夹具：`Launch` 同一拍就回流 **Busy**（mock 后端的脚本从下载阶段开始）。
fn busy_instance(app: &mut App, id: &str) {
    let _ = app.update(Message::Boot);
    let _ = app.update(Message::Page(pages::Message::Launch(id.to_owned())));
    assert!(
        runtime_is(app, id, |runtime| matches!(
            runtime,
            InstanceRuntime::Busy { .. }
        )),
        "夹具：{id} 必须停在 Busy（mock 脚本 0~3s）"
    );
}

/// 夹具：把 mock 脚本推到 **Running**（3s 之后；每拍 33ms，100 拍足够）。
fn running_instance(app: &mut App, id: &str) {
    let _ = app.update(Message::Boot);
    let _ = app.update(Message::Page(pages::Message::Launch(id.to_owned())));
    for _ in 0..100 {
        app.advance(Duration::from_millis(33));
    }
    assert!(
        runtime_is(app, id, |runtime| matches!(
            runtime,
            InstanceRuntime::Running { .. }
        )),
        "夹具：{id} 必须先跑到 Running（mock 脚本 3s 转运行中）"
    );
}

/// 往 presenter 快照里塞一条「启动收尾」再刷新（与真 host 的回流同一条路：`launch_ends` +1
/// 且 `last_launch_end` 换成这一条）。
///
/// `killed` 就是 presenter 从 core 的 `ExitAnalysis` 投影出来的那一位（用户停止 = true，
/// 真崩溃 / 外部强杀 = false），夹具按真事件的形状原样喂进来。
fn finish_full(app: &mut App, instance: &str, session: &str, outcome: LogOutcome, killed: bool) {
    app.state.launch_ends = app.state.launch_ends.saturating_add(1);
    app.state.last_launch_end = Some(Box::new(LaunchFinished {
        killed,
        terminated_externally: false,
        id: instance.to_owned(),
        session: session.to_owned(),
        outcome,
        exit_code: Some(1),
        uptime_ms: 40_000,
        failure: None,
    }));
    app.refresh_view();
}

fn finish(app: &mut App, session: &str, outcome: LogOutcome) {
    finish_full(app, "i-1", session, outcome, false);
}

/// 指定实例 id 的收尾（`finish` 的通用形）。
fn finish_for(app: &mut App, instance: &str, session: &str, outcome: LogOutcome) {
    finish_full(app, instance, session, outcome, false);
}

/// 用户点停止后的收尾：presenter 给 `Crashed` + `killed: true`（`ExitType::Killed` 的投影）。
fn finish_stopped(app: &mut App, instance: &str, session: &str) {
    finish_full(app, instance, session, LogOutcome::Crashed, true);
}

/// 一条「进程根本没起来」的收尾（装配 / spawn 失败）：presenter 也填 `Crashed`。
fn finish_without_starting(app: &mut App, session: &str) {
    app.state.launch_ends = app.state.launch_ends.saturating_add(1);
    app.state.last_launch_end = Some(Box::new(LaunchFinished {
        killed: false,
        terminated_externally: false,
        id: "i-1".to_owned(),
        session: session.to_owned(),
        outcome: LogOutcome::Crashed,
        exit_code: None,
        uptime_ms: 0,
        failure: Some(unlucky_presenter::dto::LaunchFailureView::new(
            unlucky_presenter::dto::LaunchFailureStage::Spawn,
            "java 不在 PATH 上（夹具）",
        )),
    }));
    app.refresh_view();
}

/// 崩一场 ⇒ 排队开窗；主窗不导航、身份不动。
#[test]
fn a_crash_opens_the_window_without_touching_the_main_window() {
    let mut app = app();
    let main = iced::window::Id::unique();
    app.set_main_window(main);
    let route = app.state.route().clone();

    finish(&mut app, "s-1", LogOutcome::Crashed);

    assert!(app.pending_crash, "崩溃类结局必须把「开窗」排进这一拍");
    assert!(
        app.crash.is_some(),
        "报告内容要立起来（主窗关掉后还能重开）"
    );
    assert_eq!(
        app.crash.as_ref().map(|crash| crash.session.as_str()),
        Some("s-1")
    );
    assert_eq!(app.state.route(), &route, "开崩溃窗不许把主窗导航走");
}

/// 正常退出 / 静默失败**永远**不开窗（判据只有「崩溃类」这一档）。
#[test]
fn only_crash_class_endings_open_a_window() {
    for outcome in [LogOutcome::Ok, LogOutcome::SilentFail] {
        let mut app = app();
        app.set_main_window(iced::window::Id::unique());
        finish(&mut app, "s-1", outcome);
        assert!(!app.pending_crash, "{outcome:?} 不该开崩溃窗");
        assert!(app.crash.is_none());
    }
}

/// **M604 r2 / M607：用户主动停止不是崩溃**。
///
/// 走界面同一条通路（`pages::Message::Stop` → `AppCommand::StopInstance`），再喂该实例的收尾
/// 事件——presenter 对 `ExitType::Killed` 的投影正是 `Crashed` + exit 1 + `killed: true`
/// （结局与真崩溃同形，只有权威位不同）。分离窗只读 `finished.killed`。
///
/// 变异证明：删掉 `opens_crash_window` 里的 `!finished.killed` ⇒ 本用例红
/// （`用户主动停止不许排开窗` 那一句）。
#[test]
fn a_user_stopped_session_does_not_open_the_crash_window() {
    let mut app = app();
    app.set_main_window(iced::window::Id::unique());
    // 夹具：实例真的在跑（快照 `Running { pid }`）——界面的 Stop 按钮在 Busy 阶段也会画，
    // 但只有 Running 阶段的停止能被 host 执行。
    running_instance(&mut app, "survival");

    // 用户点「停止」：派命令（mock 后端不会回 LaunchFinished）。
    let _ = app.update(Message::Page(pages::Message::Stop("survival".to_owned())));
    finish_stopped(&mut app, "survival", "s-1");

    assert!(!app.pending_crash, "用户主动停止不许排开窗");
    assert!(app.crash.is_none(), "用户主动停止不许生成崩溃报告");
    let _ = app.drain_crash_window();
    assert!(
        app.windows.id(WindowKind::Crash).is_none(),
        "用户主动停止把崩溃窗开出来了"
    );
}

/// **M671：被外部程序结束（D10）不是崩溃现场。**
///
/// presenter 对任务管理器 / `taskkill /F` 的投影是 `Crashed` + exit 1 + `killed: false` +
/// `terminated_externally: true`（与真崩溃只差后两位）。分离窗必须读这一位。
///
/// 变异证明：删掉 `opens_crash_window` 里的 `!finished.terminated_externally` ⇒ 本用例红。
#[test]
fn an_externally_terminated_session_does_not_open_the_crash_window() {
    let mut app = app();
    app.set_main_window(iced::window::Id::unique());
    app.state.launch_ends = app.state.launch_ends.saturating_add(1);
    app.state.last_launch_end = Some(Box::new(LaunchFinished {
        killed: false,
        terminated_externally: true,
        id: "i-1".to_owned(),
        session: "s-ext".to_owned(),
        outcome: LogOutcome::Crashed,
        exit_code: Some(1),
        uptime_ms: 40_000,
        failure: None,
    }));
    app.refresh_view();

    assert!(!app.pending_crash, "外部结束不许排开窗（它不是游戏崩了）");
    assert!(app.crash.is_none(), "外部结束不许生成崩溃报告");
    let _ = app.drain_crash_window();
    assert!(
        app.windows.id(WindowKind::Crash).is_none(),
        "外部结束把崩溃窗开出来了"
    );
}

/// **M607：Busy 阶段的停止没有杀进程，后续真崩溃必须开窗。**
///
/// 可达路径：`can_stop` = `Busy | Running`（启动中就画按钮）→ `StopInstance` 在 Busy 阶段
/// `running_pid` 为 `None`，只弹 toast、不取消在飞启动 → 游戏随后真跑起来并崩溃。presenter
/// 对这条真崩溃给 `killed: false`（没有 kill 登记），分离窗必须开。
///
/// 迁移自 M604 r3 的同名用例（旧路是「Busy 阶段不记 `stopped_by_user`」，旧路已删）。
///
/// 变异证明：把 `opens_crash_window` 改成「快照不是 Running 就当用户停止」⇒ 本用例红
/// （`Busy 阶段的停止没有生效` 那一句）。
#[test]
fn a_stop_during_busy_does_not_swallow_a_later_crash() {
    let mut app = app();
    app.set_main_window(iced::window::Id::unique());
    busy_instance(&mut app, "survival");

    // Busy 中点停止：host 侧 `running_pid` 为 None ⇒ 只弹 toast，启动继续。
    let _ = app.update(Message::Page(pages::Message::Stop("survival".to_owned())));
    // 启动继续 → 真崩溃（presenter 只给 Crashed + failure=None）。
    finish_for(&mut app, "survival", "s-1", LogOutcome::Crashed);

    assert!(
        app.pending_crash,
        "Busy 阶段的停止没有生效 ⇒ 后续真崩溃必须开窗"
    );
    assert!(app.crash.is_some());
}

/// **M607：停止是「这一场」的事实，不许吞掉同一实例的下一场真崩溃。**
///
/// 第一场用户停止（`killed: true`）⇒ 不开窗；同一实例的**下一场**真崩溃（`killed: false`）
/// ⇒ 必须开窗。迁移自 M604 r3 的
/// `a_consumed_stop_does_not_swallow_the_next_crash_of_the_same_instance`
/// （旧路是「收尾时唯一取走 `stopped_by_user`」，旧路已删）。
///
/// 变异证明：把 `killed` 改成「按实例 id 记一份、永远为真」⇒ 第二场也被压掉，本用例红。
#[test]
fn a_stopped_session_does_not_swallow_the_next_crash_of_the_same_instance() {
    let mut app = app();
    app.set_main_window(iced::window::Id::unique());
    running_instance(&mut app, "survival");
    let _ = app.update(Message::Page(pages::Message::Stop("survival".to_owned())));

    finish_stopped(&mut app, "survival", "s-1");
    assert!(!app.pending_crash, "第一场：用户停止 ⇒ 不开窗");

    finish_for(&mut app, "survival", "s-2", LogOutcome::Crashed);
    assert!(
        app.pending_crash,
        "同一实例的第二场真崩溃必须开窗（停止只描述第一场）"
    );
}

/// 进程**没起来**（装配 / spawn 失败）也不是崩溃现场：presenter 同样给 `Crashed`，但
/// `failure` 有值 ⇒ 不开窗（M187 的启动失败对话框负责说这件事）。
#[test]
fn a_launch_failure_that_never_started_does_not_open_the_crash_window() {
    let mut app = app();
    app.set_main_window(iced::window::Id::unique());
    finish_without_starting(&mut app, "s-1");
    assert!(!app.pending_crash, "没有进程的失败不是崩溃现场");
    assert!(app.crash.is_none());
}

/// **去重键 = session id**：用户关掉崩溃窗之后，同一场再来事件**不许自己弹回来**。
///
/// 变异证明：把去重键换成 `windows.crash.is_some()`（或删掉 `crash_opened` 的判断）⇒
/// 第二次 `finish` 会重新置 `pending_crash`，本用例红。
#[test]
fn a_second_event_for_the_same_session_does_not_reopen_a_closed_window() {
    let mut app = app();
    app.set_main_window(iced::window::Id::unique());

    finish(&mut app, "s-1", LogOutcome::Crashed);
    let _ = app.drain_crash_window();
    let crash = app
        .windows
        .id(WindowKind::Crash)
        .expect("第一次崩溃必须排出了窗口 id");

    // 用户关掉崩溃窗（报告内容留着，主窗入口可重开）。
    let _ = app.update(Message::WindowClosed(crash));
    assert!(app.windows.id(WindowKind::Crash).is_none());
    assert!(app.crash.is_some(), "报告内容要留着给主窗入口");

    // 同一场再来一条收尾事件（诊断晚到 / 事件重复）：不许开新窗。
    finish(&mut app, "s-1", LogOutcome::Crashed);
    assert!(
        !app.pending_crash,
        "同一 session 不许重开崩溃窗（去重键必须是 session id）"
    );
    let _ = app.drain_crash_window();
    assert!(
        app.windows.id(WindowKind::Crash).is_none(),
        "同一 session 的第二条事件把窗重新开出来了"
    );
}

/// 换一场（新 session）⇒ 再崩一次就是新键，窗口重新开、内容换成新那场。
#[test]
fn a_new_session_after_the_close_starts_a_fresh_report() {
    let mut app = app();
    app.set_main_window(iced::window::Id::unique());

    finish(&mut app, "s-1", LogOutcome::Crashed);
    let _ = app.drain_crash_window();
    let crash = app.windows.id(WindowKind::Crash).expect("第一扇");
    let _ = app.update(Message::WindowClosed(crash));

    finish(&mut app, "s-2", LogOutcome::Crashed);
    assert!(app.pending_crash, "新 session 是新键 ⇒ 要开窗");
    let _ = app.drain_crash_window();
    assert!(app.windows.id(WindowKind::Crash).is_some());
    assert_eq!(
        app.crash.as_ref().map(|crash| crash.session.as_str()),
        Some("s-2")
    );
}

/// 主窗入口：报告在、窗不在 ⇒ 可用；窗开着 ⇒ 不可用（那个状态点了也只是聚焦）。
#[test]
fn the_main_entry_is_only_offered_while_the_window_is_closed() {
    let mut app = app();
    app.set_main_window(iced::window::Id::unique());
    assert!(!app.crash_entry_available(), "没崩溃过就没有入口");

    finish(&mut app, "s-1", LogOutcome::Crashed);
    assert!(!app.crash_entry_available(), "窗正要开，入口不画");
    let _ = app.drain_crash_window();
    assert!(!app.crash_entry_available(), "窗开着时入口不画");

    let crash = app.windows.id(WindowKind::Crash).expect("开着");
    let _ = app.update(Message::WindowClosed(crash));
    assert!(app.crash_entry_available(), "窗关掉之后主窗入口必须出现");
}

/// 主窗入口真的能把窗重新开出来（报告内容还在，不必再崩一次）。
#[test]
fn the_main_entry_reopens_the_report() {
    let mut app = app();
    app.set_main_window(iced::window::Id::unique());
    finish(&mut app, "s-1", LogOutcome::Crashed);
    let _ = app.drain_crash_window();
    let crash = app.windows.id(WindowKind::Crash).expect("开着");
    let _ = app.update(Message::WindowClosed(crash));
    assert!(app.windows.id(WindowKind::Crash).is_none());

    let _ = app.open_crash_report();
    assert!(
        app.windows.id(WindowKind::Crash).is_some(),
        "主窗入口必须重新排出一扇崩溃窗"
    );
}
