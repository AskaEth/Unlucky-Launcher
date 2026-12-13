//! 失败与回滚的用例（M490）：造不可写的目标、分区中途失败（P1-1）、回滚失败升级、被拒。
//!
//! 从 `copy/tests.rs` 拆出来的（r1 复审后加了两条 P1-1 用例，那个文件会越过 400 行硬线）。
//! 每一条都只用临时树，且判据都落在**盘上的字节**上，不看返回值自证。

use std::path::PathBuf;

use super::super::super::super::error::PlatformError;
use super::super::super::super::layout::LauncherLayout;
use super::super::{plan as check, seam, DirMigrationOptions};
use super::*;

use super::fixture::{real_counts, resolved, seed, snapshot, Temp};

/// **用例③：失败（人为造不可写的目标）⇒ 回滚，新根不半残、旧根不动**。
///
/// 造法：目标根本身是一个**普通文件**——`plan` 的非空检查看不出来（不是目录 ⇒ 视为「可以建」），
/// 而第一个分区 `create_dir_all` 一定失败。这条正是「计划过了、执行炸了」那一档。
#[test]
fn a_failed_copy_rolls_back_and_keeps_the_old_root() {
    let temp = Temp::new("copy-rollback");
    let old = temp.child("old/.ULL");
    let new = temp.child("new/.ULL");
    seed(&old);
    let before = snapshot(&old);
    std::fs::create_dir_all(temp.child("new")).expect("建 new 父目录");
    std::fs::write(&new, b"not a directory").expect("目标根占成文件");

    let outcome = super::execute(
        &resolved(&old),
        &resolved(&new),
        &DirMigrationOptions::default(),
        7,
    );
    let CopyOutcome::RolledBack {
        files,
        bytes,
        cause,
    } = outcome
    else {
        panic!("应当失败并回滚：{outcome:?}");
    };
    assert_eq!((files, bytes), (0, 0), "第一个分区就没搬成，没有副本可撤");
    assert!(!cause.is_empty(), "失败原因要留下来（进日志）");
    assert_eq!(
        before,
        snapshot(&old),
        "失败后旧根必须一字未动（这是本 mission 的核心约束）"
    );
    assert_eq!(
        std::fs::read(&new).expect("目标文件还在"),
        b"not a directory",
        "回滚不许把用户的东西删了"
    );
    assert!(
        redirect::read(&old).expect("读指针").is_none(),
        "失败不该留 redirect.json"
    );
}

/// 回滚撤掉的**只**是这次新建的分区：目标根里别的东西（这里放一个哨兵文件）不许动，旧根不动。
///
/// 这条走的是回滚原语本身：造出「搬完 config、搬 data 时目标已有同名目录」的中间态，
/// 再看 `rollback` 是不是精确撤到「什么都没发生」。
#[test]
fn rollback_removes_only_what_this_run_created() {
    let temp = Temp::new("copy-rollback-unit");
    let old = temp.child("old/.ULL");
    let new = temp.child("new/.ULL");
    seed(&old);
    let layout = LauncherLayout::new(old.clone());
    std::fs::create_dir_all(&new).expect("建目标根");
    std::fs::write(new.join("sentinel"), b"keep me").expect("目标根里放哨兵");

    let mut created: Vec<PathBuf> = Vec::new();
    let mut files = 0;
    let mut bytes = 0;
    let mut skipped = 0;
    copy_step(
        &layout.config(),
        &new.join("config"),
        &mut created,
        &mut files,
        &mut bytes,
        &mut skipped,
    )
    .expect("复制 config");
    assert_eq!(created, vec![new.join("config")], "建之前就要登记");
    assert!(files > 0, "config 里确实有文件");

    // 第二个分区：目标侧先占成普通文件 ⇒ `copy_step` 拒绝（绝不合并），且**不登记**
    std::fs::write(new.join("data"), b"obstruction").expect("造障碍");
    let refused = copy_step(
        &layout.data(),
        &new.join("data"),
        &mut created,
        &mut files,
        &mut bytes,
        &mut skipped,
    )
    .expect_err("目标已存在要拒绝");
    assert!(
        matches!(refused, PlatformError::MigrationRefused { .. }),
        "{refused}"
    );
    assert_eq!(
        created.len(),
        1,
        "被拒的目标不是我们写的，绝不许进撤销清单：{created:?}"
    );

    let outcome = rollback(&created, files, bytes, refused);
    let CopyOutcome::RolledBack {
        files: kept_files, ..
    } = outcome
    else {
        panic!("回滚应当成功：{outcome:?}");
    };
    assert_eq!(kept_files, files, "回滚要报出「撤掉了多少」");

    assert!(!new.join("config").exists(), "本次复制的副本要撤掉");
    assert_eq!(
        std::fs::read(new.join("sentinel")).expect("哨兵还在"),
        b"keep me",
        "回滚不许碰目标根里别人的东西"
    );
    assert_eq!(
        std::fs::read(new.join("data")).expect("障碍文件还在"),
        b"obstruction"
    );
    assert!(
        layout.launcher_config().is_file(),
        "旧根里的 config 一直在原处"
    );
}

/// **P1-1（r1 复审复现的那条）：分区**中途**失败，回滚后新根必须是干净的**。
///
/// 造法走测试缝（`seam`）：让第 3 个文件复制时失败。那一刻 `data/` 的目标目录**已经建出来、
/// 里面躺着 1 个文件**——上一版把它漏在撤销清单外，于是「回滚成功」却在新根留下残骸，而
/// `plan()` 的「目标非空则拒绝」会让用户**永久重试失败**。
///
/// 断言三件事（复审点名）：①回滚后新根为空或不存在；②`files` 等于真实撤掉数；③旧根逐字节未变。
#[test]
fn a_failure_inside_a_partition_leaves_the_new_root_clean() {
    let temp = Temp::new("copy-midway");
    let old = temp.child("old/.ULL");
    let new = temp.child("new/.ULL");
    seed(&old);
    // 再造一个文件：旧根共 5 个文件（config 1 / data 2 / logs 1 / cache 1），第 3 个复制时炸。
    std::fs::write(
        LauncherLayout::new(old.clone()).data().join("zz-extra.dat"),
        b"x",
    )
    .expect("第二个 data 文件");
    let before = snapshot(&old);
    let (seeded_files, _) = real_counts(&old);
    assert_eq!(seeded_files, 5);

    seam::arm(2);
    let outcome = super::execute(
        &resolved(&old),
        &resolved(&new),
        &DirMigrationOptions::default(),
        11,
    );
    seam::disarm();

    let CopyOutcome::RolledBack { files, .. } = outcome else {
        panic!("应当在 data/ 里失败并回滚：{outcome:?}");
    };
    // ① 新根干净：残骸一个都不许剩（这是 P1-1 的核心）
    let (new_files, new_bytes) = real_counts(&new);
    assert_eq!(
        (new_files, new_bytes),
        (0, 0),
        "回滚后新根里还有东西：{}",
        new.display()
    );
    assert!(!new.join("data").exists(), "失败分区的目标目录必须被撤掉");
    assert!(!new.join("config").exists(), "先成功的分区也要撤掉");
    // ② files = 真实撤掉数（成功复制的 2 个；写了一半的随目录删，不计入）
    assert_eq!(files, 2, "撤掉的正好是复制成功的 2 个");
    // ③ 旧根逐字节未变
    assert_eq!(before, snapshot(&old), "旧根必须一字未动");
    assert!(
        !LauncherLayout::new(old.clone()).redirect_path().exists(),
        "失败不该留指针"
    );
}

/// 回滚之后**重试必须还能走**（P1-1 的第 2 个后果：用户被永久卡死）。
///
/// 上一版留下残骸 ⇒ `plan()` 的「目标非空则拒绝」让第二次尝试必败，而界面只说「再检查一次」。
#[test]
fn a_rolled_back_run_can_be_retried() {
    let temp = Temp::new("copy-retry");
    let old = temp.child("old/.ULL");
    let new = temp.child("new/.ULL");
    seed(&old);

    seam::arm(1);
    let first = super::execute(
        &resolved(&old),
        &resolved(&new),
        &DirMigrationOptions::default(),
        12,
    );
    seam::disarm();
    assert!(matches!(first, CopyOutcome::RolledBack { .. }), "{first:?}");

    // 重试：计划能出（目标干净），执行能成。
    super::summary(
        &resolved(&old),
        &resolved(&new),
        &DirMigrationOptions::default(),
    )
    .expect("回滚后目标必须是干净的，计划要能出");
    let second = super::execute(
        &resolved(&old),
        &resolved(&new),
        &DirMigrationOptions::default(),
        13,
    );
    let CopyOutcome::Done(receipt) = second else {
        panic!("重试应当成功：{second:?}");
    };
    let moved = LauncherLayout::new(new.clone());
    assert!(moved.launcher_config().is_file());
    assert_eq!(receipt.files, real_counts(&old).0 - 1, "旧根 = 原件 + 指针");
}

/// 回滚也失败 ⇒ [`CopyOutcome::Stuck`]（要人工介入，不许当成普通失败吞掉）。
#[test]
fn a_failing_rollback_is_reported_as_stuck() {
    let temp = Temp::new("copy-stuck");
    let occupied = temp.child("occupied");
    std::fs::write(&occupied, b"a file, not a directory").expect("占成文件");
    let outcome = rollback(
        &[occupied],
        3,
        64,
        PlatformError::MigrationRefused {
            reason: "先失败".to_string(),
        },
    );
    let CopyOutcome::Stuck {
        files,
        bytes,
        cause,
    } = outcome
    else {
        panic!("回滚失败要报 Stuck：{outcome:?}");
    };
    assert_eq!((files, bytes), (3, 64));
    assert!(cause.contains("回滚"), "原因里要写清回滚也失败了：{cause}");
}

/// 计划复核被拒 ⇒ [`CopyOutcome::Refused`]（一个字节都没动）。
#[test]
fn a_dirty_target_is_refused_without_touching_anything() {
    let temp = Temp::new("copy-refused");
    let old = temp.child("old/.ULL");
    let new = temp.child("new/.ULL");
    seed(&old);
    std::fs::create_dir_all(&new).expect("建目标根");
    std::fs::write(new.join("something"), b"x").expect("占位");

    let outcome = super::execute(
        &resolved(&old),
        &resolved(&new),
        &DirMigrationOptions::default(),
        1,
    );
    let CopyOutcome::Refused { reason } = outcome else {
        panic!("目标非空要拒绝：{outcome:?}");
    };
    assert!(reason.contains("已有数据"), "{reason}");
    assert!(!new.join("config").exists());
}

/// 源与目标互相包含：拒绝（复制式会把目标卷进源，越复制越深）。
#[test]
fn nested_roots_are_refused() {
    let temp = Temp::new("copy-nested");
    let old = temp.child("old/.ULL");
    seed(&old);
    let inside = old.join("backup/.ULL");
    let err = check(
        &resolved(&old),
        &resolved(&inside),
        &DirMigrationOptions::default(),
    )
    .expect_err("目标在源里面要拒绝");
    assert!(err.to_string().contains("互相包含"), "{err}");
}
