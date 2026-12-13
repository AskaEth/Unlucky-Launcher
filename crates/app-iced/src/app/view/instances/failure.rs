//! 实例页的**失败状态行**与**启动结束 Toast**（K6a 从 `view/instances.rs` 拆出：那边 389 行）。
//!
//! 两者共用同一套判据：`reason` 有值就按目录现求（`view::toast::failure_detail`），
//! `detail` 只在 `reason` 缺失时回退并打 diag；文案由一个产地上屏，磁贴与 Toast 不许各拼一套。

use unlucky_i18n::{Catalog, Key};
use unlucky_presenter::dto::{LaunchFailureCause, LaunchFailureStage, LaunchFinished, LogOutcome};

use super::super::toast::{failure_detail, FailureDomain};

/// 一条失败状态行。
///
/// `with_detail = false` 是**列表行**那一档：`Stage` 只留「哪一步」，不带 reason
/// （错误原文可能是一长串路径，单行 overline 会把它裁成半截字）；结局类的两种形状本来就没有原文。
pub(super) fn failure_line(
    cause: &LaunchFailureCause,
    catalog: Catalog,
    with_detail: bool,
) -> String {
    match cause {
        // M681：`reason` 是失败页唯一要画的「为什么」；`detail` 只在 `reason` 缺失时回退（并打 diag）。
        // `render_reason` 与 Toast 共用一条渲染路，见 `view::toast`。
        LaunchFailureCause::Stage {
            stage,
            detail,
            reason,
        } if with_detail => {
            let stage_label = failure_stage_label(*stage, catalog);
            match failure_detail(reason.as_ref(), detail, FailureDomain::Launch, catalog) {
                Some(rendered) => catalog.render(
                    Key::LaunchStageFailed,
                    &[("stage", stage_label), ("detail", rendered.as_str())],
                ),
                // reason 渲染空、detail 也空：只画阶段名，绝不画空白。
                None => catalog.render(Key::InstancesFailed, &[("reason", stage_label)]),
            }
        }
        LaunchFailureCause::Stage { stage, .. } => catalog.render(
            Key::InstancesFailed,
            &[("reason", failure_stage_label(*stage, catalog))],
        ),
        LaunchFailureCause::Crashed { exit_code } => {
            let reason = match exit_code {
                Some(code) => catalog.render(Key::InstancesCrashed, &[("code", &code.to_string())]),
                // 平台没给退出码：只说「崩溃」，不编一个 0 出来。
                None => catalog.text(Key::LaunchOutcomeCrash).to_string(),
            };
            catalog.render(Key::InstancesFailed, &[("reason", reason.as_str())])
        }
        LaunchFailureCause::SilentFailure { .. } => {
            // 静默失败的**关键信息是「exit 0 却没起来」**，不是退出码本身（复审 P1-1 第 ③ 条）。
            let reason = catalog.text(Key::InstancesSilentFailed).to_string();
            catalog.render(Key::InstancesFailed, &[("reason", reason.as_str())])
        }
        // M608：用户自己点的停止**不是失败**，也不许出现「崩溃」字样——只说「已停止」，
        // 不套 `InstancesFailed`（「启动失败 · 已停止」自相矛盾）。判据是 presenter 算好的
        // `LaunchFailureCause::Stopped`，这里不重新看退出码。
        LaunchFailureCause::Stopped { .. } => catalog.text(Key::LaunchOutcomeStopped).to_string(),
        // M671：被外部程序结束（D10）同理——说「被外部结束」，不是「游戏崩溃」。
        LaunchFailureCause::ExternallyTerminated { .. } => catalog
            .text(Key::LaunchOutcomeExternallyTerminated)
            .to_string(),
    }
}

/// 失败阶段文案（presenter 给 slug，界面在这里选词）。
///
/// 与 `stage_label` 同一套做法：**不**复用 presenter 侧的任何中文常量。
pub(super) fn failure_stage_label(stage: LaunchFailureStage, catalog: Catalog) -> &'static str {
    catalog.text(match stage {
        LaunchFailureStage::VersionManifest => Key::LaunchStageVersionManifest,
        LaunchFailureStage::Inheritance => Key::LaunchStageInheritance,
        LaunchFailureStage::InstanceConfig => Key::LaunchStageInstanceConfig,
        LaunchFailureStage::Isolation => Key::LaunchStageIsolation,
        LaunchFailureStage::Identity => Key::LaunchStageIdentity,
        LaunchFailureStage::Spawn => Key::LaunchStageSpawn,
    })
}

/// 一次启动收尾的 Toast 文案（**唯一的产地**：presenter 只发结构，不拼句子）。
///
/// 三种结局各有各的说法：正常结束报时长，崩溃/静默失败报「结局 + 阶段 + 原文」，
/// 组装阶段就失败（`failure` 有值）报「哪一步 + 那一步的 reason」（M681：`detail` 只在 `reason`
/// 缺失时回退，见 [`super::super::toast::failure_detail`]）。
///
/// **用户主动停止（M607）**：`finished.killed` 为真时说「已停止」，**不许**再出现「崩溃」字样
/// ——以前这里把 `Crashed` 直接映射成 `LaunchOutcomeCrash`，用户点停止也弹「游戏崩溃」。
/// **外部结束（M671）**：`finished.terminated_externally` 为真时说「被外部结束」，同理不是崩溃。
/// 这两位与分离窗 / 失败框 / 磁贴读的是同一份 presenter 事实，不在这里另看快照或自己记标记。
#[must_use]
pub(crate) fn launch_toast(finished: &LaunchFinished, lang: unlucky_i18n::Lang) -> String {
    let catalog = lang.catalog();
    if let Some(failure) = &finished.failure {
        let stage = failure_stage_label(failure.stage, catalog);
        return match failure_detail(
            failure.reason.as_ref(),
            &failure.detail,
            FailureDomain::Launch,
            catalog,
        ) {
            Some(detail) => catalog.render(
                Key::LaunchStageFailed,
                &[("stage", stage), ("detail", detail.as_str())],
            ),
            None => catalog.render(Key::InstancesFailed, &[("reason", stage)]),
        };
    }
    let outcome = catalog.text(if finished.killed {
        Key::LaunchOutcomeStopped
    } else if finished.terminated_externally {
        Key::LaunchOutcomeExternallyTerminated
    } else {
        match finished.outcome {
            LogOutcome::Ok => Key::LaunchOutcomeNormal,
            LogOutcome::Crashed => Key::LaunchOutcomeCrash,
            LogOutcome::SilentFail => Key::LaunchOutcomeSilent,
        }
    });
    let seconds = format!("{:.1}", finished.uptime_ms as f64 / 1000.0);
    catalog.render(
        Key::LaunchToastEnded,
        &[("outcome", outcome), ("seconds", seconds.as_str())],
    )
}
