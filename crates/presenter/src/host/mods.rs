//! 本地 Mod 列表与启停的宿主实现（M224 · MODTOGGLE）。
//!
//! ## 三条纪律
//!
//! | 纪律 | 落点 |
//! |---|---|
//! | 磁盘只在后台线程碰 | [`spawn_list`] / [`spawn_set_enabled`] 走 `job::spawn`，UI 只收快照 |
//! | 单根语义（D20，M274 起按**实例自己的根**） | 运行目录来自 `game::isolation::derive_game_dir`——**与启动同一个答案**，不另派生；`super::game::game_for` 先定根，再把那个根喂给派生 |
//! | 游戏在跑就不改名 | `running` 标记在 host 这一侧挡：Windows 上进程正持有 jar，rename 会失败，与其让用户读一句 OS 报错不如直说 |
//!
//! ## 为什么不复用启动路径的 `run_dir()`
//!
//! `host::launch` 的 `run_dir()` 顺带把「这次用哪个档位」写进实例设置（`observe_mode`）。列 mod /
//! 启停**不该因为用户点开详情页就写盘**，所以这里只取派生结果、不落任何设置。
//!
//! ## 失败口径
//!
//! 一律走 [`crate::dto::ModFailureView`]（结构 + [`crate::dto::Reason`]），**不拼中文**：文案由
//! app 层按 i18n key 现求（M161 的纪律，`dto::events` 的 `LaunchFinished` 同款）。
//!
//! M679：运行目录派生（`读实例设置失败` / `派生运行目录失败`）不再是拼好的中文串，而是
//! `game/run_dir.rs` 给出的码 + 参数；视图的 `reason` 整段带回去，页内红字与 Toast 读同一格。
//! `detail` 只留日志。

use std::path::PathBuf;

use unlucky_core::addon::mods::{
    inspect, ModDuplicate, ModError, ModInspection, ModPrerequisite, ModScan, SkipReason,
};

use crate::dto::{
    locate, InstanceId, InstanceSummary, ModCopyView, ModDuplicateView, ModEntryView,
    ModFailureKind, ModFailureView, ModListView, ModPrerequisiteView, ModProblemView, ModSkipKind,
    ModSkipView, ModsCommand, Reason,
};

use super::env::HostEnv;
use super::install_journal::{log_failure, MODS_LOG_FILE};
use super::job::{spawn, JobSender};

/// 后台线程回报的一次结果（`HostTask::Mods` 的载荷）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// 实例 id（迟到结果靠它判「这条还是不是当前实例的」）。
    pub instance: InstanceId,
    /// 列表结果：成功 = 整份快照；失败 = 具名原因。
    pub list: Result<ModListView, ModFailureView>,
    /// 这一拍是启停操作的结果时带上「改了什么」（host 只记日志；开关跟快照翻）。
    pub toggled: Option<Toggled>,
}

/// 一次成功的启停（`renamed == false` ⇒ 本来就是那个状态，什么也没动）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toggled {
    /// 原磁盘名。
    pub from: String,
    /// 新磁盘名。
    pub to: String,
    /// 现在的启用状态。
    pub enabled: bool,
    /// 是否真的改了名。
    pub renamed: bool,
}

/// 后台列一个实例的 `mods/`。
pub fn spawn_list(env: HostEnv, tx: JobSender, id: InstanceId, running: bool) {
    spawn("mods-list", move || {
        let report = finish(&env, id.clone(), list(&env, &id, running), None);
        let _ = tx.send(super::HostTask::Mods(Box::new(report)));
    });
}

/// 构造回程并给失败补一行日志（`name: message [kind]`，只进 `.ULL/logs/mods.log`）。
fn finish(
    env: &HostEnv,
    instance: InstanceId,
    list: Result<ModListView, ModFailureView>,
    toggled: Option<Toggled>,
) -> Report {
    if let Err(failure) = &list {
        let name = if failure.file.is_empty() {
            &failure.instance
        } else {
            &failure.file
        };
        log_failure(
            env,
            MODS_LOG_FILE,
            name,
            &format!("{:?}", failure.kind),
            failure.reason.as_deref(),
            &failure.detail,
        );
    }
    Report {
        instance,
        list,
        toggled,
    }
}

/// 后台启停一个文件，然后把**新快照**一起带回来（app 不必再请求一次）。
pub fn spawn_set_enabled(
    env: HostEnv,
    tx: JobSender,
    id: InstanceId,
    file: String,
    enabled: bool,
    running: bool,
) {
    spawn("mods-toggle", move || {
        let report = toggle(&env, &id, &file, enabled, running);
        let report = finish(&env, report.instance, report.list, report.toggled);
        let _ = tx.send(super::HostTask::Mods(Box::new(report)));
    });
}

/// 一条指令 → 后台线程（`CoreHost::dispatch` 的唯一入口）。
pub fn dispatch(env: HostEnv, tx: JobSender, command: ModsCommand, running: bool) {
    match command {
        ModsCommand::List(id) => spawn_list(env, tx, id, running),
        ModsCommand::SetEnabled { id, file, enabled } => {
            spawn_set_enabled(env, tx, id, file, enabled, running)
        }
    }
}

/// 实例 + 它的运行目录（找不到实例 / 派生不出目录都给具名失败）。
fn target(
    env: &HostEnv,
    id: &str,
    file: &str,
) -> Result<(InstanceSummary, PathBuf), ModFailureView> {
    let instances = super::game::instances(env);
    let Some(instance) = locate(&instances, id) else {
        return Err(failure(
            id,
            file,
            ModFailureKind::InstanceUnavailable,
            format!("实例 {id} 不在快照里（可能刚被删除）"),
        ));
    };
    // M679：运行目录派生是 mods / saves **共用**的那一份实现（`game/run_dir.rs`），失败给
    // 码 + 参数；`failure_reason` 把它整段带进视图（页内红字 / Toast 读同一格）。
    let dir = super::game::run_dir(env, instance).map_err(|reason| {
        failure_reason(
            &instance.id,
            file,
            ModFailureKind::InstanceUnavailable,
            reason,
        )
    })?;
    Ok((instance.clone(), dir))
}

/// 列目录（后台线程里调）。
fn list(env: &HostEnv, id: &str, running: bool) -> Result<ModListView, ModFailureView> {
    let (instance, dir) = target(env, id, "")?;
    let scan = unlucky_core::addon::mods::scan(&dir).map_err(|error| {
        let (kind, reason) = classify(&error);
        failure_reason(&instance.id, "", kind, reason)
    })?;
    Ok(view(&instance, &scan, running))
}

/// 启停一个文件 + 回来时带新快照。
fn toggle(env: &HostEnv, id: &str, file: &str, enabled: bool, running: bool) -> Report {
    let (instance, dir) = match target(env, id, file) {
        Ok(found) => found,
        Err(view) => {
            return Report {
                instance: id.to_string(),
                list: Err(view),
                toggled: None,
            };
        }
    };
    let instance_id = instance.id.clone();
    if running {
        return Report {
            instance: instance_id,
            list: Err(failure(
                id,
                file,
                ModFailureKind::Running,
                "游戏进程正在跑（Windows 会拒绝改名）",
            )),
            toggled: None,
        };
    }
    let toggled = match unlucky_core::addon::mods::set_enabled(&dir, file, enabled) {
        Ok(result) => Toggled {
            from: result.from,
            to: result.to,
            enabled: result.enabled,
            renamed: result.renamed,
        },
        Err(error) => {
            let (kind, reason) = classify(&error);
            return Report {
                instance: instance_id,
                list: Err(failure_reason(id, file, kind, reason)),
                toggled: None,
            };
        }
    };
    // 改名之后**重新扫一遍**再发：权威状态来自磁盘，app 不做乐观回显（与启动/停止同一条纪律）。
    let list = unlucky_core::addon::mods::scan(&dir)
        .map(|scan| view(&instance, &scan, running))
        .map_err(|error| {
            let (kind, reason) = classify(&error);
            failure_reason(&instance_id, file, kind, reason)
        });
    Report {
        instance: instance_id,
        list,
        toggled: Some(toggled),
    }
}

/// 快照映射：core 的扫描结果 → DTO（路径串在 host 这一侧才成形）。
///
/// M312 起这一跳还负责**读 jar 元数据**（[`inspect`]）并把重复 / 前置的报告一起塞进快照：
/// 页面不需要第二个命令、也不该自己读盘。它跑在后台线程（`spawn`）里，只读元数据文件
/// （200 个 mod 的实测量级见 M312 报告）。
fn view(instance: &InstanceSummary, scan: &ModScan, running: bool) -> ModListView {
    let inspection = inspect(&scan.dir, &scan.entries);
    ModListView {
        instance: instance.id.clone(),
        dir: scan.dir.display().to_string(),
        exists: scan.exists,
        entries: scan
            .entries
            .iter()
            .map(|entry| ModEntryView {
                file: entry.file.clone(),
                name: entry.name.clone(),
                enabled: entry.enabled,
                bytes: entry.bytes,
                old: entry.variant.is_old(),
            })
            .collect(),
        skipped: scan
            .skipped
            .iter()
            .map(|skip| ModSkipView {
                file: skip.file.clone(),
                reason: match skip.reason {
                    SkipReason::SymbolicLink => ModSkipKind::SymbolicLink,
                    SkipReason::NotAFile => ModSkipKind::NotAFile,
                    SkipReason::UnsafeName => ModSkipKind::UnsafeName,
                    SkipReason::Unreadable => ModSkipKind::Unreadable,
                },
            })
            .collect(),
        running,
        known: true,
        problems: problems(&inspection),
    }
}

/// core 的报告 → DTO（**只搬结构，不拼句子**：文案由 app 层按 i18n key 现求）。
fn problems(inspection: &ModInspection) -> ModProblemView {
    let report = &inspection.report;
    ModProblemView {
        duplicates: report.duplicates.iter().map(duplicate).collect(),
        missing: report.missing.iter().map(prerequisite).collect(),
        unverifiable: report.unverifiable.iter().map(prerequisite).collect(),
        optional: report.optional.iter().map(prerequisite).collect(),
        opaque: inspection.opaque,
    }
}

fn duplicate(group: &ModDuplicate) -> ModDuplicateView {
    ModDuplicateView {
        id: group.id.clone(),
        display: group.display.clone(),
        keep: group.keep.clone(),
        keep_version: group.keep_version.clone(),
        copies: group
            .copies
            .iter()
            .map(|copy| ModCopyView {
                file: copy.file.clone(),
                version: copy.version.clone(),
                enabled: copy.enabled,
            })
            .collect(),
    }
}

fn prerequisite(item: &ModPrerequisite) -> ModPrerequisiteView {
    ModPrerequisiteView {
        id: item.id.clone(),
        range: item.range.clone(),
        installed_version: item.installed_version.clone(),
        required_by: item.required_by.clone(),
    }
}

fn failure(
    instance: &str,
    file: &str,
    kind: ModFailureKind,
    detail: impl Into<String>,
) -> ModFailureView {
    let detail = detail.into();
    ModFailureView {
        instance: instance.to_string(),
        file: file.to_string(),
        kind,
        // M679：句子走 `reason`（页内红字与 Toast 都只读它）；`detail` 只留日志。
        // prose-only = 这条路径还没有稳定码（core 的 OS 原文），行为与改前一致。
        reason: Some(Box::new(Reason::prose(&detail))),
        detail,
    }
}

/// 带**稳定码 + 参数**的失败（M679）：`reason` 整段带进视图，UI 按当前语言现求。
///
/// `detail` 留空——这一句的原文在 `reason.args` 里（`{error}`），不必再存一份。
fn failure_reason(
    instance: &str,
    file: &str,
    kind: ModFailureKind,
    reason: Reason,
) -> ModFailureView {
    ModFailureView {
        instance: instance.to_string(),
        file: file.to_string(),
        kind,
        detail: String::new(),
        reason: Some(Box::new(reason)),
    }
}

/// core 的错误 → DTO 大类 + 稳定码（**不翻译**，翻译在 app 层）。
///
/// M707：`reason` 从「中文原文」改成「码 + 参数」（`ModError::effective_code()` / `args()`）；
/// `prose` 仍是逐字未动的 `Display`，只在码认不出时上屏。M711：清洗后为空的用户数据位换成
/// `mods.file_missing` / `mods.dir_missing`，避免模板里漏出占位符。
fn classify(error: &ModError) -> (ModFailureKind, Reason) {
    let kind = match error {
        ModError::UnsafeName { .. } => ModFailureKind::UnsafeName,
        ModError::ModsDirUnusable { .. } => ModFailureKind::ModsDirUnusable,
        ModError::NotFound { .. } => ModFailureKind::NotFound,
        ModError::NotARegularFile { .. } => ModFailureKind::NotARegularFile,
        ModError::Collision { .. } => ModFailureKind::Collision,
        ModError::Rename { .. } => ModFailureKind::Rename,
    };
    let reason = Reason::keyed(
        error.effective_code(),
        error.to_string(),
        error
            .args()
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    );
    (kind, reason)
}

#[cfg(test)]
mod tests;
