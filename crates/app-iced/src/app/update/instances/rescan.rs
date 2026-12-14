//! M655：页头「重新扫描」的**在飞标记**——起跑、观察窗、两种清法。
//!
//! ## 为什么需要这一位
//!
//! 点下去到快照回来之间，页头那颗按钮必须禁用（否则连点会派两趟 `RefreshInstances`，
//! presenter 的 `retry_scan` 每一趟都会**破闸门 + 新起一条扫描线程**）；而「在飞」不能从
//! `InstancePhase` 推：已就绪之后的重扫**故意**不发 `Scanning`（M302 r2：有数据的一屏不许
//! 退回占位），所以它只能活在 UI 侧。
//!
//! ## 两种清法**分开写**（排障要能分辨）
//!
//! | 来源 | 谁调 | 日志 |
//! |---|---|---|
//! | ① **正常完成**：`InstancesChanged` 落地 | [`App::settle_rescan_on_snapshot`]（`pump`） | `重扫完成：快照已落地` |
//! | ② **观察窗到期**：兜底 | [`App::expire_rescan_if_due`]（`advance`） | `重扫 … 没有回快照：兜底放开按钮` |
//!
//! 合并成一个「反正会清」的地方会丢掉这个区别：用户报「按钮卡在扫描中」时，第一件事就是问
//! 这一轮是完成了还是超时放开的。
//!
//! ## 为什么要 ②（兜底）
//!
//! 已就绪之后 presenter 不再报 `Stalled`（M302 r2），页面上没有第二条出路。若一次重扫挂死，
//! 只靠 ① 会让按钮**永久禁用**——那是把「列表冻结」换成「按钮冻结」。所以超过
//! [`RESCAN_BUSY_WINDOW`] 必须放开；量级与 presenter 判挂死的 `SCAN_STALL` 一致。
//!
//! ## 判据
//!
//! `app/update/instances/rescan_tests.rs`：连点只派一趟 / 快照落地清标记 / 窗口到期清标记并且
//! 按钮恢复可点。抓不住：真线程什么时候回来（那是 presenter 的 `refresh` 用例）。

use std::time::{Duration, Instant};

use crate::app::diag::diag;
use crate::app::state::App;

/// 重扫按钮的观察窗：点下去到快照回来之间禁用，超过这么久还没回就**兜底放开**。
///
/// 与 presenter 的 `host::game::refresh::SCAN_STALL`（15 s）同量级——那边判「扫描挂死」用的
/// 就是这一个窗口。这里不直接引用那个常量：app 层只经 presenter 的 DTO / 事件消费，
/// 拿 host 的内部常量会把两层的边界打穿（AGENTS.md §6「core 与 UI 边界」同一条理由）。
pub(super) const RESCAN_BUSY_WINDOW: Duration = Duration::from_secs(15);

impl App {
    /// 用户点了「重新扫描」并**真的要派发**：记下这一刻（页头按钮随即画成忙碌）。
    pub(in crate::app) fn begin_rescan(&mut self, now: Instant) {
        self.rescan_since = Some(now);
    }

    /// 是否还在「点下去 → 快照回来」之间。
    ///
    /// 判据同时看**时长**：超过 [`RESCAN_BUSY_WINDOW`] 就不再算在飞，即使 `advance` 还没来得及
    /// 清它——于是「时钟停了」也不会把按钮锁死。
    pub(in crate::app) fn rescan_pending(&self, now: Instant) -> bool {
        self.rescan_since
            .is_some_and(|since| now.saturating_duration_since(since) < RESCAN_BUSY_WINDOW)
    }

    /// 清标记的来源 ①：**正常完成**——`InstancesChanged` 落地（`pump` 调用）。
    pub(in crate::app) fn settle_rescan_on_snapshot(&mut self) {
        if let Some(since) = self.rescan_since.take() {
            diag!(
                "[instances] 重扫完成：快照已落地（起跑后 {:?}）",
                since.elapsed()
            );
        }
    }

    /// 清标记的来源 ②：**观察窗到期**——兜底（`advance` 调用；`true` = 这一拍当真到期）。
    ///
    /// 只在「确实过了窗口」时清：早清等于把用户点下去的那一趟误判成回来了。
    pub(in crate::app) fn expire_rescan_if_due(&mut self, now: Instant) -> bool {
        let Some(since) = self.rescan_since else {
            return false;
        };
        let waited = now.saturating_duration_since(since);
        if waited < RESCAN_BUSY_WINDOW {
            return false;
        }
        self.rescan_since = None;
        diag!(
            "[instances] 重扫 {waited:?} 没有回快照：兜底放开按钮（窗口 {RESCAN_BUSY_WINDOW:?}）"
        );
        true
    }
}
