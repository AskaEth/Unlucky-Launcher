//! 「额外游戏根」一节的**真读写**（M737）：`game.extra_roots`。
//!
//! 写的是**本进程真正在读的那份** `launcher.json`（`host::env::process_at` 的解析结果 →
//! `LauncherLayout::launcher_config()`）。这一点与「数据目录」一节不同：那一节的四键专门落
//! 便携配置（启动解析读它），而 `game.extra_roots` 是普通键，presenter 的
//! `HostEnv::store()` 读的就是解析后那份——两边必须是同一个文件，否则加完根实例列表不会变。
//!
//! ## 校验在写盘之前
//!
//! 空 / 相对路径 / 不存在 / 不是目录 / 与已配置的根同键（[`unlucky_core::game::roots::key_of`]）
//! 一律拒，且**一个字节都不写**（与数据目录一节同一条纪律）。发现侧仍会忽略手改出来的坏路径：
//! UI 拦得住的是它自己写的那条路，拦不住手改配置文件。

use std::path::{Path, PathBuf};

use unlucky_core::game::roots::key_of;
use unlucky_core::platform::layout::LauncherLayout;
use unlucky_core::setting::keys::game::KEY_EXTRA_ROOTS;
use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::schema::FileAccess;
use unlucky_core::setting::store::{SaveOutcome, SettingStore};

use unlucky_presenter::host::env;

use super::data_store;

/// 本进程的**设置文件**（presenter 读额外根的那一份）。
///
/// `config` = 便携配置（只用来解析数据根），`exe_dir` 是环境事实；`--data-dir` 由 presenter 的
/// 进程登记给出，不在页面侧另算。解析不出来返回 `None`（页面显示「没有设置文件」，不猜落点）。
pub(crate) fn settings_config(config: &Path, exe_dir: &Path) -> Option<PathBuf> {
    let process = env::process_at(exe_dir, config);
    process
        .data
        .map(|data| LauncherLayout::new(data.launcher_home).launcher_config())
}

/// 产品路径：便携配置 + 本进程 exe 目录 → 设置文件。拿不到 exe 目录返回 `None`。
pub(crate) fn process_config() -> Option<PathBuf> {
    let exe = data_store::exe_dir()?;
    settings_config(&data_store::portable_config(&exe), &exe)
}

/// 读已配置的额外根（坏值逐条忽略；返回的是用户写下的原文）。
pub(crate) fn read(config: Option<&Path>) -> Vec<String> {
    let Some(config) = config else {
        return Vec::new();
    };
    SettingStore::load(config, launcher_schema())
        .doc()
        .effective(KEY_EXTRA_ROOTS)
        .and_then(|value| value.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// 两个路径是不是同一个游戏根（大小写 / 斜杠 / 尾斜杠 / 联接都算同一个）。
pub(crate) fn same_root(left: &str, right: &str) -> bool {
    key_of(Path::new(left)) == key_of(Path::new(right))
}

/// 校验一条用户输入（不碰磁盘；只做拒绝判定）。
///
/// # Errors
/// [`Problem`] 的前五个变体。
pub(crate) fn check(input: &str, existing: &[String]) -> Result<PathBuf, Problem> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(Problem::Empty);
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() {
        return Err(Problem::Relative);
    }
    if !path.exists() {
        return Err(Problem::Missing);
    }
    if !path.is_dir() {
        return Err(Problem::NotDir);
    }
    if existing.iter().any(|item| same_root(item, trimmed)) {
        return Err(Problem::Duplicate);
    }
    Ok(path)
}

/// 把整份列表写回设置文件；成功返回从磁盘读回来的那一份。
///
/// 只认 [`SaveOutcome::Saved`]：只读 / 不可信 / 没改动都当失败（「界面只看到旧列表」不该静默）。
///
/// # Errors
/// 没有设置文件、文件只读 / 不可信、schema 拒绝、落盘失败。
pub(crate) fn save(config: &Path, paths: &[String]) -> Result<Vec<String>, Problem> {
    let mut store = SettingStore::load(config, launcher_schema());
    match store.access() {
        FileAccess::ReadWrite => {}
        FileAccess::ReadOnly | FileAccess::Unreadable => return Err(Problem::Storage),
    }
    let mut array = store
        .doc()
        .effective(KEY_EXTRA_ROOTS)
        .cloned()
        .unwrap_or_default();
    let Some(items) = array.as_array_mut() else {
        return Err(Problem::Storage);
    };
    items.clear();
    for path in paths {
        items.push(path.as_str().into());
    }
    store
        .set(KEY_EXTRA_ROOTS, array)
        .map_err(|_| Problem::Storage)?;
    match store.save() {
        Ok(SaveOutcome::Saved(_)) => Ok(read(Some(config))),
        Ok(SaveOutcome::Skipped(_)) | Err(_) => Err(Problem::Storage),
    }
}

/// 一次操作被拒 / 失败的原因（每个都能让用户照着改）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Problem {
    /// 输入是空的。
    Empty,
    /// 不是绝对路径。
    Relative,
    /// 那个路径上什么都没有。
    Missing,
    /// 那个路径是个文件，不是目录。
    NotDir,
    /// 已经在列表里（按规范化比较键判）。
    Duplicate,
    /// 没有可写的设置文件 / 文件层面拒绝 / 落盘失败。
    Storage,
}
