//! Forge / NeoForge 的 installer processors 段（M45：GUI 与 CLI 行为对齐）。
//!
//! 顺序与 CLI `ull install --loader forge` 完全一致（`crates/cli/src/commands/install/
//! loader_processors.rs`），只是把进度接到 GUI 的回流通道上：
//!
//! ```text
//! ProcessorPlan::build（纯计算：变量表 + 每步 java -cp + 依赖库清单）
//!   → download_libraries（M27 引擎；进度回流 HostTask::Install）
//!   → select_java（M33 解析链：托管 > JAVA_HOME > PATH > 扫盘）
//!   → run（串行 java -cp；每步一条面板文案 + 一行装日志）
//! ```
//!
//! 四条硬约束（与 CLI 同源，GUI 侧一条都不放宽）：
//!
//! 1. **processors 跑完才允许写版本 JSON**：版本清单存在 = 这版装完了，抢在 processors
//!    前写会留下启动必崩却被报成"已安装"的实例（顺序由 `install_loader` 保证）；
//! 2. **幂等**：版本 JSON 已在盘上 = 上一轮跑完了，整段跳过；
//! 3. **取消在阶段边界生效**：处理器阶段是原子段（串行外调 java，进程内没有取消钩子），
//!    进入前与退出后各查一次 `cancel`；
//! 4. **失败不静默**：结构化文案（带 `processor_*` 大类码）+ 装日志一行一条，由调用方
//!    再补 Toast（`HostTask::InstallDone` 的既有通路）。
//!
//! 执行后端走 [`Backend`]：真实实现 [`CoreBackend`] 直接转调 core，单测注入 fake，
//! 因此「计划怎么组、Java 找不到怎么说、依赖库下漏怎么报」都能在没有网络/没有 JDK
//! 的机器上断言。
//!
//! M684：文案助手（诊断 / 缺 Java / 库失败 / 元数据缺）拆到 [`text`]，每步回调拆到 [`step`]；
//! 本文件留编排与装日志的 `step_line`（中文原文，CJK 守卫按文件路径记账）。界面文案一律是
//! `dto::install_reasons` 的稳定码（中文在 `catalog/toast.rs` 只有一份），装日志写中文 / 机器串。

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use unlucky_core::addon::loader::forge::InstallProfile;
use unlucky_core::addon::loader::processors::{
    self, ProcessorError, ProcessorPlan, ProcessorPlanInput, ProcessorRun, StepOutcome, StepSink,
    StepStatus,
};
use unlucky_core::addon::loader::LoaderKind as CoreLoaderKind;
use unlucky_core::download::blocking::block_on;
use unlucky_core::download::DownloadEngine;
use unlucky_core::game::arguments::Environment;
use unlucky_core::game::install::{InstallReport, PlanFile, ProgressSink};
use unlucky_core::game::java::{JavaRequirement, JavaRuntime};

use crate::dto::{
    install_log_line, install_machine_line, install_plain_reason, install_reason, InstallStage,
    Reason, INSTALL_PROCESSORS_DONE_CODE, INSTALL_PROCESSORS_LIBRARIES_CODE,
    INSTALL_PROCESSORS_PLANNING_CODE, INSTALL_PROCESSORS_RUNNING_CODE,
};

use super::env::HostEnv;
use super::install::{cancel_reason, CONCURRENCY};
use super::install_journal::Journal;
use super::job::{HostTask, JobSender};
use super::meter::{sink_for, Meter};

mod step;
mod text;

use step::step_sink;
use text::{diagnostic, java_label, java_missing, libraries_failed, metadata_missing};

/// 一步的进度/日志文案（journal 用；纯函数，单测直接断言）。
///
/// 留中文：装日志是用户事后回看的，不是界面文案；界面走 `text::step_reason` 的稳定码。
pub(super) fn step_line(outcome: &StepOutcome, total: usize) -> String {
    let suffix = match outcome.status {
        StepStatus::Skipped => "（产物已就绪，跳过）".to_string(),
        StepStatus::Executed => format!("（{} ms）", outcome.elapsed_ms),
    };
    format!(
        "installer 处理器 {}/{}：{}{suffix}",
        outcome.index, total, outcome.label
    )
}

/// 真实后端（无状态，可以放静态里复用）。
pub(super) const CORE: CoreBackend = CoreBackend;

/// processors 段需要的输入（从 `LoaderRelease` 摘出来，便于单测构造）。
pub(super) struct StageInput<'a> {
    /// 加载器种类（补库时 maven 基址的兜底来源）。
    pub kind: CoreLoaderKind,
    /// 目标原版版本。
    pub mc_version: &'a str,
    /// loader 版本 id（依赖库落点 + 临时目录名）。
    pub version_id: &'a str,
    /// installer 里读出来的 install profile（`requires_installer` 为真时必须有）。
    pub profile: Option<&'a InstallProfile>,
    /// installer jar 的磁盘路径。
    pub installer: Option<&'a Path>,
    /// 版本 JSON 已在盘上 = 上一轮跑完了，整段跳过（幂等）。
    pub installed: bool,
}

/// processors 段的执行后端（真实实现转调 core；单测注入 fake）。
pub(super) trait Backend {
    /// 下载 processor 依赖库（M27 引擎：镜像/健康度/退避/校验）。
    fn download_libraries(
        &self,
        engine: &DownloadEngine,
        files: &[PlanFile],
        sink: Option<ProgressSink>,
    ) -> InstallReport;
    /// 按 M33 的解析链挑一个能跑 installer 的 Java。
    fn select_java(&self, managed: &Path, requirement: &JavaRequirement) -> Option<JavaRuntime>;
    /// 串行跑 processors。
    fn run(
        &self,
        plan: &ProcessorPlan,
        java: &JavaRuntime,
        sink: Option<StepSink>,
    ) -> Result<ProcessorRun, ProcessorError>;
}

/// 真实后端：三件事全部转调 core 的同一个执行器（CLI 用的就是它）。
pub(super) struct CoreBackend;

impl Backend for CoreBackend {
    fn download_libraries(
        &self,
        engine: &DownloadEngine,
        files: &[PlanFile],
        sink: Option<ProgressSink>,
    ) -> InstallReport {
        block_on(processors::download_libraries(
            engine,
            files,
            CONCURRENCY,
            sink,
        ))
    }

    fn select_java(&self, managed: &Path, requirement: &JavaRequirement) -> Option<JavaRuntime> {
        processors::select_java(managed, requirement)
    }

    fn run(
        &self,
        plan: &ProcessorPlan,
        java: &JavaRuntime,
        sink: Option<StepSink>,
    ) -> Result<ProcessorRun, ProcessorError> {
        processors::run(plan, java, sink)
    }
}

/// 段内的进度出口：进度面板（`HostTask::Install`）+ 装日志。
pub(super) struct Reporter<'a> {
    /// 后台线程 → host 的通道。
    pub tx: &'a JobSender,
    /// 进度记账器。
    pub meter: &'a Arc<Mutex<Meter>>,
    /// 装日志。
    pub journal: &'a Journal,
}

impl Reporter<'_> {
    /// 换阶段并推一条**码段**进度（`message` 落机器串，`message_reasons` 给界面现求）。
    fn stage_reason(&self, stage: InstallStage, reason: Reason) {
        let Ok(mut guard) = self.meter.lock() else {
            return;
        };
        guard.stage(stage, &install_machine_line(&reason));
        guard.progress.message_reasons = vec![reason];
        let _ = self.tx.send(HostTask::Install {
            progress: Box::new(guard.progress.clone()),
            epoch: guard.epoch,
        });
    }

    /// 先把待下的库记账（文件数 + 已知字节），下载回调再逐个累加。
    fn expect(&self, files: usize, bytes: u64) {
        let Ok(mut guard) = self.meter.lock() else {
            return;
        };
        guard.expect(files, bytes);
    }

    /// 失败留痕（装日志落机器串 + prose 原文；返回同一条码段给调用方上屏）。
    fn fail(&self, reason: Reason) -> Reason {
        self.journal.line(&format!(
            "失败：{reason}",
            reason = install_log_line(&reason)
        ));
        reason
    }
}

/// 跑 Forge / NeoForge 的 installer processors（`Ok(None)` = 这一轮不需要跑）。
///
/// # Errors
///
/// 元数据缺 profile/installer、依赖库没下全、找不到可用 Java、processor 非零退出、
/// 产物没落盘、用户取消时返回给 UI 的**码段**（已写进装日志）。
pub(super) fn stage(
    env: &HostEnv,
    engine: &DownloadEngine,
    input: &StageInput<'_>,
    backend: &dyn Backend,
    reporter: &Reporter<'_>,
    cancel: &Arc<AtomicBool>,
) -> Result<Option<ProcessorRun>, Reason> {
    if input.installed {
        reporter.journal.line(&format!(
            "{} 的版本 JSON 已在盘上，跳过 installer processors",
            input.version_id
        ));
        return Ok(None);
    }
    let (Some(profile), Some(installer)) = (input.profile, input.installer) else {
        return Err(reporter.fail(metadata_missing(input)));
    };
    reporter.stage_reason(
        InstallStage::Installing,
        install_plain_reason(INSTALL_PROCESSORS_PLANNING_CODE),
    );
    let scratch = env
        .layout
        .cache()
        .join("processors")
        .join(text::safe_name(input.version_id));
    let plan = ProcessorPlan::build(ProcessorPlanInput {
        kind: input.kind,
        mc_version: input.mc_version,
        version_id: input.version_id,
        profile,
        layout: &env.game,
        installer,
        scratch: &scratch,
        environment: &Environment::host(),
    })
    .map_err(|error| reporter.fail(diagnostic(&error)))?;
    for warning in &plan.warnings {
        reporter.journal.line(&format!("规划告警：{warning}"));
    }
    if plan.is_empty() {
        reporter
            .journal
            .line("install profile 没有 client 侧 processor，跳过这一段");
        return Ok(None);
    }

    let total = plan.step_count();
    let bytes = plan.libraries.iter().filter_map(|file| file.size).sum();
    reporter.expect(plan.libraries.len(), bytes);
    reporter.stage_reason(
        InstallStage::Downloading,
        install_reason(
            INSTALL_PROCESSORS_LIBRARIES_CODE,
            vec![("count", plan.libraries.len().to_string())],
        ),
    );
    if cancel.load(Ordering::SeqCst) {
        return Err(cancel_reason());
    }
    let sink = sink_for(reporter.tx.clone(), Arc::clone(reporter.meter));
    let libraries = backend.download_libraries(engine, &plan.libraries, Some(sink));
    if !libraries.is_complete() {
        return Err(reporter.fail(libraries_failed(&libraries)));
    }

    let managed = env.layout.java_managed();
    let Some(java) = backend.select_java(&managed, &plan.java_requirement) else {
        return Err(reporter.fail(java_missing(&plan.java_requirement, &managed)));
    };
    let java_label = java_label(&java);
    reporter.journal.line(&format!(
        "用 {}（{}）跑 {total} 步 processor",
        java.binary.display(),
        java_label
    ));
    reporter.stage_reason(
        InstallStage::Installing,
        install_reason(
            INSTALL_PROCESSORS_RUNNING_CODE,
            vec![("total", total.to_string()), ("java", java_label.clone())],
        ),
    );
    if cancel.load(Ordering::SeqCst) {
        return Err(cancel_reason());
    }

    let steps = step_sink(
        reporter.tx.clone(),
        Arc::clone(reporter.meter),
        reporter.journal.clone(),
        total,
    );
    let run = backend
        .run(&plan, &java, Some(steps))
        .map_err(|error| reporter.fail(diagnostic(&error)))?;
    for warning in &run.warnings {
        reporter.journal.line(&format!("执行告警：{warning}"));
    }
    reporter.journal.line(&format!(
        "processors 完成：执行 {} 步、跳过 {} 步",
        run.executed(),
        run.skipped()
    ));
    reporter.stage_reason(
        InstallStage::Installing,
        install_reason(
            INSTALL_PROCESSORS_DONE_CODE,
            vec![
                ("executed", run.executed().to_string()),
                ("skipped", run.skipped().to_string()),
            ],
        ),
    );
    if cancel.load(Ordering::SeqCst) {
        return Err(cancel_reason());
    }
    Ok(Some(run))
}

#[cfg(test)]
#[path = "install_processors_fixture.rs"]
mod fixture;

#[cfg(test)]
#[path = "install_processors_tests.rs"]
mod tests;
