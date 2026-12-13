//! 从 `tests.rs` 分出的「早退路径放回在跑计数、取消安装不受影响」（判据写在用例自己的注释里）。

use super::harness::{pack_events, pump, pump_until, temp_dir};

use crate::dto::ConflictDecisionsView;

#[test]
fn a_failed_import_releases_the_in_flight_flag_and_keeps_install_cancel_intact() {
    // 复审 r2 P2-1 的护栏：早退路径必须把「在跑」计数放回去，否则之后**下载页**的
    // 「取消安装」会被当成导入取消（不发 `InstallCancelled`，还给内容库画一句假话）。
    use crate::dto::{
        AppCommand, AppEvent, Backend, CoreEvent, ImportRequestView, PackCommand, PackEvent,
    };

    let dir = temp_dir("inflight-guard");
    let data = dir.join("data");
    std::fs::create_dir_all(&data).expect("data root");
    let host_env = crate::host::HostEnv::at_root(&data);
    let mut host = crate::host::CoreHost::headless(host_env.clone());

    // ① 派一次**必然早退**的导入：包文件不存在 ⇒ 探测当场失败，根本不进管线
    host.dispatch(AppCommand::Pack(Box::new(PackCommand::Import(Box::new(
        ImportRequestView {
            pack: dir.join("missing.mrpack"),
            instance: None,
            instance_name: Some("Guess".to_string()),
            decisions: ConflictDecisionsView::default(),
        },
    )))));
    let events = pump_until(&mut host, |all| {
        pack_events(all)
            .iter()
            .any(|event| matches!(event, PackEvent::Probe(_)))
    });
    assert!(
        pack_events(&events)
            .iter()
            .any(|event| matches!(event, PackEvent::Probe(_))),
        "坏包必须给出探测诊断（而不是静默）；实际收到 {events:?}"
    );
    assert_eq!(
        super::super::in_flight(&host_env),
        0,
        "早退之后「在跑」计数必须归零（RAII guard 负责，不靠手工 finished）"
    );

    // ② 此后下载页的「取消安装」必须照常发 `InstallCancelled`，且**不能**冒出 pack 的取消
    host.dispatch(AppCommand::CancelInstall);
    let events = pump(&mut host);
    assert!(
        events
            .iter()
            .any(|event| matches!(event, AppEvent::Core(CoreEvent::InstallCancelled))),
        "没有导入在跑时，取消安装必须照常给回执（否则用户点了取消毫无反应）"
    );
    assert!(
        !pack_events(&events)
            .iter()
            .any(|event| matches!(event, PackEvent::Cancelled)),
        "此刻没有导入在跑，不该给内容库发「导入已取消」"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
