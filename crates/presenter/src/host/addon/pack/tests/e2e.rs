//! 从 `tests.rs` 分出的「真管线端到端」（判据写在用例自己的注释里）。

use super::harness::{temp_dir, write};

use crate::dto::ConflictDecisionsView;

#[test]
fn a_real_pack_runs_through_the_pipeline_end_to_end() {
    // 真管线端到端：造一个 MultiMC 实例目录当「包」（目录形态不需要 zip 写入器），
    // 走 `import::run` 的**真**路径，看事件流里有没有「进度 + 结果」、文件有没有落地。
    // **这里刻意不声明加载器**（M311：第六跳要联网，GUI 用例不依赖网络；那条判据在 `tests/loader.rs`）。
    let dir = temp_dir("import-e2e");
    let source = dir.join("Better MC");
    write(
        &source.join("mmc-pack.json"),
        br#"{"formatVersion": 1, "components": [
            {"uid": "net.minecraft", "version": "1.20.1"}]}"#,
    );
    write(&source.join(".minecraft/mods/sodium.jar"), &[0x11; 1024]);
    write(&source.join(".minecraft/config/options.txt"), b"fov=90\n");

    let data = dir.join("data");
    std::fs::create_dir_all(&data).expect("data root");
    let env = crate::host::HostEnv::at_root(&data);

    let (tx, rx) = crate::host::job::channel();
    let request = crate::dto::ImportRequestView {
        pack: source,
        instance: None,
        instance_name: Some("Imported Pack".to_string()),
        decisions: ConflictDecisionsView::default(),
    };
    super::super::import::run(
        &env,
        &tx,
        &request,
        7,
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    drop(tx);

    let mut progress = 0usize;
    let mut report = None;
    for task in rx.iter() {
        match task {
            crate::host::job::HostTask::Pack { event, epoch } => {
                assert_eq!(epoch, 7, "代次必须原样带回（取消判定靠它）");
                match *event {
                    crate::dto::PackEvent::Progress(Some(_)) => progress += 1,
                    crate::dto::PackEvent::Report(view) => report = Some(*view),
                    other => panic!("意料之外的事件：{other:?}"),
                }
            }
            other => panic!("意料之外的任务：{other:?}"),
        }
    }

    assert!(progress > 0, "至少要有一条进度事件");
    let report = report.expect("必须有结果事件");
    assert_ne!(
        report.status,
        crate::dto::ImportStatusView::Failed,
        "正常包不该失败：{:?}",
        report.error
    );
    assert_eq!(
        report.format,
        Some(crate::dto::PackFormatView::Multimc),
        "应当认成 MultiMC 格式"
    );
    assert!(
        report.written() > 0,
        "报告里要至少有写盘的文件：{:?}",
        report.files
    );
    // 落盘位置以**报告里的 target** 为准（那是 host 真算出来的目录，界面显示的也是它）
    let landed = &report.target;
    assert!(
        landed.join("mods/sodium.jar").is_file(),
        "文件没有落到实例目录：{}",
        landed.display()
    );

    let _ = std::fs::remove_dir_all(&dir);
}
