//! `screenshots open` 的端到端用例（M695）。
//!
//! 成功路径走 [`super::screenshots::run_with_opener`] 注入**假打开器**：断言传给打开器的正是
//! `<run_dir>/screenshots`，且目录按需创建、其它文件一个都不动。失败路径走真入口
//! [`crate::run`]（用同名文件挡住 `screenshots/`），断言退出码与稳定错误码。

use std::path::PathBuf;

use unlucky_core::platform::opener::OpenError;

use crate::cli::{Globals, ScreenshotsOpenArgs};
use crate::context::Ctx;

use super::test_support::{
    parse_json, run_cli, tree, write_custom_instance, write_profile, TempDir,
};

/// 铺一个 custom 运行目录（附一个世界与一个 mod，用来证明别的文件不被碰）。
fn fixture(tag: &str) -> (TempDir, PathBuf) {
    let temp = TempDir::new(tag);
    write_profile(temp.path(), "生存", "1.20.1");
    let run_dir = temp.path().join("run");
    write_custom_instance(temp.path(), &run_dir);
    let world = run_dir.join("saves").join("World A");
    std::fs::create_dir_all(&world).expect("建世界");
    std::fs::write(world.join("level.dat"), b"level").expect("写 level.dat");
    let mods = run_dir.join("mods");
    std::fs::create_dir_all(&mods).expect("建 mods");
    std::fs::write(mods.join("sodium.jar"), b"jar").expect("写 mod");
    (temp, run_dir)
}

fn ctx_for(temp: &TempDir) -> Ctx {
    Ctx::resolve(&Globals {
        data_dir: Some(temp.path().to_path_buf()),
        ..Globals::default()
    })
    .expect("解析数据根")
}

#[test]
fn open_creates_the_dir_and_hands_that_exact_path_to_the_opener() {
    let (temp, run_dir) = fixture("shots-create");
    let before = tree(&run_dir);
    let ctx = ctx_for(&temp);
    let mut seen: Option<PathBuf> = None;

    let report = super::screenshots::run_with_opener(
        &ctx,
        &ScreenshotsOpenArgs {
            instance: "生存".to_string(),
        },
        |path| {
            seen = Some(path.to_path_buf());
            Ok(())
        },
    )
    .expect("打开截图目录");

    assert_eq!(seen, Some(run_dir.join("screenshots")));
    assert_eq!(report.data["created"], true, "{}", report.data);
    assert_eq!(report.data["opened"], true, "{}", report.data);
    assert_eq!(report.data["instance"], super::test_support::INSTANCE_ID);
    assert!(
        report.data["dir"]
            .as_str()
            .unwrap_or_default()
            .ends_with("screenshots"),
        "{}",
        report.data
    );
    assert!(
        report.human.iter().any(|line| line.contains("已创建")),
        "{:?}",
        report.human
    );
    assert!(
        report
            .human
            .iter()
            .any(|line| line.contains("系统文件管理器")),
        "{:?}",
        report.human
    );

    // 只新增一个空目录：世界、mods 与所有字节都不变。
    let mut expected = before;
    expected.insert("screenshots".to_string(), (true, 0));
    assert_eq!(tree(&run_dir), expected, "除 screenshots/ 外不该有变化");
}

#[test]
fn existing_dir_is_reused_and_its_files_are_left_alone() {
    let (temp, run_dir) = fixture("shots-existing");
    let screenshots = run_dir.join("screenshots");
    std::fs::create_dir_all(&screenshots).expect("建截图目录");
    std::fs::write(screenshots.join("2026-01-02_03.04.05.png"), b"png").expect("写截图");
    let before = tree(&run_dir);
    let ctx = ctx_for(&temp);
    let mut seen: Option<PathBuf> = None;

    let report = super::screenshots::run_with_opener(
        &ctx,
        &ScreenshotsOpenArgs {
            instance: "生存".to_string(),
        },
        |path| {
            seen = Some(path.to_path_buf());
            Ok(())
        },
    )
    .expect("打开截图目录");

    assert_eq!(seen, Some(screenshots));
    assert_eq!(report.data["created"], false, "{}", report.data);
    assert_eq!(tree(&run_dir), before, "已存在的截图目录不该被重建/清空");
}

#[test]
fn a_file_blocking_the_path_is_a_named_error_and_creates_nothing() {
    let (temp, run_dir) = fixture("shots-blocked");
    let blocked = run_dir.join("screenshots");
    std::fs::write(&blocked, b"not a dir").expect("用文件挡住 screenshots/");
    let data_dir = temp.arg();
    let before = tree(&run_dir);

    let (code, stdout, stderr) = run_cli(&[
        "screenshots",
        "open",
        "生存",
        "--json",
        "--data-dir",
        &data_dir,
    ]);
    assert_eq!(code, 1, "stdout={stdout} stderr={stderr}");
    let value = parse_json(&stdout);
    assert_eq!(value["error"]["code"], "screenshots_unusable", "{value}");
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("不是目录"),
        "{value}"
    );
    assert_eq!(tree(&run_dir), before, "失败路径不该改磁盘");

    // 人类模式：错误进 stderr，带「错误:」与可修提示。
    let (code, stdout, stderr) = run_cli(&["screenshots", "open", "生存", "--data-dir", &data_dir]);
    assert_eq!(code, 1);
    assert!(stdout.is_empty(), "{stdout}");
    assert!(stderr.contains("错误:"), "{stderr}");
    assert!(
        stderr.contains("screenshots_unusable") || stderr.contains("截图目录不可用"),
        "{stderr}"
    );
}

#[test]
fn opener_failure_is_reported_with_the_core_reason() {
    let (temp, run_dir) = fixture("shots-opener-fail");
    let ctx = ctx_for(&temp);

    let error = super::screenshots::run_with_opener(
        &ctx,
        &ScreenshotsOpenArgs {
            instance: "生存".to_string(),
        },
        |_path| {
            Err(OpenError::LaunchFailed {
                program: "explorer",
                error: std::io::Error::from(std::io::ErrorKind::PermissionDenied),
            })
        },
    )
    .expect_err("打开器失败必须报错");

    assert_eq!(error.code(), "screenshots_open_failed");
    assert!(error.message().contains("拉起失败"), "{}", error.message());
    let detail = error.detail().expect("要有 detail");
    assert_eq!(
        detail["reason"], "platform.open_dir.launch_failed",
        "{detail}"
    );
    assert_eq!(detail["args"]["program"], "explorer", "{detail}");
    // 目录在调用打开器之前就已经建好（失败也不回滚一个空目录）。
    assert!(run_dir.join("screenshots").is_dir());
}
