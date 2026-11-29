//! 跳过判定：`current_bytes` 的三级（sha1 → size → 存在即信）与重复安装的幂等。

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use crate::download::ResourceKind;
use crate::game::install::execute::{current_bytes, execute, FileOutcome};
use crate::game::install::plan::{FileRole, PlanFile};
use crate::game::layout::GameLayout;
use crate::game::manifest::VersionJson;

use super::{engine, plan_with_existing_jar, sha1_of, temp_root, write_file};

#[test]
fn current_bytes_matches_by_sha1_then_size_then_existence() {
    let root = temp_root("current");
    let payload = b"client jar payload";
    let dest: PathBuf = root.join("versions/1.20.1/1.20.1.jar");
    write_file(&dest, payload);

    let with_sha1 = PlanFile {
        role: FileRole::ClientJar,
        name: "1.20.1".to_string(),
        url: "https://example.invalid/x.jar".to_string(),
        sha1: Some(sha1_of(payload)),
        size: Some(payload.len() as u64),
        dest: dest.clone(),
        resource: ResourceKind::ClientJar,
    };
    assert_eq!(current_bytes(&with_sha1), Some(payload.len() as u64));

    let wrong_sha1 = PlanFile {
        sha1: Some("0".repeat(40)),
        ..with_sha1.clone()
    };
    assert_eq!(current_bytes(&wrong_sha1), None, "sha1 不符必须重下");

    let size_only = PlanFile {
        sha1: None,
        size: Some(payload.len() as u64),
        ..with_sha1.clone()
    };
    assert_eq!(current_bytes(&size_only), Some(payload.len() as u64));

    let size_mismatch = PlanFile {
        sha1: None,
        size: Some(1),
        ..with_sha1.clone()
    };
    assert_eq!(current_bytes(&size_mismatch), None);

    let bare = PlanFile {
        sha1: None,
        size: None,
        ..with_sha1.clone()
    };
    assert_eq!(current_bytes(&bare), Some(payload.len() as u64), "存在即信");

    let missing = PlanFile {
        dest: root.join("nope.jar"),
        ..with_sha1
    };
    assert_eq!(current_bytes(&missing), None);
    std::fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn skips_existing_files_and_writes_version_json() {
    let root = temp_root("skip");
    let (plan, payload) = plan_with_existing_jar(&root);
    let engine = engine(&root);
    let calls = Arc::new(AtomicUsize::new(0));
    let sink_calls = Arc::clone(&calls);

    let report = execute(
        &engine,
        &plan,
        4,
        Some(Arc::new(move |_outcome: &FileOutcome| {
            sink_calls.fetch_add(1, Ordering::Relaxed);
        })),
    )
    .await
    .expect("执行应成功");

    assert!(report.is_complete());
    assert_eq!(report.downloaded(), 0, "已存在且校验通过的文件不该重下");
    assert_eq!(report.skipped(), 1);
    assert_eq!(report.bytes(), 0);
    assert_eq!(calls.load(Ordering::Relaxed), 1, "每个文件回调一次");

    // 版本清单必须落盘且能被重新解析。
    let version_json = report.version_json.clone().expect("全量成功应写版本清单");
    let text = std::fs::read_to_string(&version_json).expect("版本清单应已写盘");
    let written = VersionJson::from_json_str(&text).expect("写出的清单应可解析");
    assert_eq!(written.id.as_deref(), Some("1.20.1"));
    assert_eq!(
        written.main_class.as_deref(),
        Some("net.minecraft.client.main.Main")
    );

    // 盘上内容没被改动（跳过 = 不动文件）。
    assert_eq!(
        std::fs::read(GameLayout::new(&root).version_jar("1.20.1")).expect("读 jar"),
        payload
    );
    std::fs::remove_dir_all(&root).ok();
}

#[tokio::test]
async fn reinstalling_twice_is_idempotent() {
    let root = temp_root("idempotent");
    let (plan, _) = plan_with_existing_jar(&root);
    let engine = engine(&root);
    let first = execute(&engine, &plan, 2, None).await.expect("第一次");
    let second = execute(&engine, &plan, 2, None).await.expect("第二次");

    assert!(first.is_complete() && second.is_complete());
    assert_eq!(second.downloaded(), 0);
    assert_eq!(second.skipped(), second.files.len());
    std::fs::remove_dir_all(&root).ok();
}
