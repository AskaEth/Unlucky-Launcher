//! 安装进度的记账器（文件计数 / 字节 / 速度 / ETA）。
//!
//! `execute` 的文件级回调已经把每个文件的结局给了我们，这里只做聚合；
//! 速度用相邻两次**采样**的字节差算（core 的事件只给绝对值）。
//! 采样与事件是两套节奏：文件结局可能几十毫秒来一条，若每条都重算，
//! 「秒速」就是几十毫秒的瞬时值、跳得很厉害，所以速度/ETA 固定按 1 秒的
//! 采样窗口更新（[`Meter::stage`] 换阶段时重新起算），其余字段仍随每条结局刷新。

use std::sync::Arc;
use std::time::{Duration, Instant};

use unlucky_core::game::install::{FileOutcome, FileStatus, ProgressSink};

use crate::dto::{derive_speed, CreateRequest, InstallProgressView, InstallStage};

use super::install::loader_label;
use super::job::{HostTask, JobSender};

/// 速度/ETA 的采样窗口：距上次采样不足这么久就不重算。
const SPEED_WINDOW: Duration = Duration::from_secs(1);

/// 一次安装的上下文（进度回调共享）。
pub(super) struct Meter {
    pub(super) progress: InstallProgressView,
    /// 任务代次：随每条进度一起回流，让 host 能丢掉「已被取消/被顶掉的旧任务」的事件。
    ///
    /// 记在记账器上而不是每条 `HostTask` 现传：所有发送点都已经持有这把锁并读 `progress`，
    /// 于是代次与它描述的那份进度**永远同源**（不会出现「新代次的进度配旧代次的标签」）。
    pub(super) epoch: u64,
    /// 上一次**速度采样**（不是上一条事件）：`None` = 还没起算，下一条事件只落种子。
    speed_sample: Option<(u64, Instant)>,
}

impl Meter {
    pub(super) fn new(request: &CreateRequest, epoch: u64) -> Self {
        Self::new_at(request, epoch, Instant::now())
    }

    /// 同 [`Meter::new`]，但速度窗口从调用方给的时刻起算（单测用确定时间）。
    fn new_at(request: &CreateRequest, epoch: u64, now: Instant) -> Self {
        Self {
            progress: InstallProgressView::start(
                &request.version,
                &request.instance_name(),
                &loader_label(request.loader, &request.loader_version),
            ),
            epoch,
            speed_sample: Some((0, now)),
        }
    }

    /// 换阶段（重置速度采样，避免跳阶时拿上一段的字节差算速度）。
    pub(super) fn stage(&mut self, stage: InstallStage, message: &str) {
        self.progress.stage = stage;
        self.progress.message = message.to_string();
        self.speed_sample = None;
    }

    /// 预记账一段待下载的文件（文件数 + 字节）。
    ///
    /// 一次安装可能分几段（原版 / 处理器依赖库 / 加载器库）：每段开工前都先记账，
    /// 整条进度曲线才是单调的——某一段下完不会先到 100%，再因为下一段的文件被计入而回落。
    pub(super) fn expect(&mut self, files: usize, bytes: u64) {
        let files = u64::try_from(files).unwrap_or(u64::MAX);
        self.progress.files_total = self.progress.files_total.saturating_add(files);
        self.progress.bytes_total = self.progress.bytes_total.saturating_add(bytes);
    }

    /// 记账一个文件的结局。
    pub(super) fn note(&mut self, outcome: &FileOutcome) {
        self.note_at(outcome, Instant::now());
    }

    /// 同 [`Meter::note`]，但由调用方给时刻（单测据此确定性地推进速度窗口）。
    fn note_at(&mut self, outcome: &FileOutcome, now: Instant) {
        self.progress.files_done += 1;
        if outcome.status != FileStatus::Skipped {
            self.progress.bytes_done = self.progress.bytes_done.saturating_add(outcome.bytes);
        }
        let current = (self.progress.bytes_done, now);
        let Some(previous) = self.speed_sample else {
            self.speed_sample = Some(current);
            return;
        };
        if now.saturating_duration_since(previous.1) < SPEED_WINDOW {
            return;
        }
        if let Some((speed, eta)) = derive_speed(previous, current, self.progress.bytes_total) {
            self.progress.speed_bps = speed;
            self.progress.eta_secs = eta;
        }
        self.speed_sample = Some(current);
    }
}

/// 进度 sink（`execute` 的文件级回调）。
pub(super) fn sink_for(tx: JobSender, meter: Arc<std::sync::Mutex<Meter>>) -> ProgressSink {
    Arc::new(move |outcome: &FileOutcome| {
        let Ok(mut meter) = meter.lock() else {
            return;
        };
        meter.note(outcome);
        let _ = tx.send(HostTask::Install {
            progress: Box::new(meter.progress.clone()),
            epoch: meter.epoch,
        });
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use unlucky_core::game::install::FileRole;

    use super::*;
    use crate::dto::LoaderKind;

    fn request() -> CreateRequest {
        CreateRequest {
            version: "1.20.4".to_string(),
            loader: LoaderKind::Vanilla,
            loader_version: String::new(),
            name: String::new(),
        }
    }

    fn downloaded(name: &str, bytes: u64) -> FileOutcome {
        FileOutcome {
            role: FileRole::Library,
            name: name.to_string(),
            dest: PathBuf::from(name),
            status: FileStatus::Downloaded,
            bytes,
            source: None,
            failure: None,
        }
    }

    fn meter_at(now: Instant) -> Meter {
        let mut meter = Meter::new_at(&request(), 1, now);
        meter.progress.bytes_total = 10_000;
        meter
    }

    #[test]
    fn speed_waits_for_a_full_window() {
        // 事件在 0.1s / 0.3s / 0.9s 各来一条：都没满 1s 窗口 ⇒ 速度一次都不许动。
        let start = Instant::now();
        let mut meter = meter_at(start);
        for (ms, bytes) in [(100, 300), (300, 300), (900, 400)] {
            meter.note_at(
                &downloaded("a.jar", bytes),
                start + Duration::from_millis(ms),
            );
            assert_eq!(
                meter.progress.speed_bps, 0,
                "{ms}ms 就重算了速度（窗口不足 1s）"
            );
        }
        assert_eq!(meter.progress.bytes_done, 1000);
        assert_eq!(meter.progress.files_done, 3, "文件计数照旧每条都动");
    }

    #[test]
    fn speed_uses_the_one_second_window_not_the_last_event() {
        // 1s 窗口内共 1000 字节 ⇒ 1000 B/s（若按「上一次事件」的 0.4s 窗口会是 750 B/s）。
        let start = Instant::now();
        let mut meter = meter_at(start);
        meter.note_at(
            &downloaded("a.jar", 400),
            start + Duration::from_millis(100),
        );
        meter.note_at(
            &downloaded("b.jar", 300),
            start + Duration::from_millis(600),
        );
        meter.note_at(
            &downloaded("c.jar", 300),
            start + Duration::from_millis(1000),
        );
        assert_eq!(meter.progress.speed_bps, 1000);
        // 还剩 9000 字节，1000 B/s ⇒ 9s
        assert_eq!(meter.progress.eta_secs, 9);
    }

    #[test]
    fn stage_change_resets_the_speed_sample() {
        // 上一阶段的样本（含字节差）不得参与下一阶段的速度。
        let start = Instant::now();
        let mut meter = meter_at(start);
        meter.note_at(
            &downloaded("a.jar", 400),
            start + Duration::from_millis(100),
        );
        meter.stage(InstallStage::Installing, "正在登记实例…");
        meter.note_at(
            &downloaded("b.jar", 100),
            start + Duration::from_millis(1000),
        );
        // 换阶段后的第一条只落种子：窗口从 1.0s 起算，速度保持初值。
        assert_eq!(meter.progress.speed_bps, 0);
        meter.note_at(
            &downloaded("c.jar", 500),
            start + Duration::from_millis(2000),
        );
        assert_eq!(meter.progress.speed_bps, 500, "只按换阶段后的 1s 窗口算");
    }

    #[test]
    fn two_mib_in_a_second_reads_as_two_mib_per_second() {
        // E2E-05 的复现口径：实际 704.6 MB / 5m35s ≈ 2.1 MB/s，界面却报 46~252 KB/s、剩 3.5 小时。
        // 喂「1 秒内 2 MiB（32 × 64 KiB）」：速度必须正好 2 MiB/s。
        // 容差 = 0：序列是合成的、窗口正好 1000ms、字节差正好 2 MiB，整数差分没有噪声可容。
        let start = Instant::now();
        let mut meter = meter_at(start);
        meter.progress.bytes_total = 704_600_000;
        let chunk = 64 * 1024;
        for index in 1..=31 {
            let at = start + Duration::from_millis(31 * index);
            meter.note_at(&downloaded("asset", chunk), at);
        }
        meter.note_at(
            &downloaded("asset", chunk),
            start + Duration::from_millis(1000),
        );
        assert_eq!(
            meter.progress.speed_bps,
            2 * 1024 * 1024,
            "1s 内 2 MiB 必须是 2 MiB/s，实际 {} B/s",
            meter.progress.speed_bps
        );
        // 剩 704.6 MB - 2 MiB、2 MiB/s ⇒ 334s ≈ 5m34s（5~6 分钟，不是小时级）。
        assert!(
            (300..=360).contains(&meter.progress.eta_secs),
            "剩 704.6 MB、2 MiB/s 应约 5~6 分钟，实际 {}s",
            meter.progress.eta_secs
        );
        assert_eq!(meter.progress.speed_label(), "2.0 MB/s");
        assert_eq!(meter.progress.eta_label(), "剩 5m34s");
    }

    #[test]
    fn bursty_completions_do_not_collapse_the_rate() {
        // E2E-05 量级错误的根因：16 并发下文件常成簇完成，簇内相邻结局只差几毫秒。
        // 旧算法在 `derive_speed` 的 50ms 门槛前直接放弃，却仍把「上一次事件」挪到这条结局上
        // ⇒ 每个簇只有第一条出样本，而它带的是**一个文件**的字节 ÷ **一整簇**的时间，
        // 读数系统性低到约 1/CONCURRENCY（实测 46~252 KB/s vs 真实 2.1 MB/s）。
        // 1 秒窗口把簇内字节全部计入，读数回到真实吞吐。
        let start = Instant::now();
        let mut meter = meter_at(start);
        let chunk = 128 * 1024;
        // 一簇 16 个文件在 900~915ms 内全部落地；1000ms 那条 0 字节结局只用来触发整秒采样。
        for index in 0..16u64 {
            let at = start + Duration::from_millis(900 + index);
            meter.note_at(&downloaded("lib", chunk), at);
        }
        meter.note_at(
            &downloaded("marker", 0),
            start + Duration::from_millis(1000),
        );
        // 窗口 = 1000ms，字节 = 16 × 128 KiB = 2 MiB ⇒ 2 MiB/s。
        // 容差 = 「允许窗口边界少吃 1 个文件」（1/16 ≈ 6%，下界 15 个文件）；
        // 旧算法在这种簇里只算到 1 个文件（低 16 倍）⇒ 必定红。
        let speed = meter.progress.speed_bps;
        assert!(
            (15 * chunk..=16 * chunk).contains(&speed),
            "成簇完成应读到 ≈2 MiB/s，实际 {speed} B/s"
        );
    }
}
