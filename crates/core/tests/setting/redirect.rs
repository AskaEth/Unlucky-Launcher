//! `redirect.json`：写/读/跟随/成环/损坏/版本更高。

use std::path::PathBuf;

use unlucky_core::platform::data_dir::DataMode;
use unlucky_core::platform::error::PlatformError;
use unlucky_core::platform::redirect::{
    follow, read, redirect_path, remove, write, RedirectPointer, REDIRECT_SCHEMA_VERSION,
};

use crate::common::TempDir;

fn pointer(target: &str) -> RedirectPointer {
    RedirectPointer {
        schema_version: REDIRECT_SCHEMA_VERSION,
        mode: DataMode::Standard,
        launcher_home: PathBuf::from(target),
        game_home: PathBuf::from(target).join(".minecraft"),
        migrated_at_ms: 1_700_000_000_000,
    }
}

#[test]
fn round_trips_pointer_file() {
    let temp = TempDir::new("redirect");
    let origin = temp.child(".ULL");
    assert_eq!(read(&origin).expect("读空目录"), None);

    let written = write(&origin, &pointer("/elsewhere/.ULL")).expect("写指针");
    assert_eq!(written, redirect_path(&origin));
    assert!(origin.join("redirect.json").is_file());

    let loaded = read(&origin).expect("读指针").expect("有指针");
    assert_eq!(loaded, pointer("/elsewhere/.ULL"));
    assert!(remove(&origin).expect("删指针"));
    assert!(!remove(&origin).expect("再删一次"));
}

#[test]
fn follows_chain_to_final_target() {
    let temp = TempDir::new("redirect-chain");
    let first = temp.child("a");
    let second = temp.child("b");
    let third = temp.child("c");
    // M613：终点必须是一个已存在的目录——指针只会在「数据已经搬过去」之后写出来。
    std::fs::create_dir_all(&third).expect("建终点目录");

    write(&first, &pointer(&second.to_string_lossy())).expect("写 a");
    write(&second, &pointer(&third.to_string_lossy())).expect("写 b");

    let followed = follow(&first, 8).expect("跟随").expect("有指针");
    assert_eq!(followed.hops, 2);
    assert_eq!(followed.pointer.launcher_home, third);
}

#[test]
fn detects_redirect_cycle() {
    let temp = TempDir::new("redirect-cycle");
    let first = temp.child("a");
    let second = temp.child("b");
    write(&first, &pointer(&second.to_string_lossy())).expect("写 a");
    write(&second, &pointer(&first.to_string_lossy())).expect("写 b");

    let err = follow(&first, 8).expect_err("应当成环报错");
    assert!(matches!(err, PlatformError::RedirectCycle { .. }), "{err}");
}

/// **SET-02 · 目标根不在**：跟到它之前就报错，绝不在错盘长新根。
///
/// 抓得住：`launcher_home` 指向不存在的目录（**盘符被另一个盘占**与**目录被删**在这一层是同一种
/// 形状：路径不存在）时 `RedirectTargetUnusable`；`from` 是**有指针的那一格**（链中间那一跳也
/// 一样）、`target` 是缺失的目标；跟随失败后目标与它的父目录都不会被建出来。
/// 抓不住：目标存在但不可写（下一条用例专门钉这个边界）；也不判指针里的 `game_home` 在不在
/// （它由调用方 `ensure()` 建，跟 `redirect` 的语义无关）。
#[test]
fn missing_target_is_rejected_before_any_new_root_can_grow() {
    let temp = TempDir::new("redirect-missing-target");
    let origin = temp.child("a");
    let target = temp.child("gone").join(".ULL");

    write(&origin, &pointer(&target.to_string_lossy())).expect("写指针");
    let err = follow(&origin, 8).expect_err("目标不在必须拒");
    match &err {
        PlatformError::RedirectTargetUnusable { from, target: got } => {
            assert_eq!(from, &origin);
            assert_eq!(got, &target);
        }
        other => panic!("应是 RedirectTargetUnusable，实得 {other:?}"),
    }
    assert!(err.to_string().contains("拒绝跟随"), "{err}");
    assert!(!target.exists(), "跟随失败后不许建目标根");
    assert!(!target.parent().expect("父目录").exists(), "父目录也不许建");

    // 链的中间那一跳：`from` 报的是**有指针的那一格**（second），不是起始目录。
    let second = temp.child("b");
    let lost = temp.child("lost").join(".ULL");
    write(&second, &pointer(&lost.to_string_lossy())).expect("写 b");
    write(&origin, &pointer(&second.to_string_lossy())).expect("写 a");
    match follow(&origin, 8).expect_err("链尾目标不在也要拒") {
        PlatformError::RedirectTargetUnusable { from, target } => {
            assert_eq!(from, second, "from 是链上最后有指针的那一格");
            assert_eq!(target, lost);
        }
        other => panic!("应是 RedirectTargetUnusable，实得 {other:?}"),
    }
}

/// **目标存在但不是目录**（同名文件挡路）：同样拒。
///
/// 抓得住：`launcher_home` 那一格是个普通文件时 `RedirectTargetUnusable`——只判 `exists()` 会放
/// 它过去，而后续 `create_dir_all` 在其下必然失败（报的是 `Io`，离病灶隔了一层）。
/// 抓不住：目录存在但只读（下一条）。
#[test]
fn target_that_is_a_file_is_rejected() {
    let temp = TempDir::new("redirect-file-target");
    let origin = temp.child("a");
    let target = temp.child("b");
    std::fs::write(&target, b"not a directory").expect("放一个同名文件");

    write(&origin, &pointer(&target.to_string_lossy())).expect("写指针");
    let err = follow(&origin, 8).expect_err("目标不是目录必须拒");
    assert!(
        matches!(err, PlatformError::RedirectTargetUnusable { .. }),
        "{err}"
    );
}

/// **目标存在但不可写**：本层**不判**，跟随照常返回——边界就在这里。
///
/// 抓得住：只读目录不会被这条防线**误报**（它只答「目标在不在、是不是目录」，不试写；试写探针在
/// 解析阶段有副作用，还会被重定向/杀软干扰）。
/// 抓不住：真的写不进去。那一层留给后续 `ensure()` 的 `PlatformError::Io`——Windows 的只读属性
/// 不拦建子目录、Unix 的 chmod 才拦，两平台形状不同，所以这里刻意不判。
#[test]
fn unwritable_target_dir_is_not_this_layers_business() {
    let temp = TempDir::new("redirect-readonly-target");
    let origin = temp.child("a");
    let target = temp.child("b");
    std::fs::create_dir_all(&target).expect("建目标目录");
    // 可移植的「只读」：Windows 落成只读属性，Unix 清掉写位。原文权限留着恢复用
    // （`set_readonly(false)` 在 Unix 上是「人人可写」，clippy 也拦）。
    let original = std::fs::metadata(&target).expect("元数据").permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    std::fs::set_permissions(&target, readonly).expect("标记只读");

    write(&origin, &pointer(&target.to_string_lossy())).expect("写指针");
    let followed = follow(&origin, 8)
        .expect("只读目录不是本层判的")
        .expect("有指针");

    // 先恢复再断言：只读标记不该影响 `TempDir` 的清理。
    std::fs::set_permissions(&target, original).expect("恢复原权限");
    assert_eq!(followed.pointer.launcher_home, target);
}

#[test]
fn rejects_corrupt_and_newer_pointer() {
    let temp = TempDir::new("redirect-corrupt");
    let dir = temp.child(".ULL");
    std::fs::create_dir_all(&dir).expect("建目录");
    std::fs::write(dir.join("redirect.json"), b"{not json").expect("写坏文件");
    assert!(matches!(
        read(&dir).expect_err("坏文件应报错"),
        PlatformError::RedirectCorrupt { .. }
    ));

    let mut newer = pointer("/newer/.ULL");
    newer.schema_version = REDIRECT_SCHEMA_VERSION + 1;
    std::fs::write(
        dir.join("redirect.json"),
        serde_json::to_vec(&newer).expect("序列化"),
    )
    .expect("写文件");
    assert!(matches!(
        read(&dir).expect_err("新版本指针应报错"),
        PlatformError::RedirectCorrupt { .. }
    ));
}
