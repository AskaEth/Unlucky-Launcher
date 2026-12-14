//! M619：安装槽位的「已经在跑」守卫。**call-site 用例**——两条都走真 `dispatch`。
//!
//! | 用例 | 抓得住什么 | 抓不住什么 |
//! |---|---|---|
//! | [`a_second_install_request_is_refused_and_the_first_stays_authoritative`] | 第二次 `InstallVersion` 不覆盖 `install_cancel`、不换代次、后台只 launch 一次，并给用户一条 Warn Toast | 不测真网络/真下载：第一条用空版本号让后台**联网前就失败**（`run` 的第一个检查），所以「正在跑」是人为维持的窗口 |
//! | [`the_slot_reopens_after_the_first_install_reaches_a_terminal_state`] | 成功 / 失败 / 取消三条收尾路径都把槽位放回 `None`，随后新请求能接单；旧代次的迟到收尾不会清掉新一轮的句柄 | 不测后台线程真的停下（那是 `cancel_tests` 里 `#[ignore]` 的真网络用例） |
//!
//! 用例共享 `install::spawns()` 这个全局计数，所以用一把锁串行执行（各自仍有独立的临时根）。

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use crate::dto::{
    AppCommand, AppEvent, Backend, ContentFailure, ContentFailureKind, CreateRequest,
    InstallProgressView, InstallStage, LoaderKind,
};
use crate::host::env::HostEnv;
use crate::host::job::HostTask;
use crate::host::CoreHost;
use crate::toast::{ToastKind, INSTALL_ALREADY_RUNNING_CODE};

use super::spawns;

static SERIAL: Mutex<()> = Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn temp_root(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ull-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn progress() -> InstallProgressView {
    InstallProgressView {
        version: "1.20.1".to_string(),
        stage: InstallStage::Downloading,
        files_done: 1,
        files_total: 2,
        ..InstallProgressView::new()
    }
}

#[test]
fn a_second_install_request_is_refused_and_the_first_stays_authoritative() {
    let _serial = serial();
    let dir = temp_root("m619-duplicate");
    let mut host = CoreHost::headless(HostEnv::at_root(&dir));

    let spawns_before = spawns();
    host.dispatch(AppCommand::InstallVersion(String::new()));
    let first: Arc<AtomicBool> = host
        .install_cancel
        .clone()
        .expect("第一条安装必须占住取消槽位");
    let epoch_after_first = host.install_epoch;
    assert_eq!(
        spawns(),
        spawns_before + 1,
        "第一条要真的派出去一趟后台安装"
    );

    // 连点第二次（真 `AppCommand::InstallVersion`，与用户点按钮同一条路）。
    host.dispatch(AppCommand::InstallVersion(String::new()));

    assert!(
        host.install_cancel
            .as_ref()
            .is_some_and(|cancel| Arc::ptr_eq(cancel, &first)),
        "第二条必须被拒：取消槽位仍然只能指向第一条的句柄（覆盖它 = 第一条再也取消不了）"
    );
    assert_eq!(
        host.install_epoch, epoch_after_first,
        "第二条必须被拒：代次不许再 +1（+1 会把第一条的收尾当成旧任务丢掉）"
    );
    assert_eq!(
        spawns(),
        spawns_before + 1,
        "第二条必须被拒：后台只许 launch 一次"
    );

    let events = host.drain_events();
    assert!(
        events.iter().any(|event| matches!(
            event,
            AppEvent::Toast(toast)
                if toast.kind == ToastKind::Warn
                    && toast.key.as_deref() == Some(INSTALL_ALREADY_RUNNING_CODE)
        )),
        "拒绝不能静默：必须给用户一条明确的 Toast（实际事件：{events:?}）"
    );

    // 向导那条入口共用同一个槽位：同样拒绝、同样不覆盖第一条、同样不派后台。
    host.dispatch(AppCommand::CreateInstance(CreateRequest {
        version: "1.20.4".to_string(),
        loader: LoaderKind::Fabric,
        loader_version: String::new(),
        name: String::new(),
    }));
    assert!(
        host.install_cancel
            .as_ref()
            .is_some_and(|cancel| Arc::ptr_eq(cancel, &first)),
        "CreateInstance 也必须被拒：它与下载页共用同一个取消槽位"
    );
    assert_eq!(
        spawns(),
        spawns_before + 1,
        "CreateInstance 被拒后不得再派一趟后台"
    );
    assert!(
        host.drain_events().iter().any(|event| matches!(
            event,
            AppEvent::Toast(toast)
                if toast.kind == ToastKind::Warn
                    && toast.key.as_deref() == Some(INSTALL_ALREADY_RUNNING_CODE)
        )),
        "CreateInstance 被拒也必须给用户一条明确的 Toast"
    );

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_slot_reopens_after_the_first_install_reaches_a_terminal_state() {
    let _serial = serial();
    let dir = temp_root("m619-reopen");
    let mut host = CoreHost::headless(HostEnv::at_root(&dir));

    // ---- 成功收尾 ----
    host.dispatch(AppCommand::InstallVersion(String::new()));
    let first_epoch = host.install_epoch;
    assert!(host.install_cancel.is_some(), "第一条应当在跑");
    host.handle(HostTask::InstallDone {
        progress: Box::new(progress()),
        result: Ok("1.20.1".to_string()),
        epoch: first_epoch,
    });
    assert!(host.install_cancel.is_none(), "成功后槽位必须放开");

    let spawns_before = spawns();
    host.dispatch(AppCommand::InstallVersion(String::new()));
    assert!(host.install_cancel.is_some(), "成功之后要能接新单");
    assert_ne!(host.install_epoch, first_epoch, "新单必须领新代次");
    assert_eq!(spawns(), spawns_before + 1, "新单必须真的派出去");

    // ---- 失败收尾（与成功走同一格清理） ----
    let second_epoch = host.install_epoch;
    host.handle(HostTask::InstallDone {
        progress: Box::new(progress()),
        result: Err(ContentFailure::new(ContentFailureKind::Other, "坏了")),
        epoch: second_epoch,
    });
    assert!(host.install_cancel.is_none(), "失败后槽位也必须放开");

    // ---- 取消：当场放开（不等后台线程停） ----
    host.dispatch(AppCommand::InstallVersion(String::new()));
    assert!(host.install_cancel.is_some(), "取消前应当在跑");
    host.dispatch(AppCommand::CancelInstall);
    assert!(
        host.install_cancel.is_none(),
        "取消后必须立刻回到可接单（旧代次的收尾会被丢，没人替这里清句柄）"
    );

    let spawns_before = spawns();
    host.dispatch(AppCommand::InstallVersion(String::new()));
    assert!(host.install_cancel.is_some(), "取消后可以立刻接新单");
    assert_eq!(spawns(), spawns_before + 1, "取消后的新单必须真的派出去");

    // 已取消那趟迟到的 `InstallDone` 带旧代次：不许清掉新一轮的句柄。
    host.handle(HostTask::InstallDone {
        progress: Box::new(progress()),
        result: Err(ContentFailure::new(ContentFailureKind::Other, "已取消")),
        epoch: first_epoch,
    });
    assert!(
        host.install_cancel.is_some(),
        "旧代次的迟到收尾不许清掉新一轮的取消句柄"
    );

    std::fs::remove_dir_all(&dir).ok();
}
