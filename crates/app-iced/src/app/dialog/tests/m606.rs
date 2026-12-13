//! M606 / M607：用户主动停止 ⇒ **不弹** M187 的失败框（与分离窗 M604 同一口径）。
//!
//! 走的是产品的同一条路：界面 `Stop` → 收尾事件进来 → `refresh_view` 的 `launch_ends` 分支。
//! 收尾事件读的是 presenter 的 `LaunchFinished.killed`（从 core 的 `ExitAnalysis` 直接投影）。
//! 收尾事件本身是注入的（mock 后端不会回 `LaunchFinished`），这正是这条用例**抓不住**的部分：
//! 真机上 host 杀进程之后 `killed` 的实际取值、以及「事件到达 UI 的那一拍」的时序，只能在真机上验。
//!
//! 抓得住：把 `dialog::opens_failure_dialog` 里的 `!finished.killed` 去掉 ⇒
//! [`a_user_stopped_session_does_not_pop_the_crash_dialog`] 红；把 `killed` 改成「按实例 id
//! 记一份、永远为真」⇒ [`a_stopped_session_does_not_swallow_the_next_crash_dialog`] 红。

use std::time::Duration;

use unlucky_core::launch::crash_report::{self, CrashReport, ReportContext, SessionAttribution};
use unlucky_i18n::{Catalog, Key};
use unlucky_presenter::dto::{
    InstanceRuntime, LaunchFailureStage, LaunchFailureView, LaunchFinished, LogOutcome,
};

use crate::app::Message;
use crate::pages;

use super::{headless, report, slot_guard};

/// 某实例现在的运行时是不是满足 `want`（夹具断言用）。
fn runtime_is(
    app: &crate::app::state::App,
    id: &str,
    want: impl Fn(&InstanceRuntime) -> bool,
) -> bool {
    app.state
        .instances
        .iter()
        .find(|row| row.id == id)
        .is_some_and(|row| want(&row.runtime))
}

/// 把 mock 脚本推到 **Running**（3s 之后；每拍 33ms，100 拍足够）——
/// 与 `app/tests/crash_window.rs` 的 `running_instance` 同一条路、同一理由：
/// 只有 Running 阶段的停止真的生效（host 的 `running_pid` 只认这一档）。
fn running_instance(app: &mut crate::app::state::App, id: &str) {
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

/// 用户在界面上点「停止」（产品的唯一入口，只派 `AppCommand::StopInstance`）。
fn stop(app: &mut crate::app::state::App, id: &str) {
    let _ = app.update(Message::Page(pages::Message::Stop(id.to_owned())));
}

/// 往 presenter 快照里塞一条「启动收尾」再刷新（与真 host 的回流同一条路：
/// `launch_ends` +1 且 `last_launch_end` 换成这一条）。
///
/// `killed` 是 presenter 从 core 的 `ExitAnalysis` 投影的权威位：用户点停止 = true，
/// 真崩溃 / 外部强杀 = false。
fn finish_with_killed(
    app: &mut crate::app::state::App,
    instance: &str,
    session: &str,
    outcome: LogOutcome,
    failure: Option<LaunchFailureView>,
    killed: bool,
) {
    app.state.launch_ends = app.state.launch_ends.saturating_add(1);
    app.state.last_launch_end = Some(Box::new(LaunchFinished {
        killed,
        terminated_externally: false,
        id: instance.to_owned(),
        session: session.to_owned(),
        outcome,
        exit_code: if failure.is_some() { None } else { Some(1) },
        uptime_ms: 40_000,
        failure,
    }));
    app.refresh_view();
}

fn finish(
    app: &mut crate::app::state::App,
    instance: &str,
    session: &str,
    outcome: LogOutcome,
    failure: Option<LaunchFailureView>,
) {
    finish_with_killed(app, instance, session, outcome, failure, false);
}

/// 用户点停止后的收尾：presenter 给 `Crashed` + `killed: true`（与真崩溃只有这一位不同）。
fn finish_stopped(app: &mut crate::app::state::App, instance: &str, session: &str) {
    finish_with_killed(app, instance, session, LogOutcome::Crashed, None, true);
}

/// 真崩溃的现场（`session` 与收尾事件同源，否则 `open_failure_dialog` 的并发守卫会拦下）。
fn crash_report_for(session: &str, tail: Vec<String>) -> CrashReport {
    let mut published = report(true, tail);
    published.session = session.to_string();
    published
}

/// **用户主动停止 ⇒ 不弹**（M606 的判据本体；M607 起读 `killed`）。
///
/// 变异证明：去掉 `opens_failure_dialog` 的 `!finished.killed` ⇒ 第一句立刻红：presenter 对
/// `ExitType::Killed` 的投影正是 `Crashed` + exit 1，只有 `killed` 这一位不同。
#[test]
fn a_user_stopped_session_does_not_pop_the_crash_dialog() {
    let _slot = slot_guard();
    let mut app = headless();
    crash_report::publish(crash_report_for("9f2c", vec!["Killed".to_string()]));
    running_instance(&mut app, "survival");

    stop(&mut app, "survival");
    finish_stopped(&mut app, "survival", "9f2c");

    assert!(
        app.state.dialogs.current().is_none(),
        "用户主动停止不许弹「崩溃」框"
    );
    assert!(
        app.dialog_card.is_none(),
        "卡片也不许建（否则导出按钮指向假现场）"
    );
    assert!(app.dialog_model.is_none(), "模型里也不该出现这个框");
    crash_report::clear();
}

/// **真崩溃照旧弹**（M187 的行为不许被这次改动缩小）。
#[test]
fn a_real_crash_still_pops_the_dialog() {
    let _slot = slot_guard();
    let mut app = headless();
    crash_report::publish(crash_report_for(
        "9f2c",
        vec!["Exception in thread \"main\"".to_string()],
    ));
    running_instance(&mut app, "survival");

    finish(&mut app, "survival", "9f2c", LogOutcome::Crashed, None);

    assert!(app.state.dialogs.current().is_some(), "真崩溃必须弹框");
    let card = app.dialog_card.as_ref().expect("卡片");
    assert_eq!(card.report.session, "9f2c", "弹的是这一场的现场");
    crash_report::clear();
}

/// **M671：被外部程序结束 ⇒ 弹框，但标题与正文都不说「崩溃」。**
///
/// 外部结束不是用户停止（`killed == false`），因此仍然要解释这一场为什么结束；
/// 措辞由 `terminated_externally` 换 key。变异证明：删掉 `dialog.rs` 的标题分支 ⇒ 标题断言红；
/// 删掉 `failure_body` 的 `terminated_externally` 分支 ⇒ 正文断言红。
#[test]
fn an_externally_terminated_session_pops_a_dialog_that_says_so() {
    let _slot = slot_guard();
    let mut app = headless();
    crash_report::publish(crash_report_for("9f2c", Vec::new()));
    running_instance(&mut app, "survival");

    app.state.launch_ends = app.state.launch_ends.saturating_add(1);
    app.state.last_launch_end = Some(Box::new(LaunchFinished {
        killed: false,
        terminated_externally: true,
        id: "survival".to_owned(),
        session: "9f2c".to_owned(),
        outcome: LogOutcome::Crashed,
        exit_code: Some(1),
        uptime_ms: 40_000,
        failure: None,
    }));
    app.refresh_view();

    let model = app
        .dialog_model
        .as_ref()
        .expect("外部结束仍要解释（不能被静默压掉）");
    let catalog = Catalog::of(app.lang());
    assert_eq!(
        model.title,
        catalog.text(Key::CrashDialogTitleExternallyTerminated),
        "标题要说「被外部结束」"
    );
    let body = model.body_text();
    assert!(
        body.contains(catalog.text(Key::CrashDialogExternallyTerminated)),
        "正文要说「被外部程序结束」：{body}"
    );
    assert!(
        !body.contains(catalog.text(Key::CrashDialogStartedThenDied)),
        "外部结束不许套「异常退出」的崩溃口径：{body}"
    );
    crash_report::clear();
}

/// **停止是「这一场」的事实，同一实例的下一场真崩溃仍要弹**。
///
/// 迁移自 M606 的 `a_consumed_stop_does_not_swallow_the_next_crash_dialog`（旧路是
/// 「`note_launch_end` 的 `remove`」，旧路已删）。
///
/// 变异证明：把 `killed` 改成「按实例 id 记一份、永远为真」⇒ 第二场也被静默压掉，本用例红。
#[test]
fn a_stopped_session_does_not_swallow_the_next_crash_dialog() {
    let _slot = slot_guard();
    let mut app = headless();
    crash_report::publish(crash_report_for("9f2c", vec!["Killed".to_string()]));
    running_instance(&mut app, "survival");
    stop(&mut app, "survival");

    finish_stopped(&mut app, "survival", "9f2c");
    assert!(
        app.state.dialogs.current().is_none(),
        "第一场：用户停止 ⇒ 不弹"
    );

    finish(&mut app, "survival", "9f2c", LogOutcome::Crashed, None);
    assert!(
        app.state.dialogs.current().is_some(),
        "同一实例的第二场真崩溃必须弹（停止标记已被取走）"
    );
    crash_report::clear();
}

/// **进程没起来（`failure: Some`）⇒ 保持现状：弹**，而分离窗不开（M604 的口径，M606 不改）。
///
/// 这一条的框标题是「启动失败」而不是「崩溃」（现场由 `CrashReport::before_start` 登记、
/// `started()` 为假），所以它不是用户抱怨的那只假崩溃框。
///
/// 变异证明：给 `opens_failure_dialog` 加上 `&& finished.failure.is_none()` ⇒ 本用例红。
#[test]
fn a_launch_failure_that_never_started_still_pops_the_dialog() {
    let _slot = slot_guard();
    let mut app = headless();
    let context = ReportContext::new(
        "survival",
        "生存",
        "1.20.4",
        std::path::Path::new("/instances/survival"),
        std::path::Path::new("/logs"),
        std::time::SystemTime::now(),
        "os=windows",
    );
    crash_report::publish(CrashReport::before_start(
        &context,
        "spawn",
        "javaw.exe 不存在（夹具）",
        "spawn",
        Some(SessionAttribution {
            id: "9f2c",
            log: None,
        }),
    ));

    finish(
        &mut app,
        "survival",
        "9f2c",
        LogOutcome::Crashed,
        Some(LaunchFailureView::new(
            LaunchFailureStage::Spawn,
            "javaw.exe 不存在（夹具）",
        )),
    );

    assert!(
        app.state.dialogs.current().is_some(),
        "进程没起来的失败仍要弹框（M298 修的那条静默漏弹）"
    );
    assert!(
        !app.pending_crash,
        "没有进程的失败不是崩溃现场：分离窗不开（M604 的口径）"
    );
    crash_report::clear();
}
