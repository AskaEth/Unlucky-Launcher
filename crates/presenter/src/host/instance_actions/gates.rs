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
//! M634 加了一个「待建」形态 [`gated_new_child`]：复制实例要落**新的** `versions/<新版本 id>`，
//! 目标此刻还不存在，`gated_child` 会把它判成 Missing。名字判据与父目录正经化完全共用，
//! 只把「必须存在」换成「必须不存在」——没有第二份闸门判据。
//!
//! ## M636：实例解析读快照，不再全根扫盘
//!
//! [`find_instance`]（全根扫描）只留给**复制**：它本来就要整棵树地读盘。打开 / 删除走
//! [`instance_in_snapshot`]（已发布快照）+ [`game_of_instance`]（`Scan::locate`：单实例复核 +
//! 哈希定位根），于是一次点击在调用方线程上**扫 0 次盘**。快照过期 ⇒ [`GateError::Stale`]，
//! 调用方重扫；首份快照还没落地 ⇒ 退回 [`find_instance`]（旧行为，界面此时也没有可点的磁贴）。
//!
//! ## 失败的两档（复审 P2-1；M636 加第三档 `Stale`）
//!
//! [`GateError::Missing`] = 目标目录（或它的 `versions/` 父目录）**已经不在了**。这是「上次删目录成功、清单没写回」的恢复
//! 入口：调用方仍会去清 `profiles.json`。其余（含闸门拒绝、读元数据 IO 错）一律
//! [`GateError::Refused`]，一个字节都不动。

use std::path::{Path, PathBuf};

use unlucky_core::game::install::instance::{read_profiles, write_profiles};
use unlucky_core::game::{GameLayout, ProfileId, ProfileList};

use crate::dto::InstanceSummary;

use super::super::env::HostEnv;
use super::super::game;
use super::pretty::display_path;

/// 闸门失败的三档（见模块文档）。
#[derive(Debug)]
pub(super) enum GateError {
    /// 目标目录不存在（`NotFound`）——可能是「目录已删、清单没写回」的残留。
    Missing(String),
    /// 闸门拒绝 / 读元数据失败：硬失败，不动盘。
    Refused(String),
    /// 快照过期（实例不在列表里 / 单实例复核不过）：调用方顺手重扫一遍，磁贴才会消失。
    ///
    /// M636：实例解析改读已发布快照（不再每次点击全根扫盘），快照可能落后于盘面；这一档把
    /// 「过期」与真正的闸门拒绝分开，恢复路径不会退化成一句看着像故障的报错。
    Stale(String),
}

impl GateError {
    /// 给 Toast 的人读文案。
    pub(super) fn message(self) -> String {
        match self {
            Self::Missing(reason) | Self::Refused(reason) | Self::Stale(reason) => reason,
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
        let reason = format!("目录不可用（{}）：{error}", display_path(parent));
        if error.kind() == std::io::ErrorKind::NotFound {
            GateError::Missing(reason)
        } else {
            GateError::Refused(reason)
        }
    })?;
    let target = parent.join(name);
    let meta = std::fs::symlink_metadata(&target).map_err(|error| {
        let reason = format!("目录不可用（{}）：{error}", display_path(&target));
        if error.kind() == std::io::ErrorKind::NotFound {
            GateError::Missing(format!("目录不存在（{}）：{error}", display_path(&target)))
        } else {
            GateError::Refused(reason)
        }
    })?;
    if meta.file_type().is_symlink() {
        return Err(refused(format!(
            "拒绝：{} 是符号链接",
            display_path(&target)
        )));
    }
    if !meta.is_dir() {
        return Err(refused(format!("拒绝：{} 不是目录", display_path(&target))));
    }
    let real = target
        .canonicalize()
        .map_err(|error| refused(format!("目录不可用（{}）：{error}", display_path(&target))))?;
    // 第 4 道闸：本平台不可达的纵深防御，见模块文档（可注入判据在 `tests.rs`）。
    if !direct_child(&real, &parent) {
        return Err(refused(format!(
            "拒绝：{} 不在 {} 之下",
            display_path(&real),
            display_path(&parent)
        )));
    }
    Ok(real)
}

/// 生产入口：第 4 道闸用 [`is_direct_child`]。
pub(super) fn gated_child(parent: &Path, name: &str) -> Result<PathBuf, GateError> {
    gated_child_with(parent, name, is_direct_child)
}

/// 过闸的**待建**子目录 `<parent>/<name>`：目标现在必须**不存在**。
///
/// 与 [`gated_child`] 共用第 1 道闸（单段名）与父目录正经化；差别只有「目标还不存在」这一条
/// （复制实例要落一个**新的** `versions/<新 id>`，`gated_child` 会因为它不存在而判 Missing）。
/// 第 2 道闸在这里退化成构造性事实：目标 = 正经化后的父目录 + 单个名字，天然是直接子项。
pub(super) fn gated_new_child(parent: &Path, name: &str) -> Result<PathBuf, GateError> {
    if !safe_segment(name) {
        return Err(refused(format!("拒绝：{name:?} 不是单个目录名")));
    }
    let parent = parent.canonicalize().map_err(|error| {
        let reason = format!("目录不可用（{}）：{error}", display_path(parent));
        if error.kind() == std::io::ErrorKind::NotFound {
            GateError::Missing(reason)
        } else {
            GateError::Refused(reason)
        }
    })?;
    let target = parent.join(name);
    match std::fs::symlink_metadata(&target) {
        Ok(_) => Err(refused(format!("拒绝：{} 已存在", display_path(&target)))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(target),
        Err(error) => Err(refused(format!(
            "读元数据失败（{}）：{error}",
            display_path(&target)
        ))),
    }
}

/// 扫描一遍盘、在快照里找这条实例（**复制**用：它本来就要整棵树地读盘，不值得为解析省这一趟）。
///
/// M636：打开目录 / 删除实例改走 [`instance_in_snapshot`]——复用 `CoreHost::published` 那份
/// 已发布快照，不再每次点击重扫全部根。
pub(super) fn find_instance(env: &HostEnv, id: &str) -> Result<InstanceSummary, GateError> {
    game::instances(env)
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| refused(format!("实例 {id} 不在快照里（可能刚被删除）")))
}

/// 从**已发布快照**里取这条实例（M636：零全根扫描）。
///
/// 快照就是界面上的那一份（`CoreHost::send` 留的），所以「用户点得到」与「这里找得到」永远是
/// 同一批。两个边角：
///
/// - **首份快照还没落地**（冷启动 / 扫描线程没回来）⇒ 退回 [`find_instance`] 的同步扫盘。界面
///   此时没有可点的磁贴，这条只可能被快捷键 / 单测触到；冷启动的一次扫描不应该变成「点了没反应」。
/// - 快照非空但**没有这一条** ⇒ [`GateError::Stale`]：多半是在别处被删了，调用方顺手重扫。
pub(super) fn instance_in_snapshot(
    env: &HostEnv,
    snapshot: &[InstanceSummary],
    id: &str,
) -> Result<InstanceSummary, GateError> {
    if let Some(found) = snapshot.iter().find(|entry| entry.id == id) {
        return Ok(found.clone());
    }
    if snapshot.is_empty() {
        return find_instance(env, id);
    }
    Err(GateError::Stale(format!(
        "实例 {id} 不在列表里（可能刚在别处被删除），列表已过期"
    )))
}

/// 实例**自己那个根**的布局（多根解析在 `host/game`；`Found` 是它私有的扫描结果）。
///
/// 复制路径用：复制本来就要整棵树地读盘，解析成本淹没在复制里。
/// 打开 / 删除用 [`game_of_instance`]（同一份单实例复核，但不扫 `versions/`）。
pub(super) fn game_of(env: &HostEnv, instance: &InstanceSummary) -> GameLayout {
    game::game_for(env, &instance.id)
}

/// 快照条目的根 + 「这一条现在还成不成立」的单实例复核（M636：零全根扫描）。
///
/// 走 `Scan::locate`：档案实例读一次 `profiles.json` 对 id / 版本，`ext-` 实例按 (根, 版本)
/// 哈希定位后只 `inspect` 那一个版本。快照过期 ⇒ [`GateError::Stale`]，调用方重扫。
pub(super) fn game_of_instance(
    env: &HostEnv,
    instance: &InstanceSummary,
) -> Result<GameLayout, GateError> {
    game::Scan::locate(env, instance).map_err(GateError::Stale)
}

/// 某个根下的版本目录 `versions/<version_id>`（过四道闸）。`game` 必须是那个实例自己的根。
pub(super) fn version_dir_in(game: &GameLayout, version_id: &str) -> Result<PathBuf, GateError> {
    gated_child(&game.versions_dir(), version_id)
}

/// 删除动作开头先把清单读出来（M629 的 fail-closed 闸）。
///
/// 读不出来就判断不了「这个版本目录还有没有别的档案在用」。猜「没有」的代价是删掉另一个
/// 实例的存档 / 模组，所以这里返回 [`GateError::Refused`]，调用方**一个字节都不动**。
pub(super) fn profiles_or_refuse(env: &HostEnv) -> Result<ProfileList, GateError> {
    profiles_or_refuse_for(env, "删除", "无法确认版本目录是否还被别的实例共用")
}

/// 同 [`profiles_or_refuse`]，回执里的动作名与理由可变（M634 的复制也要先读清单算新 id）。
///
/// 读清单只有一个入口、一种失败档（Refused + 具名原文）；文案差异只是参数，不是第二份判据。
pub(super) fn profiles_or_refuse_for(
    env: &HostEnv,
    action: &str,
    why: &str,
) -> Result<ProfileList, GateError> {
    read_profiles(&env.layout)
        .map_err(|error| refused(format!("读实例清单失败，{why}，已取消{action}：{error}")))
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
                && same_root(env, target_game, profile.id.as_str(), &profile.version_id)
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
/// 成本（M636）：候选在 [`shared_names`] 里**先按 `version_id` 在内存里筛过**；同一个 (根, 版本)
/// 的 `ext-` id 唯一，所以每条版本最多再算 #根 次哈希——**不扫盘**。判据仍只有 `host/game` 的
/// 一份（`root_for` → `root_by_known_version`），不是本模块自己抄的「有哪些根、怎么去重」。
///
/// 为什么用 `root_for` 而不是 `game_for`：快照/档案手里已经有 `version_id`，`game_for` 却要
/// 先全根扫一遍才能反查。顺带更安全——那个版本若此刻不可登记，`game_for` 会回落配置根，把
/// 「另一个根里的同名版本」误判成同根或不同根；哈希定位不会回落。
fn same_root(env: &HostEnv, target_game: &GameLayout, id: &str, version_id: &str) -> bool {
    game::root_for(env, id, version_id).root() == target_game.root()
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
