//! 安装落点白名单：四个落点（`downloads.artifact.path` / natives `path` / `jar` /
//! `assetIndex.id`，外加日志配置 id 与 `version_id`）各一条具名拒绝用例，另加一条正例。
//!
//! 全部走 [`InstallPlan::build`]（产品路径），不直接断言 helper 的返回值——那样只能证明
//! 「判据写得对」，证明不了「调用点都接上了」。判据本体自己的逐形状用例在
//! `install_path.rs` 的 `mod tests`。

use crate::game::arguments::Environment;
use crate::game::error::GameError;
use crate::game::install::plan::{FileRole, InstallPlan, PlanInput};
use crate::game::layout::GameLayout;
use crate::game::manifest::VersionJson;

const ROOT: &str = "/g/.minecraft";

fn windows() -> Environment {
    Environment {
        os: "windows".to_string(),
        os_version: String::new(),
        arch: "x86_64".to_string(),
        ..Environment::host()
    }
}

fn build(json: &str, environment: &Environment) -> Result<InstallPlan, GameError> {
    let resolved = VersionJson::from_json_str(json).expect("清单应可解析");
    InstallPlan::build(PlanInput {
        layout: &GameLayout::new(ROOT),
        version_id: "1.20.1",
        resolved: &resolved,
        asset_index: None,
        environment,
    })
}

/// 版本 id 用例专用：清单不变，只换目标 `version_id`（host 环境足够，版本判据不看规则）。
fn build_with_version(json: &str, version_id: &str) -> Result<InstallPlan, GameError> {
    let resolved = VersionJson::from_json_str(json).expect("清单应可解析");
    InstallPlan::build(PlanInput {
        layout: &GameLayout::new(ROOT),
        version_id,
        resolved: &resolved,
        asset_index: None,
        environment: &windows(),
    })
}

/// 取出 `(字段名, 原因)`：用例要断言的是**哪条路径被拒**、**为什么**，不是"报了个错"。
fn rejection(error: GameError) -> (&'static str, &'static str) {
    match error {
        GameError::InvalidInstallPath { field, reason, .. } => (field, reason),
        other => panic!("期望 InvalidInstallPath，实得：{other}"),
    }
}

/// 客户端 jar 的 `downloads.client` 与一条库，其余按需拼。
fn with_library(extra: &str) -> String {
    format!(
        r#"{{"id": "1.20.1", "downloads": {{"client": {{"sha1": "aa", "size": 1, "url": "https://x/c.jar"}}}}{extra}}}"#
    )
}

/// `downloads.artifact.path` 里的 `..`（审计里最直白的那一类）：整份计划不产出，错误点名这个字段。
///
/// 变异：把 `library.rs` 里 `relative_path` 的 `install_path::check` 换回 `PathBuf::from(path)`
/// ⇒ 本条红在第一句 `assert_eq!(rejection(...), ("downloads.artifact.path", "含 `..` 上跳"))`
/// （`build` 变成 `Ok`，`unwrap_err` 先炸）。
#[test]
fn rejects_parent_directory_in_artifact_path() {
    let json = with_library(
        r#",
        "libraries": [{"name": "org.example:lib:1.0", "downloads": {"artifact": {"path": "org/../../evil.jar", "sha1": "bb", "size": 1, "url": "https://x/l.jar"}}}]"#,
    );
    let error = build(&json, &windows()).expect_err("含 `..` 的 artifact.path 必须被拒");
    assert_eq!(
        rejection(error),
        ("downloads.artifact.path", "含 `..` 上跳")
    );
}

/// 绝对路径与盘符各一条（同一调用点，两种形状都得被拦）。
///
/// 变异：删掉 `install_path.rs` 的 `judge` 里 `path.is_absolute() || path.has_root()` 那一行
/// ⇒ `rejects_absolute...` 那条红在 `("downloads.artifact.path", "是绝对路径")`；删掉冒号那一行
/// ⇒ 盘符那条红在 `("downloads.artifact.path", "含冒号（盘符 / NTFS 数据流）")`。
#[test]
fn rejects_absolute_and_drive_letter_artifact_paths() {
    for (raw, reason) in [
        ("/opt/evil.jar", "是绝对路径"),
        ("C:/Windows/evil.jar", "含冒号（盘符 / NTFS 数据流）"),
    ] {
        let json = with_library(&format!(
            r#",
        "libraries": [{{"name": "org.example:lib:1.0", "downloads": {{"artifact": {{"path": "{raw}", "sha1": "bb", "size": 1, "url": "https://x/l.jar"}}}}}}]"#
        ));
        let error = build(&json, &windows()).expect_err(raw);
        assert_eq!(
            rejection(error),
            ("downloads.artifact.path", reason),
            "{raw}"
        );
    }
}

/// NUL 一条：Win32 会在 NUL 处截断名字，`org/\0evil.jar` 与 `org/` 落到同一个地方。
///
/// 变异：删掉 `judge` 里 `raw.contains('\0')` 那一行 ⇒ 本条红在
/// `("downloads.artifact.path", "含 NUL 字节")`（控制字符那条会接手，原因不同 ⇒ 仍然红）。
#[test]
fn rejects_nul_in_artifact_path() {
    let json = with_library(
        r#",
        "libraries": [{"name": "org.example:lib:1.0", "downloads": {"artifact": {"path": "org/\u0000evil.jar", "sha1": "bb", "size": 1, "url": "https://x/l.jar"}}}]"#,
    );
    let error = build(&json, &windows()).expect_err("含 NUL 的 artifact.path 必须被拒");
    assert_eq!(rejection(error), ("downloads.artifact.path", "含 NUL 字节"));
}

/// natives 的 `downloads.classifiers[*].path`：同一条库的上跳路径不能因为走的是分类器表就放过。
///
/// 变异：把 `native_relative_path` 的 `install_path::check` 换回 `PathBuf::from(path)`
/// ⇒ 本条红在 `("downloads.classifiers[*].path", "含 `..` 上跳")`。
#[test]
fn rejects_parent_directory_in_natives_path() {
    let json = with_library(
        r#",
        "libraries": [{"name": "org.lwjgl.lwjgl:lwjgl-platform:2.9.4", "natives": {"windows": "natives-windows"},
            "downloads": {"classifiers": {"natives-windows": {"path": "org/../../evil.dll", "sha1": "cc", "size": 1, "url": "https://x/n.jar"}}}}]"#,
    );
    let error = build(&json, &windows()).expect_err("含 `..` 的 natives path 必须被拒");
    assert_eq!(
        rejection(error),
        ("downloads.classifiers[*].path", "含 `..` 上跳")
    );
}

/// 顶层 `jar`：`versions/<jar>/<jar>.jar` 的目录名来自这里，`..` 等于写到游戏根外。
///
/// 单段字段的穿越形状就是「整段是 `..`」（带 `/` 的形状先撞上「只接受单个名字」那条，
/// 单独在 `install_path.rs` 的用例里钉着）。
///
/// 变异：删掉 `install/plan.rs` 里 `check(InstallPathField::ClientJar, &jar_id)` 那一行
/// ⇒ 本条红在 `("jar", "含 `..` 上跳")`（`build` 返回 `Ok`）。
#[test]
fn rejects_parent_directory_in_jar() {
    let json = r#"{"id": "1.20.1", "jar": "..",
        "downloads": {"client": {"sha1": "aa", "size": 1, "url": "https://x/c.jar"}}}"#;
    let error = build(json, &windows()).expect_err("`..` 当 jar id 必须被拒");
    assert_eq!(rejection(error), ("jar", "含 `..` 上跳"));
}

/// `version_id` 是 `versions/<id>/<id>.json` 与 `hint=local` 私有库目录的目录名，
/// 三类形状各一条（经真 `InstallPlan::build`）。
///
/// 变异：删掉 `install/plan.rs` 顶部的 `check_version_id(version_id)?` ⇒ 三条都红
/// （`build` 变成 `Ok`、`expect_err` 先炸；或被 `jar` 那条接手，字段名不是 `version_id`）。
#[test]
fn rejects_parent_absolute_and_drive_letter_version_ids() {
    for (version_id, reason) in [
        ("..", "含 `..` 上跳"),
        ("/tmp/evil", "是绝对路径"),
        ("C:/evil", "含冒号（盘符 / NTFS 数据流）"),
    ] {
        let error = build_with_version(&with_library(""), version_id).expect_err(version_id);
        assert_eq!(rejection(error), ("version_id", reason), "{version_id}");
    }
}

/// M611 漏掉的形状：清单**显式给 `jar`** 时 `jar_id != version_id`，只校验 `jar_id`
/// 等于给 `version_id` 开了后门（清单仍会写到 `versions/<version_id>/`）。
///
/// 变异：删掉 `check_version_id` 那一行 ⇒ 本条红在 `expect_err`（`build` 返回 `Ok`，
/// `jar` 是合法的 `1.20.1`，没人再拦 `..`）。
#[test]
fn explicit_jar_does_not_bypass_version_id_validation() {
    let json = r#"{"id": "1.20.1", "jar": "1.20.1",
        "downloads": {"client": {"sha1": "aa", "size": 1, "url": "https://x/c.jar"}}}"#;
    let error = build_with_version(json, "..").expect_err("显式 jar 不能替 version_id 背书");
    assert_eq!(rejection(error), ("version_id", "含 `..` 上跳"));
}

/// `assetIndex.id`：落到 `assets/indexes/<id>.json`，同样是一个名字被拼进路径。
///
/// 变异：删掉 `install/plan.rs` 里 `check(InstallPathField::AssetIndex, &reference.id)` 那一行
/// ⇒ 本条红在 `("assetIndex.id", "含 `..` 上跳")`。
#[test]
fn rejects_parent_directory_in_asset_index_id() {
    let json = r#"{"id": "1.20.1",
        "downloads": {"client": {"sha1": "aa", "size": 1, "url": "https://x/c.jar"}},
        "assetIndex": {"id": "..", "sha1": "bb", "size": 1, "url": "https://x/17.json"}}"#;
    let error = build(json, &windows()).expect_err("`..` 当 assetIndex.id 必须被拒");
    assert_eq!(rejection(error), ("assetIndex.id", "含 `..` 上跳"));
}

/// 日志配置 `logging.client.file.id`：虽然不在四个落点的名单里，形状一样（远端串当文件名）。
///
/// 变异：删掉 `install/plan.rs` 里 `check(InstallPathField::LogConfig, &file_id)` 那一行
/// ⇒ 本条红在 `("logging.client.file.id", "含 `..` 上跳")`。
#[test]
fn rejects_parent_directory_in_log_config_id() {
    let json = r#"{"id": "1.20.1",
        "downloads": {"client": {"sha1": "aa", "size": 1, "url": "https://x/c.jar"}},
        "logging": {"client": {"argument": "-Dlog4j.configurationFile=${path}",
            "file": {"id": "..", "sha1": "cc", "size": 1, "url": "https://x/l.xml"}}}}"#;
    let error = build(json, &windows()).expect_err("`..` 当日志配置 id 必须被拒");
    assert_eq!(rejection(error), ("logging.client.file.id", "含 `..` 上跳"));
}

/// 正例：合法清单的每个落点都在游戏根内（白名单不是「一律拒绝」）。
///
/// 变异：把 `judge` 改成无条件 `Err` ⇒ 本条红在 `build(...).expect("合法清单应能组计划")`。
#[test]
fn legitimate_manifest_keeps_every_destination_inside_the_game_root() {
    let json = r#"{"id": "1.20.1",
        "downloads": {"client": {"sha1": "aa", "size": 1, "url": "https://x/c.jar"}},
        "assetIndex": {"id": "17", "sha1": "bb", "size": 1, "url": "https://x/17.json"},
        "libraries": [{"name": "org.ow2.asm:asm:9.6",
            "downloads": {"artifact": {"path": "org/ow2/asm/asm/9.6/asm-9.6.jar", "sha1": "cc", "size": 1, "url": "https://x/a.jar"}}}],
        "logging": {"client": {"argument": "-Dx=${path}",
            "file": {"id": "client-1.12.xml", "sha1": "dd", "size": 1, "url": "https://x/l.xml"}}}}"#;
    let plan = build(json, &windows()).expect("合法清单应能组计划");
    assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);
    assert!(plan.files.iter().all(|file| file.dest.starts_with(ROOT)));
    let roles: Vec<FileRole> = plan.files.iter().map(|file| file.role).collect();
    for expected in [
        FileRole::ClientJar,
        FileRole::Library,
        FileRole::AssetIndex,
        FileRole::LogConfig,
    ] {
        assert!(roles.contains(&expected), "缺 {expected:?}：{roles:?}");
    }
}
