//! M625 / M634：实例目录的三条命令（打开文件夹 / 删除实例 / 复制实例）。
//!
//! 文件地图：
//!
//! | 文件 | 装什么 |
//! |---|---|
//! | 本文件 | 两条命令（`open_instance_folder` / `delete_instance`）、重入闸、`reset_pairs` |
//! | [`gates`] | 四道路径闸门 + 待建路径闸门 + 实例解析（M676 加 `code()` / `args()`） |
//! | [`sharing`] | 删除前的引用检查 + `profiles.json` 清理（M629；M676 从 gates 拆出守 400 行） |
//! | [`duplicate`] | M634：复制实例（递归复制版本目录、改名清单 / jar、确定性新 id / 新名、回滚） |
//! | [`pretty`] | M637：展示用路径（去掉 Windows 的 `\\?\` / `\\?\UNC\` 前缀；路径本身不动） |
//! | `tests.rs` | 闸门（含可注入判据）、重入回执、P2-1 残留清理、shared 哨兵、列表层面判据 |
//! | `tests_pretty.rs` | M637：三条展示判据（带前缀 / UNC / 非 Windows 原样） |
//! | `tests_sharing.rs` | M629：共用版本目录只移除本条、读清单失败 fail-closed |
//! | `tests_reason.rs` | M676：闸门 / 清单失败的稳定码 + 参数（中文逐字渲染在 app-iced） |
//! | `tests_duplicate.rs` | M634：复制成功 / isolated 运行目录 / `-copy2` / 写盘失败回滚 / shared 哨兵 |
//! | `tests_duplicate_reasons.rs` | M678：复制失败的稳定码 + 参数（主因 / 回滚 / 闸门透传 / 回执带 key） |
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
//! - **没别人引用** ⇒ 照旧删目录 + 移档案（这条独占路径由 `tests` 的
//!   `deleting_an_instance_removes_it_from_the_snapshot` 钉住，防止修成「永远不删文件」）；
//! - **清单读不出来** ⇒ [`sharing::profiles_or_refuse`] 直接 Refused，命令**不删任何文件**；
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
//!
//! ## M636：点击不再全根扫盘
//!
//! 改前每次点击要**两轮**全根扫描：`find_instance` 的 `game::instances` 一轮，`game_for`
//! 的 `Found::scan` 再一轮。合成夹具（200 版本 × 2 根 + 5 档案）release 实测：打开解析段
//! 511–599 ms、删除解析段 488–572 ms；改后同一夹具 0.3–0.6 ms（结构判据见 `tests_scanoff`）。现在：
//!
//! - 实例条目读 `CoreHost::published`（界面拿到的那一份快照）——零扫描；
//! - 根走 `Scan::locate`：档案读一次 `profiles.json`、`ext-` 按 (根, 版本) 哈希定位后只
//!   `inspect` 那一个版本——零 `versions/` 全扫；
//! - 引用检查的「同不同根」走 `game::root_for`（哈希），同样不扫盘。
//!
//! **同步面没有变**：没有引入异步解析 / 预取线程，删除仍在同一个 `dispatch` 拍里做完。二次确认
//! 在 UI 层（`app-iced` 的 `dialog`），确认后到真正删之间**没有新窗口**——用户在确认框里看到的
//! `versions/<id>` 就是这里过闸后删掉的那个（快照过期会被 `Scan::locate` 先拒掉并重扫）。
//! `sharing::profiles_or_refuse` 仍排在任何删除之前（fail-closed），失败恢复 / 回滚顺序一字未动。
//!
//! 首份快照还没落地时（冷启动，界面也没有可点的磁贴）退回旧的同步解析，只影响那一个边角。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use crate::dto::InstanceSummary;
use crate::toast::{
    ToastKind, DELETED_CODE, DELETE_CLEANED_STALE_CODE, DELETE_DIR_FAILED_CODE,
    DELETE_NOTHING_TO_CLEAN_CODE, DELETE_WHILE_RUNNING_CODE, DELETING_IN_PROGRESS_CODE,
    SHARED_REMOVED_CODE,
};

use self::gates::{game_of_instance, instance_in_snapshot, version_dir_in, GateError};
use self::pretty::display_path;
use self::sharing::{profiles_or_refuse, remove_profile, shared_names};
use super::env::HostEnv;
use super::CoreHost;

mod duplicate;
mod gates;
mod pretty;
mod reason;
mod sharing;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_duplicate;
#[cfg(test)]
mod tests_duplicate_reasons;
#[cfg(test)]
mod tests_pretty;
#[cfg(test)]
mod tests_reason;
#[cfg(test)]
mod tests_scanoff;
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
        match resolve_instance_dir(&self.env, &self.published, id) {
            Ok(dir) => {
                if let Err(error) = unlucky_core::platform::opener::open_dir(&dir) {
                    // M690：core 的 `OpenError` 自带码 + 参数；句子在 i18n 目录，不再把中文塞进
                    // `{reason}`（改前是 `OPEN_FOLDER_FAILED_CODE` + `error.to_string()`）。
                    let reason = crate::dto::Reason::from(&error);
                    self.toast_keyed_reason(ToastKind::Error, &reason);
                }
            }
            // 快照过期 ⇒ 顺手重扫（磁贴才会消失）；闸门拒绝只回执、不动盘。
            Err(error) => self.refuse(error),
        }
    }

    /// `AppCommand::DeleteInstance` 的实现体（破坏性；顺序与失败恢复见模块文档）。
    pub(super) fn delete_instance(&mut self, id: &str) {
        let Ok(_guard) = begin_delete(id) else {
            self.toast_keyed(
                ToastKind::Warn,
                DELETING_IN_PROGRESS_CODE,
                vec![("id".to_string(), id.to_string())],
            );
            return;
        };
        if self.in_flight(id) {
            self.toast_keyed(ToastKind::Warn, DELETE_WHILE_RUNNING_CODE, Vec::new());
            return;
        }
        // M629：引用关系必须**先**问清楚。读不出来就拒绝删除（fail-closed），不猜「没有别人引用」。
        let profiles = match profiles_or_refuse(&self.env) {
            Ok(profiles) => profiles,
            Err(error) => {
                self.toast_keyed_reason(ToastKind::Error, &error.reason());
                return;
            }
        };
        let instance = match instance_in_snapshot(&self.env, &self.published, id) {
            Ok(instance) => instance,
            Err(error) => {
                self.refuse(error);
                return;
            }
        };
        // 引用判定要用**实例自己那个根**：`1.20.1` 可以同时存在于配置根与官方根，那是两个实例。
        let target_game = match game_of_instance(&self.env, &instance) {
            Ok(game) => game,
            Err(error) => {
                self.refuse(error);
                return;
            }
        };
        let sharers = shared_names(&self.env, &profiles, &instance, &target_game);
        match version_dir_in(&target_game, &instance.version_id) {
            // 共用版本目录：只移除本条档案，文件是另一个实例的数据，一个字节都不动。
            Ok(dir) if !sharers.is_empty() => match remove_profile(&self.env, id) {
                Ok(_) => {
                    self.toast_keyed(
                        ToastKind::Warn,
                        SHARED_REMOVED_CODE,
                        shared_args(&instance, &sharers, &dir),
                    );
                    self.refresh_instances();
                }
                Err(reason) => {
                    self.toast_keyed_reason(ToastKind::Error, &reason.reason());
                }
            },
            Ok(dir) => {
                if let Err(error) = std::fs::remove_dir_all(&dir) {
                    let (code, args) = reason::path_args(
                        DELETE_DIR_FAILED_CODE,
                        reason::path(&display_path(&dir)),
                        reason::io(&error),
                    );
                    self.toast_keyed_reason(
                        ToastKind::Error,
                        &reason::keyed(code, DELETE_DIR_FAILED_CODE, args),
                    );
                    return;
                }
                if let Err(reason) = remove_profile(&self.env, id) {
                    // 目录已删、清单没写回去：如实回执 + 仍刷新（列表里会画「文件缺失」）。
                    // 用户再点一次会走下面的 `Missing` 分支，把清单那一半清掉（P2-1）。
                    self.toast_keyed_reason(ToastKind::Error, &reason.reason_after_dir_removal());
                    self.refresh_instances();
                    return;
                }
                self.toast_keyed(
                    ToastKind::Success,
                    DELETED_CODE,
                    vec![("name".to_string(), instance.name.clone())],
                );
                self.refresh_instances();
            }
            // 目录已经不在了（上次删目录成功 / 用户手删）：只要清单里还有这条档案就清掉它。
            Err(GateError::Missing(_)) => match remove_profile(&self.env, id) {
                Ok(true) => {
                    self.toast_keyed(ToastKind::Info, DELETE_CLEANED_STALE_CODE, Vec::new());
                    self.refresh_instances();
                }
                Ok(false) => {
                    self.toast_keyed(ToastKind::Warn, DELETE_NOTHING_TO_CLEAN_CODE, Vec::new())
                }
                Err(reason) => {
                    self.toast_keyed_reason(ToastKind::Error, &reason.reason());
                }
            },
            Err(error) => self.refuse(error),
        }
    }

    /// 解析 / 闸门失败的统一回执：Toast 一句人读原因；**快照过期**再加一趟后台重扫。
    ///
    /// 为什么重扫只给 `Stale`：闸门拒绝（越界 / 符号链接 / 缺目录）重扫也解决不了，扫了只是噪音。
    fn refuse(&mut self, error: GateError) {
        // M679：`StaleReason` 是 `Scan::locate` 透传的复核失败——语义与 `Stale` 相同（快照过期）。
        let stale = matches!(error, GateError::Stale(_) | GateError::StaleReason(_));
        self.toast_keyed_reason(ToastKind::Error, &error.reason());
        if stale {
            self.refresh_instances();
        }
    }
}

/// 「打开文件夹」的解析段：快照条目 → 它自己的根 → `versions/<version_id>`（四道闸）。
///
/// 与命令本体分开只为让用例能量它而不真拉起平台打开器。M636 起**零全根扫描**：条目从
/// `CoreHost::published` 取，根走 `Scan::locate`（单实例复核 + 哈希定位）。
fn resolve_instance_dir(
    env: &HostEnv,
    snapshot: &[InstanceSummary],
    id: &str,
) -> Result<PathBuf, GateError> {
    let instance = instance_in_snapshot(env, snapshot, id)?;
    let game = game_of_instance(env, &instance)?;
    version_dir_in(&game, &instance.version_id)
}

// ------------------------------------------------------------------ 共用版本目录的回执

/// M629：共用版本目录时的 Warn 回执参数（M673 起句子在 i18n 目录，`SHARED_REMOVED_CODE`）。
///
/// 三件事缺一不可：①说清「只移除了本条」而不是「已删除」；②点名还在共用它的实例；
/// ③给出**手动清理的入口**（先处理另一个实例，或按路径自己清）。
///
/// M637：路径只在这一处改成展示形态（[`display_path`]）；`dir` 本身仍是规范化路径，删除 / 引用
/// 判断用的那两份值一个字都不变。
fn shared_args(
    instance: &InstanceSummary,
    sharers: &[String],
    dir: &Path,
) -> Vec<(String, String)> {
    vec![
        ("name".to_string(), instance.name.clone()),
        // 参数位不进 i18n，用语言中立的英文逗号（中文顿号会把 CJK 混进英文句子）。
        ("sharers".to_string(), sharers.join(", ")),
        ("dir".to_string(), display_path(dir)),
    ]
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
