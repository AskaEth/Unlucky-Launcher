//! M625：实例目录的两个命令（打开文件夹 / 删除实例）。
//!
//! 文件地图：
//!
//! | 文件 | 装什么 |
//! |---|---|
//! | 本文件 | 两条命令（`open_instance_folder` / `delete_instance`）、重入闸、`reset_pairs` |
//! | [`gates`] | 四道路径闸门 + 实例解析 + 引用检查 + `profiles.json` 清理 |
//! | `tests.rs` | 闸门（含可注入判据）、重入回执、P2-1 残留清理、shared 哨兵、列表层面判据 |
//! | `tests_sharing.rs` | M629：共用版本目录只移除本条、读清单失败 fail-closed |
//!
//! ## 共用版本目录（M629，数据丢失级）
//!
//! 同一 `version_id` **可以**被两条档案共用（`register_with` 的去重键是 `version_id && name`，
//! 两条档案 id 不同、版本相同即可共存），而 `isolated` 档的运行目录正是
//! `versions/<version_id>` ⇒ 两条档案共用同一份 mods / saves / config。所以删除前必须先查引用。
//! 判据是「同根 + 同 `version_id`」：`1.20.1` 可以同时存在于配置根与官方启动器的根，那是两个
//! 实例、两份数据——只比 `version_id` 会让删外部实例变成空操作，回执还会谎称本地档案共用它
//! （M629 r1 P2-1）。删除前先查引用的三条分支：
//!
//! - **有别的档案引用** ⇒ 只移除本条档案，版本目录**一个字节都不动**；Warn 回执点名还在用的
//!   实例、给出「要彻底删除请先处理另一个实例，或手动清理该目录」的入口；
//! - **没别人引用** ⇒ 照旧删目录 + 移档案（这条独占路径由 [`tests`] 的
//!   `deleting_an_instance_removes_it_from_the_snapshot` 钉住，防止修成「永远不删文件」）；
//! - **清单读不出来** ⇒ [`gates::profiles_or_refuse`] 直接 Refused，命令**不删任何文件**；
//!   用户看到「读实例清单失败，无法确认……已取消删除」——不猜「没有别人引用」。
//!
//! ## 删除的顺序与失败恢复（复审 P2-1）
//!
//! 正常路径：**先删 `versions/<version_id>`、再写 `profiles.json`**。反序会在删目录失败时留下
//! 「档案没了、目录还在」的僵尸，所以不选。
//!
//! 失败恢复有两条，**都已实现**：
//!
//! - 目录删掉、`write_profiles` 失败 ⇒ Error Toast 说清「版本目录已删除，但实例清单写不回去」；
//!   列表里那一条会画「文件缺失」。
//! - 用户再点一次删除（或目录本来就是手动删掉的）：闸门给 [`GateError::Missing`]，命令**仍会**
//!   去清 `profiles.json`，成功回执是「已清理残留清单项」。这正是旧实现缺的那一半——以前
//!   `gated_child` 的「目录不存在」直接 return，永远走不到清档案。
//!
//! 目录被**闸门拒绝**（`..` / 符号链接 / 非直接子目录 / 读元数据失败）时保持硬拒绝，不动盘。
//!
//! ## 重入闸
//!
//! 进程内 `Mutex<BTreeSet<String>>` + RAII guard（`Drop` 释放，panic 也释放）；今天 dispatch 是
//! 同步的，它是纵深防御，拒绝条目有具名回执。

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use crate::dto::InstanceSummary;
use crate::toast::ToastKind;

use self::gates::{
    find_instance, game_of, profiles_or_refuse, remove_profile, shared_names, version_dir_in,
    version_dir_of, GateError,
};
use super::CoreHost;

mod gates;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_sharing;

/// 正在删除的实例 id（重入闸，见模块文档）。
static DELETING: LazyLock<Mutex<BTreeSet<String>>> = LazyLock::new(|| Mutex::new(BTreeSet::new()));

/// 「我在删这个实例」的 RAII 标记。
struct Deleting(String);

/// 登记一次删除；同一个 id 已在删 ⇒ 具名拒绝。
fn begin_delete(id: &str) -> Result<Deleting, String> {
    let mut set = DELETING.lock().unwrap_or_else(|poison| poison.into_inner());
    if !set.insert(id.to_string()) {
        return Err(format!("实例 {id} 正在删除中"));
    }
    Ok(Deleting(id.to_string()))
}

impl Drop for Deleting {
    fn drop(&mut self) {
        let mut set = DELETING.lock().unwrap_or_else(|poison| poison.into_inner());
        set.remove(&self.0);
    }
}

impl CoreHost {
    /// `AppCommand::OpenInstanceFolder` 的实现体。
    ///
    /// 打开的是**版本目录** `versions/<version_id>`（实例自己的文件夹）；平台打开器由 core 决定
    /// （Windows / macOS / Linux 各一条），这里不出现 `explorer` 字面量。失败给 Toast。
    pub(super) fn open_instance_folder(&mut self, id: &str) {
        let outcome = find_instance(&self.env, id).and_then(|instance| {
            let dir = version_dir_of(&self.env, &instance)?;
            unlucky_core::platform::opener::open_dir(&dir)
                .map_err(|reason| GateError::Refused(format!("打开实例目录失败：{reason}")))
        });
        if let Err(error) = outcome {
            self.toast(ToastKind::Error, error.message());
        }
    }

    /// `AppCommand::DeleteInstance` 的实现体（破坏性；顺序与失败恢复见模块文档）。
    pub(super) fn delete_instance(&mut self, id: &str) {
        let Ok(_guard) = begin_delete(id) else {
            self.toast(ToastKind::Warn, format!("实例 {id} 正在删除中"));
            return;
        };
        if self.in_flight(id) {
            self.toast(ToastKind::Warn, "游戏正在运行，先退出再删除");
            return;
        }
        // M629：引用关系必须**先**问清楚。读不出来就拒绝删除（fail-closed），不猜「没有别人引用」。
        let profiles = match profiles_or_refuse(&self.env) {
            Ok(profiles) => profiles,
            Err(error) => {
                self.toast(ToastKind::Error, error.message());
                return;
            }
        };
        let instance = match find_instance(&self.env, id) {
            Ok(instance) => instance,
            Err(error) => {
                self.toast(ToastKind::Error, error.message());
                return;
            }
        };
        // 引用判定要用**实例自己那个根**：`1.20.1` 可以同时存在于配置根与官方根，那是两个实例。
        let target_game = game_of(&self.env, &instance);
        let sharers = shared_names(&self.env, &profiles, &instance, &target_game);
        match version_dir_in(&target_game, &instance.version_id) {
            // 共用版本目录：只移除本条档案，文件是另一个实例的数据，一个字节都不动。
            Ok(dir) if !sharers.is_empty() => match remove_profile(&self.env, id) {
                Ok(_) => {
                    self.toast(ToastKind::Warn, shared_notice(&instance, &sharers, &dir));
                    self.refresh_instances();
                }
                Err(reason) => self.toast(ToastKind::Error, reason),
            },
            Ok(dir) => {
                if let Err(error) = std::fs::remove_dir_all(&dir) {
                    self.toast(
                        ToastKind::Error,
                        format!("删除版本目录失败（{}）：{error}", dir.display()),
                    );
                    return;
                }
                if let Err(reason) = remove_profile(&self.env, id) {
                    // 目录已删、清单没写回去：如实回执 + 仍刷新（列表里会画「文件缺失」）。
                    // 用户再点一次会走下面的 `Missing` 分支，把清单那一半清掉（P2-1）。
                    self.toast(ToastKind::Error, format!("版本目录已删除，但{reason}"));
                    self.refresh_instances();
                    return;
                }
                self.toast(
                    ToastKind::Success,
                    format!("已删除实例「{}」", instance.name),
                );
                self.refresh_instances();
            }
            // 目录已经不在了（上次删目录成功 / 用户手删）：只要清单里还有这条档案就清掉它。
            Err(GateError::Missing(_)) => match remove_profile(&self.env, id) {
                Ok(true) => {
                    self.toast(ToastKind::Info, "已清理残留清单项（版本目录已不存在）");
                    self.refresh_instances();
                }
                Ok(false) => self.toast(ToastKind::Warn, "版本目录不存在，清单里也没有这条实例"),
                Err(reason) => self.toast(ToastKind::Error, reason),
            },
            Err(GateError::Refused(reason)) => self.toast(ToastKind::Error, reason),
        }
    }
}

// ------------------------------------------------------------------ 共用版本目录的回执

/// M629：共用版本目录时的 Warn 回执。
///
/// 三件事缺一不可：①说清「只移除了本条」而不是「已删除」；②点名还在共用它的实例；
/// ③给出**手动清理的入口**（先处理另一个实例，或按路径自己清）。
fn shared_notice(instance: &InstanceSummary, sharers: &[String], dir: &Path) -> String {
    format!(
        "已只移除本条档案（「{}」）：另一个实例（{}）共用版本目录 {}，文件已保留。要彻底删除请先处理另一个实例，或手动清理该目录",
        instance.name,
        sharers.join("、"),
        dir.display()
    )
}

// ------------------------------------------------------------------ 设置重置的小工具

/// M625：schema 键 → `(键, 出厂值原文)`（`ResetSettings` 的唯一翻译点；住这里只因 `dispatch.rs`
/// 贴 400 行硬线）。只做「默认值 → 字符串」，写盘 / `apply_tuning` / 快照回流全在 `SetSetting` 分支；
/// 不认识的键、数组 / 对象等非标量默认值一律跳过（不动盘）。
pub(super) fn reset_pairs(keys: &[String]) -> Vec<(String, String)> {
    let schema = unlucky_core::setting::keys::launcher_schema();
    keys.iter()
        .filter_map(|key| match schema.default_value(key)? {
            serde_json::Value::String(text) => Some((key.clone(), text.clone())),
            value if value.is_boolean() || value.is_number() => {
                Some((key.clone(), value.to_string()))
            }
            _ => None,
        })
        .collect()
}
