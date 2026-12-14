//! 实例快照：`profiles.json` ∪ 盘上的 `versions/*` + 版本 JSON + 会话索引 + 实例设置
//! → [`crate::dto::InstanceSummary`]。
//!
//! 「磁贴上的每个字」都在这里翻译完：版本号取自继承链根、加载器取自版本 id（解析在
//! [`unlucky_core::game::loader`]，本文件只做 DTO 翻译）、最后游玩时间取自会话索引、
//! 隔离档位取自实例设置（缺省跟全局 `instances.mode`）。
//!
//! **列表是并集**（M273）：档案 + 盘上有清单但没有档案绑定的版本目录，见 [`instances`] 的文档。
//!
//! **根是多个**（M274）：配置的 `game_home` + 官方启动器的标准位置（`%APPDATA%\.minecraft` 等），
//! 规范化真实路径去重（[`roots`]）。每个自动发现的实例因此带**自己的根**——读版本清单、派生运行
//! 目录、列存档 / 模组都走 [`game_for`]，不全是 `env.game`。
//!
//! ## M679：拆成子模块（贴 400 行硬线）
//!
//! `catalog.rs` 是**纯搬移**：快照合成（[`instances`]）与磁贴字段（[`describe_version`] /
//! [`loader_from_id`] / [`isolation_of`] / `catalog::last_played`）整块搬过去，对外路径靠本文件的
//! `pub use` 保住。`run_dir.rs` 是 mods / saves 原本逐字重复的那段运行目录派生（唯一实现）。
//! 本文件只留「全局口径 / 档案懒创建 / 隔离档位 / 提示 / 根目录」这几件事。

use unlucky_core::game::install::instance::{
    read_instance_config, read_profiles, write_instance_config, write_profiles,
};
use unlucky_core::game::isolation::IsolationMode;
use unlucky_core::game::{GameLayout, InstanceProfile, ProfileId, ProfileList};

use crate::dto::{LoaderInfo, LoaderKind, NoticeLevel, NoticeView, ISOLATION_SWITCHED_CODE};

use super::env::HostEnv;

mod catalog;
mod discovered;
// M647：规则②③的只读发现（配置根同级目录 / exe 目录的 `.minecraft`）。`pub(super)` 让
// `host::env` 在构造环境时调一次；去重与来源分类仍归 `roots.rs`。
pub(super) mod discovery;
// M654：用户显式重扫时重跑发现并把结果换进 host（`RefreshInstances` 分支调用）。
pub(super) mod rediscover;
// M302：实例扫盘的代次账 + 去重闸门 + 后台线程入口（`host/mod.rs` 贴 400 行硬线，逻辑放这里）
mod refresh;
mod roots;
// M679：mods / saves 共用的运行目录派生（唯一实现，失败给码 + 参数）。
mod run_dir;

pub(super) use discovered::{base_mode, game_for};
// M505：`spawn_scan` **不再转出**——派线程的唯一入口是闸门（`refresh::CoreHost::refresh_instances`），
// 转出来就等于给「绕过闸门再起一条线程」留了一条路。
pub(super) use refresh::Scan;
pub(super) use run_dir::run_dir;

// M679：`catalog.rs` 的纯搬移导出（外部路径 `host::game::instances` 等逐字不变）。
pub use catalog::{describe_version, instances, isolation_of};

// 搬走的那几块留下的名字，`use super::*` 的用例还要用（这些只在测试构建里需要）。
#[cfg(test)]
use crate::dto::InstanceSummary;
#[cfg(test)]
use std::collections::BTreeMap;

use discovered::{display_name, external_version_of};

/// 版本 id → 加载器。
///
/// 解析本身**不在这里**：真相源是 [`unlucky_core::game::loader`]（生成端
/// `addon::loader::LoaderKind::version_id` 拼的是 `<mc>-<kind>-<loader>`，如
/// `1.20.4-fabric-0.16.5`）。本函数只做两件事：调 core 的解析、把 core 的种类翻成 DTO
/// 种类（`dto` 里不许出现 core 类型，翻译只能发生在 host 这条边界上）。
pub fn loader_from_id(version_id: &str) -> LoaderInfo {
    let parsed = unlucky_core::game::InstanceLoader::parse(version_id);
    LoaderInfo {
        kind: dto_kind(parsed.kind),
        version: parsed.version,
    }
}

/// core 的加载器种类 → DTO 种类。
///
/// **这里没有映射表**：种类由 core 的稳定 id 反查 DTO 词表得来（[`LoaderKind::parse`] →
/// `dto::LoaderKind::from_core`，全仓唯一那份 core↔DTO 映射）。M134 之前这里是七支手写 match，
/// M126 r3 复审实测过：core 加第八家、契约与 help 都补齐、**只在这一支写 `=> Vanilla`**，三个
/// crate 全绿（402 / 220 / 42）而磁贴静默显示「原版」——M122 修掉的用户可见 bug 复活。委派之后
/// **没有落笔处**：新种类必须先过 `dto::LoaderKind::from_core`（那边编不过就说明 DTO 还没决定怎么
/// 显示它），糊错的后果由 `dto::instances` 的 `loader_kind_ids_are_the_released_contract` 与本
/// 文件的 `every_core_loader_kind_reaches_the_tile_as_itself` 钉住。反查不到只能是 core 的
/// `as_str` 与 `parse` 自相矛盾（同一张宏表长出来，物理上做不到），真发生了就 panic：**不许**
/// 退回「原版」。
fn dto_kind(kind: unlucky_core::game::LoaderKind) -> LoaderKind {
    LoaderKind::parse(kind.as_str()).unwrap_or_else(|| {
        unreachable!(
            "core 的稳定 id `{}` 反查不到 DTO 种类：词表两边脱节了",
            kind.as_str()
        )
    })
}

/// 全局默认隔离档位（`instances.mode`；缺键/坏值按 D20 默认 `isolated`）。
pub fn global_mode(env: &HostEnv) -> IsolationMode {
    env.store()
        .doc()
        .effective_str("instances.mode")
        .and_then(IsolationMode::parse)
        .unwrap_or_default()
}

/// 读实例清单（文件缺失 = 空列表，不是错误）。
pub fn profiles(env: &HostEnv) -> ProfileList {
    read_profiles(&env.layout).unwrap_or_default()
}

/// **已知版本 id** 时解析实例所属的根（M636：**不扫 `versions/`**）。
///
/// 与 [`game_for`] 的判据同一份（`discovered::root_by_known_version` 用的就是 `external_instance_id`），
/// 差别只有成本来源：`game_for` 必须先全根扫一遍才知道有哪些版本，而调用方（快照条目 / 档案）
/// 手里已经有 `version_id`。非 `ext-` 档案、M273 老 `ext-` id、根已不在 —— 一律回落配置根，
/// 与 `game_for` 的回落相同。
pub(in crate::host) fn root_for(env: &HostEnv, id: &str, version_id: &str) -> GameLayout {
    discovered::root_by_known_version(env, id, version_id).unwrap_or_else(|| env.game.clone())
}

/// 单测：这个数据根上、**当前线程**跑过几次全根扫描（结构判据用，见 `discovered::scan_count`）。
#[cfg(test)]
pub(in crate::host) fn scans_on_current_thread(env: &HostEnv) -> usize {
    discovered::scan_count::on_current_thread(env.game.root())
}

/// 单测：把这个数据根的扫描计数清零（后台线程的计数不受影响，也不会被断言读走）。
#[cfg(test)]
pub(in crate::host) fn reset_scan_counter(env: &HostEnv) {
    discovered::scan_count::reset(env.game.root());
}

/// 拿实例的档案；外部实例（盘上有版本、没有档案）**就地补一条并落盘**。
///
/// 只在「用户第一次改这个实例」时才走到这里（[`set_isolation`] / 启动参数写回），于是
/// 「读」永远不写盘：`instances()` 合成视图、启动、改运行目录都不碰 `profiles.json`。
///
/// 幂等：同样的 `id` 第二次调用直接返回已落盘的那条，不会长出第二条。
///
/// # Errors
///
/// 档案既不存在、盘上也找不到对应版本时返回用户可读文案；读写 `profiles.json` 失败同样。
pub(super) fn ensure_profile(env: &HostEnv, id: &str) -> Result<InstanceProfile, String> {
    let mut list =
        read_profiles(&env.layout).map_err(|error| format!("读实例清单失败：{error}"))?;
    if let Some(existing) = list
        .profiles
        .iter()
        .find(|profile| profile.id.as_str() == id)
    {
        return Ok(existing.clone());
    }
    let Some((root, version_id)) = external_version_of(env, &list, id) else {
        return Err(format!("找不到实例 `{id}`"));
    };
    let profile = InstanceProfile {
        id: ProfileId::new(id),
        // 显示名与磁贴同源：别的根里的同名版本带上根路径，否则两条磁贴分不清（M274）。
        name: display_name(&root, &version_id),
        version_id,
        ..InstanceProfile::default()
    };
    list.profiles.push(profile.clone());
    write_profiles(&env.layout, &list).map_err(|error| format!("写实例清单失败：{error}"))?;
    Ok(profile)
}

/// 改实例隔离档位（写实例设置文件；不动任何数据）。
///
/// 外部实例（盘上有版本、还没有档案）**第一次**改档位时才懒创建档案并落盘
/// （[`ensure_profile`]）——在那之前，浏览列表不会在用户的盘上多出任何文件。
///
/// # Errors
///
/// 实例不存在、文件读不了/写不了时返回用户可读文案。
pub fn set_isolation(env: &HostEnv, id: &str, mode: &str) -> Result<(), String> {
    let parsed = IsolationMode::parse(mode)
        .ok_or_else(|| format!("未知隔离档位 `{mode}`（isolated / shared）"))?;
    let profile = ensure_profile(env, id)?;
    let mut config = read_instance_config(&env.layout, id)
        .map_err(|error| format!("读实例设置失败：{error}"))?
        .unwrap_or_else(|| {
            unlucky_core::game::install::instance::InstanceConfig::new(
                profile.id.as_str(),
                &profile.version_id,
            )
        });
    config.isolation = Some(match parsed {
        IsolationMode::Isolated => unlucky_core::game::install::instance::Isolation::Isolated,
        IsolationMode::Shared => unlucky_core::game::install::instance::Isolation::Shared,
    });
    write_instance_config(&env.layout, &config)
        .map(|_| ())
        .map_err(|error| format!("写实例设置失败：{error}"))
}

/// 启动前的切换检测：把 M30 的 `ModeChangeWarning` 翻成横幅通知。
///
/// 只在真启动时调用（会写 `lastModeChange.warned`，保证同一次切换只提示一次）。
pub fn mode_change_notice(env: &HostEnv, id: &str) -> Option<NoticeView> {
    let mut config = read_instance_config(&env.layout, id).ok()??;
    let warning = config.take_mode_change_warning()?;
    let _ = write_instance_config(&env.layout, &config);
    // M673：标题走稳定码；`body` 仍是 core 的透传原文（第二段）。M722 起 iced 侧把
    // `NoticesChanged` 画成实例页顶部的通知条（`pages/instances/notices.rs`）。
    Some(NoticeView::keyed(
        &format!("isolation:{id}"),
        NoticeLevel::Warn,
        ISOLATION_SWITCHED_CODE,
        Vec::new(),
        &warning.message(),
    ))
}

/// 建目录（数据根首次运行时）。
pub fn ensure_root(env: &HostEnv) {
    let _ = env.layout.ensure();
    let _ = std::fs::create_dir_all(env.game.root());
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_union;

/// M722：隔离写盘失败的 Error Toast、通知条同 id 去重。
#[cfg(test)]
mod tests_m722;

#[cfg(test)]
mod tests_multiroot;

#[cfg(test)]
mod tests_multiroot2;

#[cfg(test)]
mod tests_multiroot3;

// M647：规则②③（同级目录 / exe 便携）的纯函数与端到端用例
#[cfg(test)]
mod tests_discovery;

// M647：规则③ + 生产接线（`at_data_root`）用例，从 tests_discovery 拆出守 400 行
#[cfg(test)]
mod tests_discovery_wiring;

#[cfg(test)]
mod tests_source;
