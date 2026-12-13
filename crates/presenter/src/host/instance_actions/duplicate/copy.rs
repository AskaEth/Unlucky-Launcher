//! M634：复制实例的**目录层**（从 `duplicate.rs` 拆出守 400 行；M678 失败改 `Reason`）。
//!
//! ## 复制什么（塔裁决，不重新论证）
//!
//! - **版本目录** `versions/<version_id>`：清单、jar、natives、实例私有库都跟着走。
//! - **isolated 档的运行目录**：`core::game::isolation::derive_game_dir` 里 `Isolated` 的 gameDir
//!   **就是** `versions/<version_id>`，所以 `mods` / `saves` / `config` 本来就在版本目录里——
//!   递归复制一次就都带上了，不存在「第二个复制步骤」（别照字面再拷一遍，那是同一份目录）。
//! - **shared 档只复制版本目录**：运行目录是游戏根，那里面是多个启动器共用的数据，一个字节都不碰
//!   （哨兵用例在 `tests_duplicate.rs`）。
//! - **custom 档按非 isolated 处理**（塔裁决）：`gameDir` 是用户手配的外部目录，复制它等于替用户
//!   做决定；新实例保留原 `gameDir` 指向，只复制版本目录。
//! - `versions/<id>/.ull/` **不复制**：那是启动器私有状态（安装收据 / 会话索引），属于原实例，
//!   带过去会让新实例谎称有同一段历史。
//! - 符号链接**不跟随**（项目一贯政策）：遇到链接条目跳过，不把根外的内容拷进来。

use std::path::Path;

use crate::dto::Reason;

use super::super::pretty::display_path;
use super::failure;
use super::Checkpoint;

/// 复制 + 改名：整棵树落进 `target`，再把清单 / jar 从旧 id 名改成新 id 名。
pub(super) fn copy_version_tree(
    source: &Path,
    target: &Path,
    old_version_id: &str,
    new_version_id: &str,
    checkpoint: Checkpoint<'_>,
) -> Result<(), Reason> {
    copy_dir(source, target, true, checkpoint)?;
    retarget_manifest(target, old_version_id, new_version_id)
}

/// 递归复制目录（符号链接跳过；版本目录根的 `.ull/` 跳过，见模块文档）。
fn copy_dir(
    source: &Path,
    target: &Path,
    root: bool,
    checkpoint: Checkpoint<'_>,
) -> Result<(), Reason> {
    std::fs::create_dir_all(target)
        .map_err(|error| failure::mkdir_failed(display_path(target), &error))?;
    let entries = std::fs::read_dir(source)
        .map_err(|error| failure::read_dir_failed(display_path(source), &error))?;
    for entry in entries {
        let entry =
            entry.map_err(|error| failure::read_dir_failed(display_path(source), &error))?;
        let name = entry.file_name();
        if root && name.to_str() == Some(".ull") {
            continue;
        }
        let path = entry.path();
        let copied = target.join(&name);
        let file_type = entry
            .file_type()
            .map_err(|error| failure::metadata_failed(display_path(&path), &error))?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            // `&mut *checkpoint` 每轮重新借用：`&mut dyn FnMut` 本身不 Copy，直接传会在第二轮被移走。
            copy_dir(&path, &copied, false, &mut *checkpoint)?;
        } else if file_type.is_file() {
            checkpoint(&path)?;
            std::fs::copy(&path, &copied)
                .map_err(|error| failure::copy_file_failed(display_path(&path), &error))?;
        }
    }
    Ok(())
}

/// 把副本里的清单 / jar 从旧版本 id 名改成新版本 id 名（`id` 字段、等于自身 id 的 `jar`、文件名）。
fn retarget_manifest(dir: &Path, old_id: &str, new_id: &str) -> Result<(), Reason> {
    let source = dir.join(format!("{old_id}.json"));
    let text = std::fs::read_to_string(&source)
        .map_err(|error| failure::read_manifest_failed(display_path(&source), &error))?;
    let mut value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| failure::manifest_invalid_json(display_path(&source), &error))?;
    let Some(object) = value.as_object_mut() else {
        return Err(failure::manifest_not_object(display_path(&source)));
    };
    object.insert(
        "id".to_string(),
        serde_json::Value::String(new_id.to_string()),
    );
    if object.get("jar").and_then(serde_json::Value::as_str) == Some(old_id) {
        object.insert(
            "jar".to_string(),
            serde_json::Value::String(new_id.to_string()),
        );
    }
    let retargeted = serde_json::to_string_pretty(&value)
        .map_err(|error| failure::manifest_serialize_failed(display_path(&source), &error))?;
    let destination = dir.join(format!("{new_id}.json"));
    unlucky_core::platform::atomic::write_atomic(&destination, retargeted.as_bytes())
        .map_err(|error| failure::write_manifest_failed(display_path(&destination), &error))?;
    std::fs::remove_file(&source)
        .map_err(|error| failure::remove_old_manifest_failed(display_path(&source), &error))?;
    let jar = dir.join(format!("{old_id}.jar"));
    if jar.is_file() {
        let copied_jar = dir.join(format!("{new_id}.jar"));
        std::fs::rename(&jar, &copied_jar)
            .map_err(|error| failure::rename_jar_failed(display_path(&jar), &error))?;
    }
    Ok(())
}
