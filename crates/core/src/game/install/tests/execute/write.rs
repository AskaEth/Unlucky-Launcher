//! 落盘与结果判定：预取元数据（资源索引）直接写盘且不联网、失败分类的优先级。

use std::path::PathBuf;

use crate::download::{DownloadError, DownloadErrorKind};
use crate::game::install::assets::{AssetIndex, AssetObject};
use crate::game::install::execute::{describe, execute, FileOutcome, FileStatus};
use crate::game::install::plan::FileRole;
use crate::game::layout::GameLayout;
use crate::game::manifest::VersionJson;

use super::{engine, plan_for, sha1_of, temp_root};

#[tokio::test]
async fn prefetched_metadata_is_written_without_network() {
    let root = temp_root("prefetch");
    let layout = GameLayout::new(&root);
    let hash = "0f9d6b1c0d5f4e3b2a1908070605040302010f0e";
    // 规划期"已经下载到内存"的资源索引字节（sha1 必须与清单声明一致，否则跳过判定不成立）。
    let index_bytes = br#"{"objects":{}}"#.to_vec();
    let index_sha1 = sha1_of(&index_bytes);
    let resolved = VersionJson::from_json_str(&format!(
        r#"{{"id": "1.20.1", "assetIndex": {{"id": "17", "sha1": "{index_sha1}", "size": {}, "url": "https://piston-meta.mojang.com/v1/packages/{index_sha1}/17.json"}}}}"#,
        index_bytes.len()
    ))
    .expect("清单应可解析");
    let mut index = AssetIndex::default();
    index.objects.insert(
        "minecraft/lang/zh_cn.json".to_string(),
        AssetObject {
            hash: hash.to_string(),
            size: 3,
        },
    );

    let mut plan = plan_for(&layout, &resolved, Some(&index));

    let index_dest = layout.asset_index("17");
    plan.prefetch(index_dest.clone(), index_bytes.clone());

    // 只跑索引这一个文件：把资源对象从计划里摘掉，避免真发网络请求。
    plan.files.retain(|file| file.role != FileRole::Asset);
    let engine = engine(&root);
    let report = execute(&engine, &plan, 2, None).await.expect("执行应成功");

    assert!(report.is_complete(), "不该有失败：{:?}", report.failures(3));
    assert_eq!(report.downloaded(), 1);
    assert_eq!(
        std::fs::read(&index_dest).expect("索引应已写盘"),
        index_bytes
    );
    let outcome = report
        .files
        .iter()
        .find(|file| file.dest == index_dest)
        .expect("应有索引结果");
    assert_eq!(outcome.source.as_deref(), Some("metadata"));

    // 重跑：索引已在盘上且 sha1 一致 → 跳过，不重写、不算"下载"。
    let again = execute(&engine, &plan, 2, None).await.expect("第二次");
    assert_eq!(again.downloaded(), 0, "重装不该再写索引");
    assert_eq!(again.skipped(), 1);
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn failure_kind_prefers_integrity() {
    let failed = |kind: DownloadErrorKind| FileOutcome {
        role: FileRole::Asset,
        name: "x".to_string(),
        dest: PathBuf::from("/x"),
        status: FileStatus::Failed,
        bytes: 0,
        source: None,
        failure: Some(crate::game::install::FileFailure {
            kind,
            message: "boom".to_string(),
        }),
    };
    let report = crate::game::install::InstallReport {
        manifest: None,
        files: vec![
            failed(DownloadErrorKind::AllSourcesFailed),
            failed(DownloadErrorKind::Integrity),
        ],
        version_json: None,
        warnings: Vec::new(),
    };
    assert_eq!(report.failed(), 2);
    assert!(!report.is_complete());
    assert_eq!(report.failure_kind(), Some(DownloadErrorKind::Integrity));
    assert_eq!(report.failures(1).len(), 1);
}

/// `AllSourcesFailed` 只是外层的汇总：报告必须收叶子成因，否则 `{details}` 会画成
/// 用户无法行动的 `all_sources_failed`。
#[test]
fn describe_uses_the_leaf_cause_for_all_sources_failed() {
    let mut error = DownloadError::new(DownloadErrorKind::AllSourcesFailed, "所有候选源都失败");
    error.leaf = Some(DownloadErrorKind::Timeout);
    let timeout = describe(&error);
    assert_eq!(timeout.kind, DownloadErrorKind::Timeout);
    assert_eq!(timeout.message, "所有候选源都失败");

    let report = report_with(timeout);
    assert_eq!(
        report.failure_kind(),
        Some(DownloadErrorKind::Timeout),
        "报告的大类也随叶子成因走"
    );

    error.leaf = Some(DownloadErrorKind::Integrity);
    let integrity = describe(&error);
    assert_eq!(integrity.kind, DownloadErrorKind::Integrity);
    assert_eq!(
        report_with(integrity).failure_kind(),
        Some(DownloadErrorKind::Integrity),
        "取叶子成因后，failure_kind 的 Integrity 优先才认得出镜像给错内容"
    );
}

fn report_with(failure: crate::game::install::FileFailure) -> crate::game::install::InstallReport {
    crate::game::install::InstallReport {
        files: vec![FileOutcome {
            role: FileRole::Asset,
            name: "x".to_string(),
            dest: PathBuf::from("/x"),
            status: FileStatus::Failed,
            bytes: 0,
            source: None,
            failure: Some(failure),
        }],
        version_json: None,
        manifest: None,
        warnings: Vec::new(),
    }
}
