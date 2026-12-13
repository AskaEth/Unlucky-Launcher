//! M613 的两条数据根防线：相对路径 / 两个根相等或嵌套 / `redirect.json` 目标根不在。
//!
//! 每条用例都写明「抓得住什么 / 抓不住什么」：防线只守它真正判得了的形状，边界要摆在明面上。

use std::path::{Path, PathBuf};

use unlucky_core::platform::data_dir::{DataDirRequest, DataMode, Resolver};
use unlucky_core::platform::error::{PlatformError, RootOverlap};
use unlucky_core::platform::paths::{MapEnv, Platform};
use unlucky_core::platform::redirect::{self, RedirectPointer, REDIRECT_SCHEMA_VERSION};

use crate::common::TempDir;

/// **SET-01 · 相对路径**：两个高级覆盖键与 `custom_root` 走同一套判定。
///
/// 抓得住：`core.launcher_home` / `core.game_home` 写成相对路径时 `InvalidDataRoot`，`key` 点名
/// 是哪个键、`root` 是原值、文案里键名与原因都在。旧实现 `unwrap_or` 直接吃下去 ⇒ 数据根跟着
/// 当前工作目录漂，用户看到的是「配置全丢」，而且一句日志都没有。
/// 抓不住：绝对路径但目录还不存在（合法：首次运行 / 新盘）；也抓不住「路径存在但是个文件」
/// （那要等后续 `ensure()` 的 `Io`）。
#[test]
fn relative_override_keys_are_rejected_by_name() {
    let env = MapEnv::new();
    let resolver = Resolver::with_env(Platform::Windows, Some(PathBuf::from("/games/ULL")), &env);

    let cases = [
        (
            DataDirRequest {
                launcher_home: Some(PathBuf::from("config/ULL")),
                ..DataDirRequest::default()
            },
            "core.launcher_home",
            "config/ULL",
        ),
        (
            DataDirRequest {
                game_home: Some(PathBuf::from("../mc")),
                ..DataDirRequest::default()
            },
            "core.game_home",
            "../mc",
        ),
    ];

    for (request, key, value) in cases {
        let err = resolver.resolve(&request).expect_err("相对路径必须拒");
        match &err {
            PlatformError::InvalidDataRoot { key: got_key, root } => {
                assert_eq!(*got_key, key, "要点名是哪个键");
                assert_eq!(root, Path::new(value), "要带原值");
            }
            other => panic!("{key} 相对路径应是 InvalidDataRoot，实得 {other:?}"),
        }
        let text = err.to_string();
        assert!(text.contains(key), "文案要点名键：{text}");
        assert!(text.contains("不是绝对路径"), "文案要说清原因：{text}");
    }
}

/// **SET-01 · 两键相等**：启动器数据与游戏目录是同一个目录 ⇒ 拒绝。
///
/// 抓得住：两个覆盖键给同一个目录；以及「覆盖值撞上派生值」（`game_home = <exe>/.ULL`，与
/// portable 派生的 launcher 根逐字相同）——判据是**最终生效的那一对**，不是只看用户写没写两个键。
/// 抓不住：两个根只是父目录相同（兄弟关系，合法）。
#[test]
fn equal_data_roots_are_rejected() {
    let env = MapEnv::new();
    let temp = TempDir::new("dirs-equal");
    let exe_dir = temp.child("portable");
    let same = temp.child("home");
    let resolver = Resolver::with_env(Platform::Windows, Some(exe_dir.clone()), &env);

    let request = DataDirRequest {
        launcher_home: Some(same.clone()),
        game_home: Some(same.clone()),
        ..DataDirRequest::default()
    };
    let err = resolver.resolve(&request).expect_err("相等必须拒");
    match &err {
        PlatformError::OverlappingDataRoots {
            launcher_home,
            game_home,
            overlap,
        } => {
            assert_eq!(*overlap, RootOverlap::Same);
            assert_eq!(launcher_home, &same);
            assert_eq!(game_home, &same);
        }
        other => panic!("应是 OverlappingDataRoots，实得 {other:?}"),
    }
    assert!(err.to_string().contains("同一个目录"), "{err}");

    let mixed = DataDirRequest {
        game_home: Some(exe_dir.join(".ULL")),
        ..DataDirRequest::default()
    };
    assert!(
        matches!(
            resolver.resolve(&mixed).expect_err("覆盖值撞派生值必须拒"),
            PlatformError::OverlappingDataRoots {
                overlap: RootOverlap::Same,
                ..
            }
        ),
        "派生出来的 launcher 根就是 `<exe>/.ULL`"
    );
}

/// **SET-01 · 嵌套**：一个根套在另一个里 ⇒ 拒绝（两个方向都拒）。
///
/// 抓得住：`game_home` 长在 `launcher_home` 里，以及反过来；错误带两个路径 + `Nested`。
/// 抓不住：只差一段名的兄弟目录（`temp/data` 与 `temp/data2`——`starts_with` 按路径段判，
/// 不是字符串前缀，所以那条不该红）；也不折叠 `..`（字面上不嵌套就不报）。
#[test]
fn nested_data_roots_are_rejected() {
    let env = MapEnv::new();
    let temp = TempDir::new("dirs-nested");
    let resolver = Resolver::with_env(Platform::Windows, Some(temp.child("portable")), &env);
    let outer = temp.child("data");
    let inner = outer.join(".minecraft");

    let game_inside = DataDirRequest {
        launcher_home: Some(outer.clone()),
        game_home: Some(inner.clone()),
        ..DataDirRequest::default()
    };
    match resolver
        .resolve(&game_inside)
        .expect_err("游戏目录套在启动器根里必须拒")
    {
        PlatformError::OverlappingDataRoots {
            launcher_home,
            game_home,
            overlap,
        } => {
            assert_eq!(overlap, RootOverlap::Nested);
            assert_eq!(launcher_home, outer);
            assert_eq!(game_home, inner);
        }
        other => panic!("应是 OverlappingDataRoots，实得 {other:?}"),
    }

    let launcher_inside = DataDirRequest {
        launcher_home: Some(inner),
        game_home: Some(outer.clone()),
        ..DataDirRequest::default()
    };
    assert!(matches!(
        resolver
            .resolve(&launcher_inside)
            .expect_err("反方向嵌套也必须拒"),
        PlatformError::OverlappingDataRoots {
            overlap: RootOverlap::Nested,
            ..
        }
    ));

    let siblings = DataDirRequest {
        launcher_home: Some(outer),
        game_home: Some(temp.child("data2")),
        ..DataDirRequest::default()
    };
    resolver.resolve(&siblings).expect("兄弟目录合法");
}

/// **SET-02 · 目标根不在**（解析层视角）：具名报错，旧数据原样还在，错盘上连父目录都没建。
///
/// 抓得住：`redirect.json` 指向一个不存在的目录（盘符被另一个盘占用 / 目录被删）时解析失败，
/// 且失败**先于任何建目录动作**——旧实现会把「新根」当成有效结果交出去，随后 `ensure()` 在错盘
/// 就地长出空 `.ULL`，旧数据还在而界面是全新安装。
/// 抓不住：目标存在但不可写（`redirect.rs` 那条边界用例钉住）；指针本身损坏是 `RedirectCorrupt`。
#[test]
fn effective_resolution_refuses_pointer_to_missing_target() {
    let temp = TempDir::new("data-dir-target-missing");
    let exe_dir = temp.child("portable");
    let old_root = exe_dir.join(".ULL");
    let lost_root = temp.child("unplugged").join(".ULL");
    std::fs::create_dir_all(&old_root).expect("建旧根");
    std::fs::write(old_root.join("launcher.json"), b"{}").expect("旧数据");

    let pointer = RedirectPointer {
        schema_version: REDIRECT_SCHEMA_VERSION,
        mode: DataMode::Portable,
        launcher_home: lost_root.clone(),
        game_home: lost_root.join(".minecraft"),
        migrated_at_ms: 1_700_000_000_000,
    };
    redirect::write(&old_root, &pointer).expect("写指针");

    let env = MapEnv::new();
    let resolver = Resolver::with_env(Platform::Windows, Some(exe_dir), &env);
    let err = resolver
        .resolve_default(&DataDirRequest::default())
        .expect_err("目标不在必须拒");
    match &err {
        PlatformError::RedirectTargetUnusable { from, target } => {
            assert_eq!(from, &old_root, "from 要指向有指针的那一格");
            assert_eq!(target, &lost_root, "target 要指向缺失的目标");
        }
        other => panic!("应是 RedirectTargetUnusable，实得 {other:?}"),
    }
    assert!(!lost_root.exists(), "不许在错盘建出新根");
    assert!(
        !lost_root.parent().expect("父目录").exists(),
        "连父目录都不许建"
    );
    assert!(
        old_root.join("launcher.json").is_file(),
        "旧数据必须原样留着"
    );
}
