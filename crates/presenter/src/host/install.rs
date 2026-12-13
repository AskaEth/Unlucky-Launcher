//! 安装：新建实例向导 / 下载页「安装」→ core 安装管线 → 登记实例。
//!
//! 与 CLI `ull install` 同序：`RemoteSource::resolve → InstallPlan::build → execute → register`。
//! Forge/NeoForge 多一段 installer processors（[`super::install_processors`]）：
//! `ProcessorPlan::build → 依赖库下载 → 选 Java → 串行 java -cp`，**跑完才写版本 JSON**。
//! 差异只在线程模型：进度经 [`super::job::HostTask::Install`] 回流（文件计数 + 字节 + 速度/ETA），
//! 且整段跑在后台线程里（`block_on` 不占 UI 线程）。
//!
//! 加载器范围：原版 + Fabric/Quilt/Forge/NeoForge/LiteLoader（五家，与 CLI 对齐）。OptiFine
//! 仍没有安装管线（要跑外部 `optifine.Patcher` + 原地改 zip），在 GUI 里显式拒装并说清去哪装。
//! 失败一律落 `.ULL/logs/install.log`（[`super::install_journal`]），文案里带日志路径。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use unlucky_core::game::install::InstallReport;

use crate::dto::{
    install_log_line, install_machine_line, install_plain_reason, install_reason, ContentFailure,
    ContentFailureKind, CreateRequest, InstallStage, LoaderKind, Reason, INSTALL_CANCELLED_CODE,
    INSTALL_FINISHED_CODE, INSTALL_LOG_HINT_CODE, INSTALL_METER_LOCK_CODE,
    INSTALL_REGISTER_FAILED_CODE, INSTALL_STAGE_PLANNING_CODE, INSTALL_STAGE_REGISTERING_CODE,
};
use crate::toast::{Toast, ToastKind, INSTALL_DONE_CODE};

use super::env::HostEnv;
use super::install_journal::Journal;
use super::install_processors;
use super::job::{spawn, HostTask, JobSender};
use super::meter::Meter;

mod errors;
mod routes;

use routes::{install_loader, install_vanilla};

pub use errors::unsupported_reason;
pub(super) use errors::{cancel_reason, ensure_complete, install_error, job_error, no_version};

/// 文件级并发上限（与 CLI 同值：16 路压满带宽又不至于打爆镜像）。
pub const CONCURRENCY: usize = 16;

/// 用户取消的稳定码（`Reason.code` 的判据；句子在目录 `install.cancelled`）。
///
/// 三件事一句话说清（D21 的口径：半成品不许冒充成品，断点材料不留在半截状态）：
/// ① 怎么停的（`execute_with_cancel` 不再起新文件，在飞的那个就地掐断）；
/// ② 什么被留着（**已经下完**的文件，重装续用）；
/// ③ 什么一定没发生（实例未登记、版本清单没落盘；在飞文件的 `.ullpart` 由 `PartFile::Drop` 清掉）。
pub const CANCELLED: &str = INSTALL_CANCELLED_CODE;

/// 换阶段并把**码段**写进进度快照。
///
/// `message` 落 `code arg=value` 机器串（老事件回退），`message_reasons` 给界面逐句现求——
/// 与 M683 的 `ContentFailure.detail` / `reasons` 同一口径，不允许一处键化、一处拼 prose。
pub(super) fn stage_keyed(meter: &mut Meter, stage: InstallStage, reason: Reason) {
    meter.stage(stage, &install_machine_line(&reason));
    meter.progress.message_reasons = vec![reason];
}

/// 「现在已有一趟安装在跑」的**权威判据**：`install_cancel` 里还有句柄。
///
/// 为什么不是代次：`install_epoch` 是**只增计数器**，开工与取消都会 +1，唯一的 0 只出现在
/// 「这个 host 从没装过任何东西」时——它回答不了「现在忙不忙」。所以判据只能是取消句柄在不在。
///
/// 三条回到「可接单」的路径（缺一条槽位就会永久占住）：
/// - **成功 / 失败**：`handle` 收到**当代次**的 `InstallDone` 时清空句柄；
/// - **取消**：`CancelInstall` 当场清空。取消之后**可以立刻接单**：旧那趟已作废，它绝不会登记
///   实例，它的进度/收尾事件都因代次不符被 `handle` 丢掉——这正是原有的取消语义。
pub fn in_flight(host: &super::CoreHost) -> bool {
    host.install_cancel.is_some()
}

/// 单测用：`spawn_install` 被调用了几次。
///
/// 「第二次请求被拒」不能只看 `install_cancel` 没换——那只说明 host 状态没动，排除不了后台
/// 又起了一趟。call-site 用例（`install/guard_tests.rs`）用这个计数直接钉「后台只 launch 一次」。
#[cfg(test)]
pub(crate) static SPAWNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[cfg(test)]
pub(crate) fn spawns() -> usize {
    SPAWNS.load(Ordering::SeqCst)
}

/// 一次安装任务的运行上下文（后台线程内一路传下去，免得每个函数排七八个参数）。
pub(super) struct Job<'a> {
    env: &'a HostEnv,
    tx: &'a JobSender,
    meter: &'a Arc<std::sync::Mutex<Meter>>,
    cancel: &'a Arc<AtomicBool>,
    journal: &'a Journal,
}

impl Job<'_> {
    /// 把 core 的运行期告警、每文件失败原文与「清单被替换」写进安装日志（**M216 P2-2**）。
    ///
    /// 面板只有一行、Toast 4 秒就消失，安装日志是用户事后能自己回看的唯一渠道：动了共享
    /// `.minecraft` 里那份 `versions/<id>/<id>.json` 这件事必须先落在这里（issue #M216 复审
    /// P2-2：`report.manifest` 以前零消费者，GUI 侧对用户完全静默）。
    ///
    /// 失败原文（`FileFailure.message`，core / 引擎的中文原话）**只在这里与内存报告里**：
    /// 界面参数只取 `kind`（`ensure_complete`），但日志必须留下原话，否则用户只能看到
    /// `a.jar: timeout` 而去猜原因。列前三条与面板的 `{details}` 对齐。
    fn journal_report(&self, report: &InstallReport) {
        for warning in &report.warnings {
            self.journal.line(warning);
        }
        for outcome in report.failures(3) {
            if let Some(failure) = &outcome.failure {
                self.journal.line(&format!(
                    "{}: {} [{}]",
                    outcome.name,
                    failure.message,
                    failure.kind.as_str()
                ));
            }
        }
        if let Some(backup) = report.manifest.as_ref().and_then(|write| write.backup()) {
            self.journal.line(&format!(
                "版本清单已替换，旧的那份备份在 {}",
                backup.display()
            ));
        }
    }

    /// processor 段的进度出口（同一套 channel/meter/journal）。
    fn reporter(&self) -> install_processors::Reporter<'_> {
        install_processors::Reporter {
            tx: self.tx,
            meter: self.meter,
            journal: self.journal,
        }
    }
}

/// 加载器徽标（`原版` / `Fabric 0.16.5`）。
pub fn loader_label(kind: LoaderKind, version: &str) -> String {
    if kind == LoaderKind::Vanilla || version.trim().is_empty() {
        kind.label().to_string()
    } else {
        format!("{} {}", kind.label(), version)
    }
}

/// GUI 侧支持的加载器（六选：原版 + 五家加载器，与 CLI 的 `--loader` 词表一致）。
///
/// 写成穷举 `matches!` 而不是 `true`：将来 core 加了第六种加载器，这里默认拒绝，
/// 由 [`unsupported_reason`] 给出明确说法，而不是让它走进不属于它的安装分支。
pub fn supported(kind: LoaderKind) -> bool {
    matches!(
        kind,
        LoaderKind::Vanilla
            | LoaderKind::Fabric
            | LoaderKind::Quilt
            | LoaderKind::Forge
            | LoaderKind::NeoForge
            | LoaderKind::LiteLoader
    )
}

/// 后台安装（向导提交 / 下载页行内安装共用）。
///
/// `epoch` 是本次任务的代次（[`super::CoreHost`] 的 `install_epoch`）：它随每条进度回流，
/// 让 host 丢掉「已被取消 / 被下一轮顶掉」的旧任务的后续事件。
pub fn spawn_install(
    env: HostEnv,
    tx: JobSender,
    request: CreateRequest,
    cancel: Arc<AtomicBool>,
    epoch: u64,
) {
    #[cfg(test)]
    SPAWNS.fetch_add(1, Ordering::SeqCst);
    spawn("install", move || {
        let meter = Arc::new(std::sync::Mutex::new(Meter::new(&request, epoch)));
        let journal = Journal::open(&env);
        journal.line(&format!(
            "—— 开始安装 {}（{} {}）——",
            request.instance_name(),
            loader_label(request.loader, ""),
            request.version
        ));
        let job = Job {
            env: &env,
            tx: &tx,
            meter: &meter,
            cancel: &cancel,
            journal: &journal,
        };
        let result = run(&job, &request);
        let mut progress = meter
            .lock()
            .map(|guard| guard.progress.clone())
            .unwrap_or_else(|_| Meter::new(&request, epoch).progress);
        match result {
            Ok(registration) => {
                let name = registration.profile.name.clone();
                journal.line(&format!("完成：实例 {name} 已登记"));
                let reason = install_reason(
                    INSTALL_FINISHED_CODE,
                    vec![("name", name.clone()), ("loader", progress.loader.clone())],
                );
                progress.stage = InstallStage::Done;
                progress.files_done = progress.files_total;
                progress.message = install_machine_line(&reason);
                progress.message_reasons = vec![reason];
                let instance_id = registration.profile.id.as_str().to_string();
                let _ = tx.send(HostTask::InstallDone {
                    progress: Box::new(progress),
                    result: Ok(name),
                    epoch,
                });
                // M722：只有**成功登记**才发这条（取消 / 失败在下面那一支，没有它）。
                let _ = tx.send(HostTask::InstanceInstalled { id: instance_id });
                // M673：句子进目录（`Toast::keyed` 的 `text` 落码本身）。
                let _ = tx.send(HostTask::Toast(Box::new(Toast::keyed(
                    ToastKind::Success,
                    INSTALL_DONE_CODE,
                    Vec::new(),
                ))));
            }
            Err(reason) => {
                let cancelled = reason.code.as_deref() == Some(CANCELLED);
                progress.stage = if cancelled {
                    InstallStage::Cancelled
                } else {
                    InstallStage::Failed
                };
                // 失败码段两行：主句 + 日志路径（面板逐行画；Toast 只画主句）。
                // 日志是用户事后能自己回看的唯一渠道（进度板之外）——路径不许丢。
                let lines = if cancelled {
                    journal.line(&install_log_line(&reason));
                    vec![reason]
                } else {
                    journal.line(&format!(
                        "安装未完成：{reason}",
                        reason = install_log_line(&reason)
                    ));
                    vec![
                        reason,
                        install_reason(
                            INSTALL_LOG_HINT_CODE,
                            vec![("path", journal.path().display().to_string())],
                        ),
                    ]
                };
                let detail = lines
                    .iter()
                    .map(install_machine_line)
                    .collect::<Vec<_>>()
                    .join("\n");
                progress.message.clone_from(&detail);
                progress.message_reasons.clone_from(&lines);
                // 版本安装这条路的失败不是内容库的分类（它是本地/运行期错误），归到 Other：
                // 大类字段仍然要填，面板才不会把「装坏了」误画成「没联网」。
                progress.failure_kind = Some(ContentFailureKind::Other);
                // `detail` 只进日志 / 老事件回退；界面读 `reasons`（Toast 读主句）。
                let failure = ContentFailure::new(ContentFailureKind::Other, detail)
                    .with_reason_lines(lines.first().cloned(), lines);
                let _ = tx.send(HostTask::InstallDone {
                    progress: Box::new(progress),
                    result: Err(failure),
                    epoch,
                });
            }
        }
    });
}

/// 真安装（同步跑完，调用方在后台线程里）。
///
/// 返回登记结果（M722：成功分支要拿新实例 id 发 `InstanceInstalled`，名字不是身份）。
fn run(
    job: &Job<'_>,
    request: &CreateRequest,
) -> Result<unlucky_core::game::install::instance::Registration, Reason> {
    if request.version.trim().is_empty() {
        return Err(no_version());
    }
    if !supported(request.loader) {
        return Err(unsupported_reason(request.loader));
    }
    let name = request.instance_name();
    let env = job.env;
    let engine = super::engine::engine(env);
    {
        let mut guard = job
            .meter
            .lock()
            .map_err(|_| install_plain_reason(INSTALL_METER_LOCK_CODE))?;
        stage_keyed(
            &mut guard,
            InstallStage::Planning,
            install_plain_reason(INSTALL_STAGE_PLANNING_CODE),
        );
        let _ = job.tx.send(HostTask::Install {
            progress: Box::new(guard.progress.clone()),
            epoch: guard.epoch,
        });
    }

    // 段边界检查（M105）：`execute_with_cancel` 自己会掐断在飞的文件，这里管的是**段与段之间**
    // ——原版段与加载器段、文件段与登记之间，取消都必须在下一段开工前生效。
    if job.cancel.load(Ordering::SeqCst) {
        return Err(cancel_reason());
    }
    let version_id = if request.loader == LoaderKind::Vanilla {
        install_vanilla(job, &engine, request)?
    } else {
        install_loader(job, &engine, request)?
    };

    // **取消之后绝不登记实例**（M105）：文件段已经在跑了，下完那一刻用户可能早已点了取消；
    // 这里不拦的话，取消会留下一个「用户以为没装、其实已经装好并登记」的实例——
    // 那正是「半成品污染」里最难解释的一种（列表里凭空多一条）。
    if job.cancel.load(Ordering::SeqCst) {
        job.journal
            .line("已取消：文件段跑完但用户已取消，不登记实例（版本清单是否落盘见上）");
        return Err(cancel_reason());
    }

    {
        let mut guard = job
            .meter
            .lock()
            .map_err(|_| install_plain_reason(INSTALL_METER_LOCK_CODE))?;
        stage_keyed(
            &mut guard,
            InstallStage::Registering,
            install_plain_reason(INSTALL_STAGE_REGISTERING_CODE),
        );
        let _ = job.tx.send(HostTask::Install {
            progress: Box::new(guard.progress.clone()),
            epoch: guard.epoch,
        });
    }
    let created_at =
        unlucky_core::launch::time::format_rfc3339_millis(unlucky_core::launch::time::now());
    unlucky_core::game::install::instance::register(
        &env.layout,
        &name,
        &version_id,
        Some(&created_at),
    )
    .map_err(|error| {
        install_reason(
            INSTALL_REGISTER_FAILED_CODE,
            vec![("error", error.to_string())],
        )
    })
}

#[cfg(test)]
#[path = "install_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "install/guard_tests.rs"]
mod guard_tests;
