//! 复制式迁移的用例（M490）：计划只读、复制不删旧根、失败真回滚、数字与真实文件对得上。
//!
//! 用例只在临时树里跑，不碰本机任何真实数据目录。

use super::super::super::layout::{LauncherLayout, Partition};
use super::super::super::{receipt, redirect};
use super::super::DirMigrationOptions;
use super::*;

#[path = "tests/failures.rs"]
mod failures;
#[path = "tests/fixture.rs"]
mod fixture;

use fixture::{real_counts, resolved, seed, snapshot, Temp};

/// **用例①：计划阶段不写任何字节**（也不建目录），且数字与真实文件数对得上。
#[test]
fn summary_reads_the_tree_without_writing_anything() {
    let temp = Temp::new("copy-summary");
    let old = temp.child("old/.ULL");
    let new = temp.child("new/.ULL");
    seed(&old);
    let before_old = snapshot(&old);

    let summary = super::summary(
        &resolved(&old),
        &resolved(&new),
        &DirMigrationOptions::default(),
    )
    .expect("计划");

    assert_eq!(
        before_old,
        snapshot(&old),
        "计划阶段改了旧根（一个字节都不许写）"
    );
    assert!(!new.exists(), "计划阶段不许建目标目录");
    let (files, bytes) = real_counts(&old);
    assert_eq!(
        (summary.files, summary.bytes),
        (files, bytes),
        "摘要数字要等于真实文件数"
    );
    assert_eq!(summary.skipped, 0, "这棵树里没有符号链接");
    assert_eq!(
        summary.partitions,
        vec![
            Partition::Config,
            Partition::Data,
            Partition::Logs,
            Partition::Cache
        ],
        "复制顺序：配置最先、缓存最后"
    );
}

/// **用例②：成功后新根有数据、旧根仍在**（原件一个不删），收据 + 指针都写了。
#[test]
fn execute_copies_and_leaves_the_old_root_untouched() {
    let temp = Temp::new("copy-done");
    let old = temp.child("old/.ULL");
    let new = temp.child("new/.ULL");
    seed(&old);
    let before_old = snapshot(&old);
    let (files, bytes) = real_counts(&old);

    let outcome = super::execute(
        &resolved(&old),
        &resolved(&new),
        &DirMigrationOptions::default(),
        1_700_000_000_000,
    );
    let CopyOutcome::Done(receipt_data) = outcome else {
        panic!("应当成功：{outcome:?}");
    };

    // ① 新根有数据
    let moved = LauncherLayout::new(new.clone());
    assert!(moved.launcher_config().is_file(), "配置要复制过去");
    assert!(moved.auth_data().join("t.json").is_file());
    assert!(moved.logs().join("launcher.log").is_file());
    assert!(moved.sha1_cache("ab").join("hash").is_file());

    // ② 旧根仍在（逐条：路径在、字节一模一样）
    let after_old = snapshot(&old);
    for (path, content) in &before_old {
        assert_eq!(
            std::fs::read(path).ok().as_ref(),
            Some(content),
            "旧根里的 {} 被动了",
            path.display()
        );
    }
    assert!(
        after_old.iter().all(|(path, _)| path.starts_with(&old)),
        "旧根里只该多出 redirect.json"
    );
    assert_eq!(
        after_old.len(),
        before_old.len() + 1,
        "旧根只该多出 redirect.json 一个文件（原件一个都不能少）"
    );
    assert!(
        LauncherLayout::new(old.clone()).launcher_config().is_file(),
        "旧根的启动器配置必须还在（绝不删旧数据）"
    );

    // ③ 收据里的数字与真实文件数对得上
    assert_eq!((receipt_data.files, receipt_data.bytes), (files, bytes));
    assert_eq!(
        receipt_data.partitions,
        vec![
            Partition::Config,
            Partition::Data,
            Partition::Logs,
            Partition::Cache
        ]
    );

    // ④ 收据与旧根指针都落了盘，且指向这次的两棵树
    let stored = receipt::read(&receipt_data.receipt_path)
        .expect("读收据")
        .expect("有收据");
    assert_eq!(stored.source, old);
    assert_eq!(stored.target, new);
    assert_eq!(stored.applied_at_ms, 1_700_000_000_000);
    let pointer = redirect::read(&old).expect("读指针").expect("旧根要留指针");
    assert_eq!(pointer.launcher_home, new);
    assert_eq!(
        receipt_data.pointer_path,
        LauncherLayout::new(old.clone()).redirect_path()
    );
}
