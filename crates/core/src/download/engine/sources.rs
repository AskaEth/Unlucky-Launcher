//! 源级策略：候选过滤（本次会话封禁）、探测窗口、不可达判决与具名错误（M598）。
//!
//! 从 `engine.rs` 拆出只为守 400 行硬线，同时把「一个源算不算坏」的判定收在**一处**：
//! 候选循环（`engine.rs` 与 `bytes.rs`）只负责「拿到判决后怎么走」，不各自解释错误。

use std::time::Duration;

use super::super::cache::now_ms;
use super::super::error::{DownloadError, DownloadErrorKind};
use super::super::failover::FAILOVER_COOLDOWN_MS;
use super::super::stall::{Deadlines, StallReason, StallStage};
use super::super::types::{Candidate, DownloadRequest, ResourceKind};
use super::DownloadEngine;

impl DownloadEngine {
    /// 本请求真正要试的候选：剔掉**本次会话内已判定不可达**的源。
    ///
    /// 全部候选都被封禁时不再发任何请求，直接给一条具名错误（`AllSourcesFailed` +
    /// `leaf = Network`）——这正是「全部源不可达 ⇒ 有具名错误且不是挂死」那条判据。
    pub(crate) fn usable_plan(
        &self,
        req: &DownloadRequest,
    ) -> Result<Vec<Candidate>, DownloadError> {
        let now = now_ms();
        let plan = self.plan(req, now);
        if plan.is_empty() {
            return Err(DownloadError::new(
                DownloadErrorKind::InvalidRequest,
                format!("没有可用候选源：{}", req.url),
            ));
        }
        let (usable, blocked) = self.failover.split(&plan, now);
        if usable.is_empty() {
            return Err(self.blocked_plan_error(req, &blocked, now));
        }
        Ok(usable)
    }

    /// 全部候选都在本次会话内被封禁时的具名错误（不联网、不挂起）。
    fn blocked_plan_error(
        &self,
        req: &DownloadRequest,
        blocked: &[Candidate],
        now: u64,
    ) -> DownloadError {
        let mut seen: Vec<(&str, u64)> = Vec::new();
        for candidate in blocked {
            if seen
                .iter()
                .any(|(source, _)| *source == candidate.source.as_str())
            {
                continue;
            }
            seen.push((
                candidate.source.as_str(),
                self.failover
                    .remaining_ms(&candidate.source, &candidate.url, now),
            ));
        }
        let details: Vec<String> = seen
            .iter()
            .map(|(source, left)| {
                format!("{source}: 本次会话内已判定不可达（{left}ms 后允许恢复探测）")
            })
            .collect();
        let names: Vec<&str> = seen.iter().map(|(source, _)| *source).collect();
        DownloadError::all_sources_failed(
            format!(
                "{} 个候选源的源（{}）在本次会话内都被判定为不可达，未再发请求：{}",
                seen.len(),
                names.join(" / "),
                req.url
            ),
            details,
            [DownloadErrorKind::Network],
            None,
        )
    }

    /// 这一次尝试是否用**探测窗口**衡量：「后面还有替补」且该源本次会话还没成功过。
    ///
    /// 最后一个候选没有可换的对象——压短它只会把「慢但有效」判死，所以不探测。
    pub(crate) fn should_probe(&self, candidate: &Candidate, remaining: usize) -> bool {
        remaining > 1 && !self.failover.is_trusted(&candidate.source, &candidate.url)
    }

    /// 这次尝试该用的两段界（探测窗口 or 正常）。
    pub(crate) fn deadlines_for(&self, probe: bool) -> Deadlines {
        if probe {
            self.cfg.probe_deadlines()
        } else {
            self.cfg.deadlines()
        }
    }

    /// 源级尝试次数：冷却中 / 刚出冷却 → 1 次（恢复探测）；否则用设置里的上限。
    ///
    /// 注意这条只管**健康度**的冷却；本次会话的不可达封禁在 [`Self::usable_plan`] 就已把源
    /// 剔掉，不会再走到这里。
    pub(crate) fn attempts_for(&self, source: &str, kind: ResourceKind, now_ms: u64) -> u32 {
        let health = self.health.health_of(source, kind);
        if health.is_cooling_down(now_ms) || health.is_probe(now_ms) {
            1
        } else {
            self.cfg.max_attempts_per_source.max(1)
        }
    }

    /// 成功一次即「信任」该源：之后的尝试用完整期限，不再被探测窗口误判。
    pub(crate) fn note_source_success(&self, candidate: &Candidate) {
        self.failover
            .mark_healthy(&candidate.source, &candidate.url);
    }

    /// 这次失败算不算「源级不可达」（判定本体见 [`is_source_unreachable`]）。
    pub(crate) fn source_unreachable(&self, err: &DownloadError) -> bool {
        is_source_unreachable(err)
    }

    /// 把源登记进本次会话的封禁表，返回封禁时长（事件/日志用）。
    pub(crate) fn block_source(&self, candidate: &Candidate) -> Duration {
        self.failover
            .block(&candidate.source, &candidate.url, now_ms());
        Duration::from_millis(FAILOVER_COOLDOWN_MS)
    }
}

/// 源级不可达的判定本体（纯函数，单测直接钉这张表）。
///
/// 判据按**失速阶段**，不是只看 `reqwest::Error::is_connect()`（M598 r1：判定面开窄过）：
///
/// | 形态 | 现场 | 判定 |
/// |------|------|------|
/// | 连接被拒 / DNS 解析失败 | `kind=Network/Timeout`，`connect_failure=true` | 不可达 |
/// | connect 期限耗尽 | `stage=Connect`；外层定时器分不出「在连接」与「在等头」，记成 `stage=AwaitHeaders`+`Deadline` | 不可达 |
/// | 响应头超探测窗口 | `stage=AwaitHeaders`，`reason=Deadline` | 不可达 |
/// | 响应头超正常上界（最后一个候选） | 同上 | 不可达（一个字节都没回 = 此刻不可用） |
/// | HTTP 5xx / 429 | `kind=ServerError` | **不**算：同源退避 + 健康度冷却 |
/// | 正文中途超时 / 断流 | `stage=AwaitBytes` 或没有 stall | **不**算：源是活的，只是慢 |
///
/// 为什么不只认 `is_connect()`：`reqwest` 对「connect 阶段期限耗尽」不一定把它归进 connect
/// 错误；而外层 `tokio::time::timeout` 根本区分不出「在连接」与「在等头」。按阶段判定对两种
/// 来源都成立，也与 E2E-09 的现场（TCP 一直不冒头）一致。
#[must_use]
pub(crate) fn is_source_unreachable(err: &DownloadError) -> bool {
    if err.is_connect_failure() {
        return true;
    }
    err.stall.as_deref().is_some_and(|stall| {
        stall.stage == StallStage::Connect
            || (stall.stage == StallStage::AwaitHeaders && stall.reason == StallReason::Deadline)
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::is_source_unreachable;
    use crate::download::error::{DownloadError, DownloadErrorKind};
    use crate::download::stall::{StallReport, StallStage};

    fn deadline(stage: StallStage) -> DownloadError {
        DownloadError::stalled(
            StallReport::deadline(stage, 0, Some(1024), Duration::from_secs(2)),
            "fixture",
        )
    }

    /// 判定表的前四行：连接阶段 / 等响应头的期限用完都算不可达——**不依赖** `is_connect()`。
    ///
    /// 抓得住：把 `stage == Connect` 那一臂删掉，或把 `AwaitHeaders` 的判定退回「只有探测窗口
    /// 才算」（M598 r1 的红）⇒ 第一、二、四条红。
    #[test]
    fn connect_and_header_deadlines_are_unreachable_without_is_connect() {
        let connect = deadline(StallStage::Connect);
        assert!(
            !connect.is_connect_failure(),
            "fixture 故意不带 is_connect 标志：判定只能靠阶段"
        );
        assert!(is_source_unreachable(&connect), "connect 期限耗尽");
        assert!(
            is_source_unreachable(&deadline(StallStage::AwaitHeaders)),
            "响应头期限耗尽（探测窗口或正常上界）"
        );
        assert!(
            is_source_unreachable(
                &DownloadError::new(DownloadErrorKind::Network, "connection refused")
                    .with_connect_failure()
            ),
            "连接被拒：connect_failure 标志"
        );
    }

    /// 判定表的后两行：5xx 与「正文中途不动」不算源级不可达（源是活的，只是不高兴/慢）。
    #[test]
    fn server_errors_and_body_stalls_are_not_unreachable() {
        assert!(!is_source_unreachable(&DownloadError::new(
            DownloadErrorKind::ServerError,
            "HTTP 500"
        )));
        assert!(!is_source_unreachable(&DownloadError::stalled(
            StallReport::no_progress(
                StallStage::AwaitBytes,
                64,
                Some(1024),
                Duration::from_secs(30)
            ),
            "fixture",
        )));
        let mut chunk = DownloadError::stalled(
            StallReport::deadline(
                StallStage::AwaitChunkJoin,
                64,
                Some(1024),
                Duration::from_secs(30),
            ),
            "fixture",
        );
        chunk.kind = DownloadErrorKind::Network;
        assert!(
            !is_source_unreachable(&chunk),
            "分块总期限是链路级判定，不是源级不可达"
        );
    }
}
