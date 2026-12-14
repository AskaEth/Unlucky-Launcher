//! M634：复制实例（`versions/<version_id>` → 新版本目录，再登记新档案）。
//!
//! 文件地图：
//!
//! | 文件 | 装什么 |
//! |---|---|
//! | 本文件 | 命令入口、编排（规划 → 复制 → 设置 → 清单）、回滚与失败收据 |
//! | [`plan`] | 新 id / 新名 / 新版本 id 的确定性规划、档案克隆 |
//! | [`copy`] | 版本目录递归复制、清单 / jar 改名（「复制什么」的裁决全文在那边） |
//! | [`failure`] | 失败收据的稳定码 + 参数（M678） |
//!
//! ## 顺序与回滚（塔裁决：与 M629 的删除相反）
//!
//! 先把副本目录整个落完 → 再写 `config/instances/<id>.json` → 最后写 `profiles.json`。
//! 任一步失败都删掉副本目录（以及已写的设置文件）再报错：`profiles.json` 放最后，所以
//! 「档案在、目录半份」这个状态从未出现；原实例与清单里其它条目一个字节不变。
//!
//! ## 不支持：盘上发现的实例（`ext-` 前缀）
//!
//! 它们的身份是 `(根, 版本)` 的哈希（`host/game/discovered.rs`），新 id 加上后缀就反查不到根，
//! 磁贴会按配置根解析 ⇒ 说「文件缺失」。所以**拒绝**而不是造一条坏档案。
//!
//! ## M678：失败只交码 + 参数
//!
//! 每一条失败都带 ASCII 稳定码（[`crate::dto::INSTANCE_REASON_CODES`]）与模板参数，句子逐字住在
//! `crates/i18n/src/catalog/toast.rs` 链尾；presenter 不再拼中文。三条**组合式**旧句按
//! 「一句话 = 一个 key」拆开（见 [`failure`]）：闸门失败直接透传 `GateError::reason()`；
//! `复制失败（{原因}）；{回滚结论}` 拆成主因 Toast + 回滚结论 Toast（`副本已回滚` 是 Info，
//! `副本回滚失败…` 是 Error）。

use std::path::Path;

use unlucky_core::game::install::instance::{
    read_instance_config, write_instance_config, write_profiles, InstanceConfig,
};

use crate::dto::{is_discovered_instance, Reason};
use crate::toast::{ToastKind, DUPLICATED_CODE, DUPLICATE_WHILE_RUNNING_CODE};

use super::super::env::HostEnv;
use super::gates::{find_instance, game_of, version_dir_in};
use super::pretty::display_path;
use super::sharing::{profiles_or_refuse_for, ProfilesAction};
use super::CoreHost;

mod copy;
mod failure;
mod plan;

use self::copy::copy_version_tree;
use self::plan::{plan_copy, retarget_profile};

/// 复制过程的可注入检查点：每个**文件**落盘之前调用一次；返回 `Err` 即中止。
///
/// 生产路径传 [`no_injection`]；用例借它模拟写盘失败（回滚用例）。
pub(super) type Checkpoint<'a> = &'a mut dyn FnMut(&Path) -> Result<(), Reason>;

/// 生产检查点：什么都不拦。
pub(super) fn no_injection(_: &Path) -> Result<(), Reason> {
    Ok(())
}

/// 一次复制的结论（用例断言 id / 名字 / 版本 id 用；Toast 只用 [`Duplicated::name`]）。
#[derive(Debug)]
pub(super) struct Duplicated {
    /// 新档案 id（`<原 id>-copy…`）。
    pub(super) id: String,
    /// 新展示名（`<原名> (副本…)`）。
    pub(super) name: String,
    /// 新版本 id（`<原 version_id>-copy…`）。
    pub(super) version_id: String,
}

/// 一次复制失败的收据：主因 + 可选回滚结论（M678）。
///
/// 旧句 `复制失败（{原因}）；{回滚结论}` 按「一句话 = 一个 key」拆成两条 Toast：主因是复制步骤
/// 自己的句子，回滚结论另起一条。早于动盘的失败（闸门 / 清单缺失 / 规划）没有回滚结论。
#[derive(Debug)]
pub(super) struct CopyFailure {
    /// 失败本身（Error Toast）。
    pub(super) primary: Reason,
    /// 已经动过盘时的回滚结论：`Done` = Info，`Failed` = Error。
    ///
    /// 装箱只为压 `Result` 的 `Err` 体积（clippy `result_large_err`）；回滚结论本来就只在失败
    /// 且动过盘时出现，一次分配无足轻重。
    pub(super) rollback: Option<Box<Rollback>>,
}

impl CopyFailure {
    /// 还没动盘的失败：只有主因。
    fn only(primary: Reason) -> Self {
        Self {
            primary,
            rollback: None,
        }
    }

    /// 动过盘、已经尝试回滚的失败。
    fn with_rollback(primary: Reason, rollback: Rollback) -> Self {
        Self {
            primary,
            rollback: Some(Box::new(rollback)),
        }
    }
}

/// 半份副本的回滚结论（M678：从组合句拆出来，单独上屏）。
#[derive(Debug)]
pub(super) enum Rollback {
    /// 副本已删干净。
    Done(Reason),
    /// 删不干净：用户要手动清理（Error）。
    Failed(Reason),
}

impl CoreHost {
    /// `AppCommand::DuplicateInstance` 的实现体。
    pub(in crate::host) fn duplicate_instance(&mut self, id: &str) {
        // 与删除 / 模组写操作同款判据：Windows 上进程正持有文件，读拷贝会撞共享冲突；
        // 就算读得动，拷到的是写了一半的存档。
        if self.in_flight(id) {
            self.toast_keyed(ToastKind::Warn, DUPLICATE_WHILE_RUNNING_CODE, Vec::new());
            return;
        }
        let mut checkpoint = no_injection;
        match duplicate(&self.env, id, &mut checkpoint) {
            Ok(copy) => {
                unlucky_core::launch::launcher_log::record(
                    "duplicate",
                    &format!(
                        "复制实例 {id} → {}（版本目录 versions/{}）",
                        copy.id, copy.version_id
                    ),
                );
                self.toast_keyed(
                    ToastKind::Success,
                    DUPLICATED_CODE,
                    vec![("name".to_string(), copy.name)],
                );
                self.refresh_instances();
            }
            Err(failure) => {
                self.toast_keyed_reason(ToastKind::Error, &failure.primary);
                if let Some(rollback) = failure.rollback {
                    match *rollback {
                        Rollback::Done(reason) => {
                            self.toast_keyed_reason(ToastKind::Info, &reason);
                        }
                        Rollback::Failed(reason) => {
                            self.toast_keyed_reason(ToastKind::Error, &reason);
                        }
                    }
                }
            }
        }
    }
}

/// 复制的实现体（`checkpoint` 给用例注入写盘失败）。
pub(super) fn duplicate(
    env: &HostEnv,
    id: &str,
    checkpoint: Checkpoint<'_>,
) -> Result<Duplicated, CopyFailure> {
    if is_discovered_instance(id) {
        return Err(CopyFailure::only(failure::discovered()));
    }
    // M629 的 fail-closed 闸：读不出清单就判不了新 id / 新名是否可用，一个字节都不动。
    let mut profiles = profiles_or_refuse_for(env, ProfilesAction::Copy)
        .map_err(|error| CopyFailure::only(error.reason()))?;
    let instance = find_instance(env, id).map_err(|error| CopyFailure::only(error.reason()))?;
    let Some(profile) = profiles
        .profiles
        .iter()
        .find(|profile| profile.id.as_str() == id)
        .cloned()
    else {
        return Err(CopyFailure::only(failure::not_in_profiles(id)));
    };
    let game = game_of(env, &instance);
    // 闸门失败直接透传 `GateError` 的码 + 参数（M678：不再套「版本目录不可用，已取消复制：」）。
    let source = version_dir_in(&game, &instance.version_id)
        .map_err(|error| CopyFailure::only(error.reason()))?;
    let manifest = game.version_json(&instance.version_id);
    if !manifest.is_file() {
        return Err(CopyFailure::only(failure::manifest_missing(display_path(
            &manifest,
        ))));
    }
    let source_config = read_instance_config(&env.layout, id)
        .map_err(|error| CopyFailure::only(failure::config_read_failed(&error)))?;

    let (plan, target) = plan_copy(&profiles, &instance, &game).map_err(CopyFailure::only)?;

    // ① 副本目录整个落完（含清单 / jar 改名）；失败或之后任何一步失败都删掉它。
    if let Err(primary) = copy_version_tree(
        &source,
        &target,
        &instance.version_id,
        &plan.version_id,
        checkpoint,
    ) {
        return Err(CopyFailure::with_rollback(primary, rollback(&target)));
    }

    // ② 新实例设置：原档原样克隆、只换 id / version_id；没有设置文件就按「跟随全局」建。
    let mut config = source_config
        .unwrap_or_else(|| InstanceConfig::new(plan.id.clone(), plan.version_id.clone()));
    config.id.clone_from(&plan.id);
    config.version_id.clone_from(&plan.version_id);
    // 切换历史属于原实例（探针数的是原目录两侧），新实例从「没切过」开始。
    config.last_mode_change = None;
    let config_path = match write_instance_config(&env.layout, &config) {
        Ok(path) => path,
        Err(error) => {
            return Err(CopyFailure::with_rollback(
                failure::write_config_failed(&error),
                rollback(&target),
            ));
        }
    };

    // ③ 最后才写档案：写不回去就把副本 + 设置文件一起撤掉，不留半登记状态。
    let created_at =
        unlucky_core::launch::time::format_rfc3339_millis(unlucky_core::launch::time::now());
    let profile = retarget_profile(&profile, &plan, &created_at);
    let new_id = profile.id.as_str().to_string();
    let new_name = profile.name.clone();
    let new_version_id = profile.version_id.clone();
    profiles.upsert(profile);
    if let Err(error) = write_profiles(&env.layout, &profiles) {
        let _ = std::fs::remove_file(&config_path);
        return Err(CopyFailure::with_rollback(
            failure::write_profiles_failed(&error),
            rollback(&target),
        ));
    }
    Ok(Duplicated {
        id: new_id,
        name: new_name,
        version_id: new_version_id,
    })
}

/// 第 n 份副本的展示名：`原名 (副本)`、`原名 (副本2)`…（序号在括号里，不挂在括号后面）。
fn copy_name(base: &str, n: u32) -> String {
    if n <= 1 {
        format!("{base} (副本)")
    } else {
        format!("{base} (副本{n})")
    }
}

/// 删掉半份副本；返回回滚结论（失败时如实说「回滚失败」，不谎称已回滚）。
fn rollback(target: &Path) -> Rollback {
    match std::fs::remove_dir_all(target) {
        Ok(()) => Rollback::Done(failure::rolled_back()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Rollback::Done(failure::rolled_back())
        }
        Err(error) => Rollback::Failed(failure::rollback_failed(&error, display_path(target))),
    }
}
