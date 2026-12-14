//! 单测专用：`CoreHost::pump_instances` —— 抽通道，等「账本停稳」。
//!
//! ## 为什么单独一个文件
//!
//! 它只在用例里存在（产品由 `tick` 抽通道），而 `refresh.rs` 已经贴着 400 行硬线：账（代次 /
//! 闸门 / 观测）、线程入口、超时兜底三件事都在那边，这份「用例怎么等结果」的辅助不必挤在
//! 一起。**它不改变任何产品行为**：整个模块由 `#[cfg(test)] mod pump;` 挂上，进不了产物。
//!
//! ## 判据为什么是 `>=` 且要等「没有在飞」（M505）
//!
//! 去重闸门把请求合并之后，一代落地会**紧接着**补一趟（[`CoreHost::settle_scan`]），代次因此
//! 还会再涨。原先的「采纳的代次 `==` 我记下的那一代」会被那一趟顶掉——用例要么随机红，要么在
//! 「补的那趟」落地的瞬间错过判据。现在等的是「至少这一代已落地 + 闸门已经空了」，于是调用方
//! 拿到的是**账本已经停稳**的那个时刻，之后再断言事件条数不会被迟到的快照搅乱。

use std::time::{Duration, Instant};

use crate::dto::Backend;
use crate::host::CoreHost;

/// 等账本停稳的上限。
///
/// 用例的数据根都是临时目录里的一到三条档案（扫盘是毫秒级），5 s 只是给 CI 的抖动留余量；
/// 超时意味着**真的坏了**（线程没起、通道没人抽、代次判据写反、闸门没放下），所以见
/// [`CoreHost::pump_instances`]。
const PUMP_TIMEOUT: Duration = Duration::from_secs(5);

impl CoreHost {
    /// 单测专用：抽通道直到**这一代快照落地、而且没有扫描在飞**。
    ///
    /// 为什么必须叫：`refresh_instances()` 是「派一条后台线程就返回」，用例若调完就读事件，
    /// 拿到的一定是空队列——后续 `.expect("实例存在")` 会把「结果还没回来」误报成
    /// 「这个实例不存在」，那是最误导的一种红。所以这里**超时就 panic**，并印出诊断。
    ///
    /// 不抽事件队列（`self.events` 原样留给调用方读）：判据读的是账本
    /// （`Scan::adopted` 在 `handle::apply_instances` 里**先记账再发事件**），
    /// 于是「账本已经是这一代（或更新的）」⇒ 事件已经在队列里。
    ///
    /// 产品路径**不调它**（`#[cfg(test)]`，进不了产物）；生产由 `tick` 抽通道。
    pub(crate) fn pump_instances(&mut self) {
        let epoch = self.instances_scan.epoch();
        let started = Instant::now();
        while started.elapsed() < PUMP_TIMEOUT {
            self.tick(Duration::from_millis(1));
            let landed = self
                .instances_scan
                .adopted()
                .is_some_and(|adopted| adopted.epoch >= epoch);
            if landed && !self.instances_scan.in_flight() {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!(
            "等实例快照超时（{PUMP_TIMEOUT:?}）：这一代 {epoch}，账本停在 {:?}，已丢旧代次 {} 份，\
             在飞 {}，事件队列 {} 条，最后一条 {:?}——刷新结果没回来\
             （线程没起 / 通道没人抽 / 代次判据写反 / 闸门没放下）",
            self.instances_scan.adopted(),
            self.instances_scan.dropped(),
            self.instances_scan.in_flight(),
            self.events.len(),
            self.events.back(),
        );
    }
}
