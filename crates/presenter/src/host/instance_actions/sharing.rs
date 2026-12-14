//! M629 / M676：实例删除前的**清单与共用判定**（从 `gates.rs` 拆出守 400 行）。
//!
//! ## 共用版本目录
//!
//! 判据是「同根 + 同 `version_id`」：`1.20.1` 可以同时存在于配置根与官方启动器的根，那是两个
//! 实例、两份数据——只比 `version_id` 会让删外部实例变成空操作，回执还会谎称本地档案共用它
//! （M629 r1 P2-1）。
//!
//! ## M676：失败只交码 + 参数
//!
//! 清单读 / 写失败的句子逐字住在 `crates/i18n/src/catalog/toast.rs` 链尾；本模块只给
//! [`crate::dto::Reason`]（码 + `{reason}`），不再拼中文。版本目录已删、清单没写回时的
//! 「版本目录已删除，但{原因}」是另一条组合码——`Catalog::render` 不做嵌套渲染，所以两种
//! 内外组合各立一条完整句子。

use unlucky_core::game::install::instance::{read_profiles, write_profiles};
use unlucky_core::game::{GameLayout, ProfileId, ProfileList};

use crate::dto::{
    InstanceSummary, Reason, DELETE_PROFILES_READ_FAILED_AFTER_DIR_CODE,
    DELETE_PROFILES_READ_FAILED_CODE, DELETE_PROFILES_WRITE_FAILED_AFTER_DIR_CODE,
    DELETE_PROFILES_WRITE_FAILED_CODE, GATE_PROFILES_UNREADABLE_COPY_CODE,
    GATE_PROFILES_UNREADABLE_DELETE_CODE,
};

use super::super::env::HostEnv;
use super::super::game;
use super::gates::{refused_with_prose, GateError};
use super::reason;

/// 删除动作开头先把清单读出来（M629 的 fail-closed 闸）。
///
/// 读不出来就判断不了「这个版本目录还有没有别的档案在用」。猜「没有」的代价是删掉另一个
/// 实例的存档 / 模组，所以这里返回 [`GateError::Refused`]，调用方**一个字节都不动**。
pub(super) fn profiles_or_refuse(env: &HostEnv) -> Result<ProfileList, GateError> {
    profiles_or_refuse_for(env, ProfilesAction::Delete)
}

/// 读清单失败时回执里的动作（M634 的复制也要先读清单算新 id）。
///
/// M676：动作名与理由不再是调用方拼的中文，而是各自一条稳定码 + 目录模板——英文界面上不会
/// 出现「中文的 why / action 嵌在英文句子里」。
#[derive(Debug, Clone, Copy)]
pub(super) enum ProfilesAction {
    /// 删除实例。
    Delete,
    /// 复制实例。
    Copy,
}

impl ProfilesAction {
    fn code(self) -> &'static str {
        match self {
            Self::Delete => GATE_PROFILES_UNREADABLE_DELETE_CODE,
            Self::Copy => GATE_PROFILES_UNREADABLE_COPY_CODE,
        }
    }
}

/// 同 [`profiles_or_refuse`]，失败码随动作变（删除 / 复制各一句，见 [`ProfilesAction`]）。
///
/// 读清单只有一个入口、一种失败档（Refused + 码 + `{reason}`）；文案差异只是码，不是第二份判据。
pub(super) fn profiles_or_refuse_for(
    env: &HostEnv,
    action: ProfilesAction,
) -> Result<ProfileList, GateError> {
    read_profiles(&env.layout).map_err(|error| {
        let (code, args) = reason::reason_args(action.code(), reason::game(&error));
        refused_with_prose(code, action.code(), args)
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

/// 把档案从 `profiles.json` 移除失败的两档（M676：读 / 写分开，句子在 i18n）。
///
/// 没有这条档案 = 成功（自动发现的实例本来就没有）。读/写失败时把错误原文交出去——调用方决定
/// 回执与是否刷新。文案保持中性：共用版本目录时**目录没删**，调用方不能照搬「目录已删除」。
#[derive(Debug)]
pub(super) enum RemoveProfileError {
    /// 读 `profiles.json` 失败（参数 `{reason}`）。
    Read(Option<String>),
    /// 写 `profiles.json` 失败（参数 `{reason}`）。
    Write(Option<String>),
}

impl RemoveProfileError {
    /// 目录还在时的回执（共用 / 清理残留两条路径）。
    pub(super) fn reason(&self) -> Reason {
        match self {
            Self::Read(reason) => self.keyed(DELETE_PROFILES_READ_FAILED_CODE, reason),
            Self::Write(reason) => self.keyed(DELETE_PROFILES_WRITE_FAILED_CODE, reason),
        }
    }

    /// 版本目录**已经删掉、清单没写回**时的回执：M673 外层句「版本目录已删除，但{原因}」的组合形态。
    pub(super) fn reason_after_dir_removal(&self) -> Reason {
        match self {
            Self::Read(reason) => self.keyed(DELETE_PROFILES_READ_FAILED_AFTER_DIR_CODE, reason),
            Self::Write(reason) => self.keyed(DELETE_PROFILES_WRITE_FAILED_AFTER_DIR_CODE, reason),
        }
    }

    fn keyed(&self, code: &'static str, reason: &Option<String>) -> Reason {
        let (final_code, args) = reason::reason_args(code, reason.clone());
        reason::keyed(final_code, code, args)
    }
}

/// 把档案从 `profiles.json` 移除；返回 `true` = 清单里确实有它（被删了）。
pub(super) fn remove_profile(env: &HostEnv, id: &str) -> Result<bool, RemoveProfileError> {
    let mut list = read_profiles(&env.layout)
        .map_err(|error| RemoveProfileError::Read(reason::game(&error)))?;
    if list.remove(&ProfileId::new(id)).is_none() {
        return Ok(false);
    }
    write_profiles(&env.layout, &list)
        .map_err(|error| RemoveProfileError::Write(reason::game(&error)))?;
    Ok(true)
}
