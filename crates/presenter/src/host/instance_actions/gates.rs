//! M625：实例删除/打开用的**路径闸门**与实例解析（从 `instance_actions.rs` 拆出守 400 行）。
//!
//! ## 四道闸（M625 裁决 A3）
//!
//! 1. **单段名**：版本 id 不许含 `/` `\` `:` NUL，也不许是 `.` / `..`（盘符与绝对路径一并拒）；
//! 2. **直接子目录**：正规化之后，目标的父目录必须**恰好**是 `<root>/versions/`；
//! 3. **符号链接一律拒绝**（`symlink_metadata`，链到根外更拒）；
//! 4. **共享数据绝不碰**：只删 `versions/<version_id>`；游戏根上的 `saves/` / `mods/` / `config/`
//!    是多个启动器共用的，一个字节都不动（哨兵文件用例如 `tests.rs`）。
//!
//! 第 4 道闸是**纵深防御**：本平台（Windows）上 junction / 符号链接先被第 3 道闸拒（rustc
//! 1.99.1 实测 junction 的 `symlink_metadata` 报 `is_symlink = true`），所以生产链路上走不到
//! `is_direct_child` 为假的那一支。为了让它将来真能红，判据做成**可注入**的：
//! [`gated_child_with`] 收一个 `direct_child` 谓词，`tests.rs` 里有一条例用 `|_, _| false` 喂进来
//! （复审 P3-1）。
//!
//! ## 失败的两档（复审 P2-1）
//!
//! [`GateError::Missing`] = 目标目录（或它的 `versions/` 父目录）**已经不在了**。这是「上次删目录成功、清单没写回」的恢复
//! 入口：调用方仍会去清 `profiles.json`。其余（含闸门拒绝、读元数据 IO 错）一律
//! [`GateError::Refused`]，一个字节都不动。

use std::path::{Path, PathBuf};

use unlucky_core::game::install::instance::{read_profiles, write_profiles};
use unlucky_core::game::{GameLayout, ProfileId, ProfileList};

use crate::dto::{is_discovered_instance, InstanceSummary};

use super::super::env::HostEnv;
use super::super::game;

/// 闸门失败的两档（见模块文档）。
#[derive(Debug)]
pub(super) enum GateError {
    /// 目标目录不存在（`NotFound`）——可能是「目录已删、清单没写回」的残留。
    Missing(String),
    /// 闸门拒绝 / 读元数据失败：硬失败，不动盘。
    Refused(String),
}

impl GateError {
    /// 给 Toast 的人读文案。
    pub(super) fn message(self) -> String {
        match self {
            Self::Missing(reason) | Self::Refused(reason) => reason,
        }
    }
}

fn refused(reason: impl Into<String>) -> GateError {
    GateError::Refused(reason.into())
}

/// 一个目录名能不能当「单个路径段」用（第 1 道闸）。
pub(super) fn safe_segment(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':', '\0'])
}

/// 正规化后的路径是不是 `parent` 的**直接子目录**（第 4 道闸的判据本体）。
pub(super) fn is_direct_child(real: &Path, parent: &Path) -> bool {
    real.parent() == Some(parent)
}

/// 过四道闸的 `<parent>/<name>`：返回**正规化后**的路径。
///
/// `direct_child` 是第 4 道闸的判据（生产传 [`is_direct_child`]；用例可注入 `|_, _| false`
/// 打到那条本平台不可达的分支）。
pub(super) fn gated_child_with(
    parent: &Path,
    name: &str,
    direct_child: impl Fn(&Path, &Path) -> bool,
) -> Result<PathBuf, GateError> {
    if !safe_segment(name) {
        return Err(refused(format!("拒绝：{name:?} 不是单个目录名")));
    }
    let parent = parent.canonicalize().map_err(|error| {
        let reason = format!("目录不可用（{}）：{error}", parent.display());
        if error.kind() == std::io::ErrorKind::NotFound {
            GateError::Missing(reason)
        } else {
            GateError::Refused(reason)
        }
    })?;
    let target = parent.join(name);
    let meta = std::fs::symlink_metadata(&target).map_err(|error| {
        let reason = format!("目录不可用（{}）：{error}", target.display());
        if error.kind() == std::io::ErrorKind::NotFound {
            GateError::Missing(format!("目录不存在（{}）：{error}", target.display()))
        } else {
            GateError::Refused(reason)
        }
    })?;
    if meta.file_type().is_symlink() {
        return Err(refused(format!("拒绝：{} 是符号链接", target.display())));
    }
    if !meta.is_dir() {
        return Err(refused(format!("拒绝：{} 不是目录", target.display())));
    }
    let real = target
        .canonicalize()
        .map_err(|error| refused(format!("目录不可用（{}）：{error}", target.display())))?;
    // 第 4 道闸：本平台不可达的纵深防御，见模块文档（可注入判据在 `tests.rs`）。
    if !direct_child(&real, &parent) {
        return Err(refused(format!(
            "拒绝：{} 不在 {} 之下",
            real.display(),
            parent.display()
        )));
    }
    Ok(real)
}

/// 生产入口：第 4 道闸用 [`is_direct_child`]。
pub(super) fn gated_child(parent: &Path, name: &str) -> Result<PathBuf, GateError> {
    gated_child_with(parent, name, is_direct_child)
}

/// 快照里找这条实例（找不到是**硬失败**——清单与目录都不在，没什么可删）。
pub(super) fn find_instance(env: &HostEnv, id: &str) -> Result<InstanceSummary, GateError> {
    game::instances(env)
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| refused(format!("实例 {id} 不在快照里（可能刚被删除）")))
}

/// 实例**自己那个根**的布局（多根解析在 `host/game`；`Found` 是它私有的扫描结果）。
///
/// 删除路径只要解析一次：版本目录与「同不同根」都用这一份布局。
pub(super) fn game_of(env: &HostEnv, instance: &InstanceSummary) -> GameLayout {
    game::game_for(env, &instance.id)
}

/// 某个根下的版本目录 `versions/<version_id>`（过四道闸）。`game` 必须是那个实例自己的根。
pub(super) fn version_dir_in(game: &GameLayout, version_id: &str) -> Result<PathBuf, GateError> {
    gated_child(&game.versions_dir(), version_id)
}

/// 实例的版本目录 `versions/<version_id>`（过四道闸）。
pub(super) fn version_dir_of(
    env: &HostEnv,
    instance: &InstanceSummary,
) -> Result<PathBuf, GateError> {
    version_dir_in(&game_of(env, instance), &instance.version_id)
}

/// 删除动作开头先把清单读出来（M629 的 fail-closed 闸）。
///
/// 读不出来就判断不了「这个版本目录还有没有别的档案在用」。猜「没有」的代价是删掉另一个
/// 实例的存档 / 模组，所以这里返回 [`GateError::Refused`]，调用方**一个字节都不动**。
pub(super) fn profiles_or_refuse(env: &HostEnv) -> Result<ProfileList, GateError> {
    read_profiles(&env.layout).map_err(|error| {
        refused(format!(
            "读实例清单失败，无法确认版本目录是否还被别的实例共用，已取消删除：{error}"
        ))
    })
}

/// 这个版本目录还被哪些**同根**的别的档案引用（`id` 不同、`version_id` 相同、根相同）。
///
/// 返回展示名（名字为空时退回 id），空 = 这条版本目录是独有的。
///
/// 为什么判据是 `version_id` **加上同一个根**：`isolated` 档的运行目录就是
/// `versions/<version_id>`（`core` 的 `game/isolation.rs`），同根同版本的两条档案 ⇒ 共用同一份
/// mods / saves / config。**不同根不算共用**：`1.20.1` 可以同时存在于配置根与官方启动器的根，
/// 那是两个实例、两份数据（M629 r1 P2-1：只比 `version_id` 会把删外部实例变成空操作，
/// 回执还会谎称配置根的档案共用外部根的目录）。
pub(super) fn shared_names(
    env: &HostEnv,
    list: &ProfileList,
    target: &InstanceSummary,
    target_game: &GameLayout,
) -> Vec<String> {
    list.profiles
        .iter()
        .filter(|profile| {
            profile.id.as_str() != target.id
                && profile.version_id == target.version_id
                && same_root(env, target_game, profile.id.as_str())
        })
        .map(|profile| {
            if profile.name.is_empty() {
                profile.id.as_str().to_string()
            } else {
                profile.name.clone()
            }
        })
        .collect()
}

/// 这条档案和 `target` 在**同一个游戏根**里吗。
///
/// - 非 `ext-` 档案一律落在配置根（`game_for` 对反查不到的 id 的回落，见
///   `host/game/discovered.rs` 的 `game_for`）；
/// - `ext-` 档案（懒创建的外部实例）才反查自己的根。
///
/// 成本：候选在 [`shared_names`] 里**先按 `version_id` 在内存里筛过**；同一个 (根, 版本) 的
/// `ext-` id 唯一，所以每条版本最多再反查 #根 次（今天根最多两个），不是「每个档案各扫一次盘」。
/// 这也是不另建 id→根表的理由：多根发现（`Found` 的扫描与根去重）是 `host/game` 的私有实现，
/// 本模块只用 `game_for` 这个既有出口，避免把「有哪些根、怎么去重」抄成第二份判据。
fn same_root(env: &HostEnv, target_game: &GameLayout, id: &str) -> bool {
    let candidate = if is_discovered_instance(id) {
        game::game_for(env, id)
    } else {
        env.game.clone()
    };
    candidate.root() == target_game.root()
}

/// 把档案从 `profiles.json` 移除；返回 `true` = 清单里确实有它（被删了）。
///
/// 没有这条档案 = 成功（自动发现的实例本来就没有）。读/写失败时把原因交出去——调用方决定
/// 回执与是否刷新。文案保持中性：共用版本目录时**目录没删**，调用方不能照搬「目录已删除」。
pub(super) fn remove_profile(env: &HostEnv, id: &str) -> Result<bool, String> {
    let mut list =
        read_profiles(&env.layout).map_err(|error| format!("读实例清单失败：{error}"))?;
    if list.remove(&ProfileId::new(id)).is_none() {
        return Ok(false);
    }
    write_profiles(&env.layout, &list).map_err(|error| format!("实例清单写不回去：{error}"))?;
    Ok(true)
}
