//! 每一步 processor 的回调：装日志一行 + 面板码段一条（M684 从 `install_processors.rs` 拆出）。
//!
//! `StepSink` 要求 `'static`，所以这里全持所有权（通道 / 记账器 / 日志都是克隆）。界面只读
//! `progress.message_reasons`（`install.processors.step*`）；`message` 落 `code arg=value` 机器串，
//! 与 M683 的 `detail` 同一口径。

use std::sync::{Arc, Mutex};

use unlucky_core::addon::loader::processors::{StepOutcome, StepSink};

use crate::dto::{install_machine_line, InstallStage};

use super::super::install_journal::Journal;
use super::super::job::{HostTask, JobSender};
use super::super::meter::Meter;
use super::step_line;
use super::text::step_reason;

/// 每步完成的回调：面板一行 + 装日志一行。
pub(super) fn step_sink(
    tx: JobSender,
    meter: Arc<Mutex<Meter>>,
    journal: Journal,
    total: usize,
) -> StepSink {
    Arc::new(move |outcome: &StepOutcome| {
        // 装日志留中文（用户回看用）；界面拿码段（按语言现求）。
        journal.line(&step_line(outcome, total));
        let reason = step_reason(outcome, total);
        let Ok(mut guard) = meter.lock() else {
            return;
        };
        guard.stage(InstallStage::Installing, &install_machine_line(&reason));
        guard.progress.message_reasons = vec![reason];
        let _ = tx.send(HostTask::Install {
            progress: Box::new(guard.progress.clone()),
            epoch: guard.epoch,
        });
    })
}
