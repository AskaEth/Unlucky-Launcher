//! 「服务端真在发正文」的墙钟并集（M652）：并发吞吐判据的口径。
//!
//! # 为什么不用墙钟
//!
//! 客户端墙钟 = 网络段 + 每文件本地收尾。本地收尾是 `write_atomic` 的 `sync_all` +
//! `PartFile::commit` 的 `rename`，它的**单次成本随机器变**（盘、杀软、CI runner），而且
//! **随并发度变**：同一块盘上 16 路 fsync 互相争，每文件成本比 8 路时高一截。把两档墙钟相除
//! 得到的是「网络 + 本地」的混合比：本地段一占大头，8 → 16 的比值就掉到 1.5 以下——这正是
//! M652 之前那条判据在 slower runner 上红、在本机靠「网络段饱和到 0」空过的原因。
//!
//! # 判据用的两个量
//!
//! 这里累计两样东西（只覆盖**正文写出**：响应头与「卡住/滴流」这类夹具行为不计，它们的时长
//! 由夹具自己的常量决定，不是被测对象）：
//!
//! * **发送窗口并集** [`BusyClock::total`]：至少有一条连接在写正文的那段墙钟。所有连接都在
//!   落盘的空档不计，于是 `窗口 ≈ ceil(文件数 / 并发) × 单文件发送时长`——16 个文件下
//!   4 并发 4 波、16 并发 1 波，理想 4×。
//! * **连接时长之和** [`BusyClock::sending`]：各连接从开写到位完的时长相加。它除以并集就是
//!   **有效并行度**（时间加权平均同时在发的连接数）：4 并发 ≈4、16 并发 ≈16。
//!
//! 判据取后者作比值（见 `engine_mock/concurrency.rs`）：一次系统级停顿同时抬高分子与分母，
//! 比值把它约掉；而绝对窗口时长会被短的那一档放大（M652 实测：本机 20 连跑里有一次停顿
//! 把 16 档窗口从 245ms 抬到 380ms，裸窗口比值一度掉到 1.42）。限速夹具下每连接速率恒定，
//! 所以「有效并行度 × 单连接速率 = 发送窗口吞吐」，两者只差一个夹具常数。
//!
//! 并发真的没生效时（许可写死成 1）：每档窗口都是 16 个单文件时长、有效并行度 1.0 ⇒
//! 比值 1.0 ⇒ 用例红。

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// 发送窗口并集时钟：进出都从服务器任务里调，锁的竞争可以忽略。
#[derive(Debug, Default)]
pub(super) struct BusyClock {
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    /// 当前正在写正文的连接数。
    active: usize,
    /// 本段窗口的起点（`active == 0` 时为空）。
    since: Option<Instant>,
    /// 已关闭窗口的累计时长（窗口并集）。
    total: Duration,
    /// 各连接发送时长之和（连接·秒；除以并集就是时间加权平均在飞连接数）。
    sending: Duration,
}

/// 一次「写正文」的登记：`Drop` 时关窗口，中途出错提前返回也不会把窗口一直开着。
pub(super) struct BusyGuard<'a> {
    clock: &'a BusyClock,
    started: Instant,
}

impl BusyClock {
    /// 登记一条连接开始写正文。
    pub(super) fn enter(&self) -> BusyGuard<'_> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.active == 0 {
            state.since = Some(Instant::now());
        }
        state.active += 1;
        BusyGuard {
            clock: self,
            started: Instant::now(),
        }
    }

    fn leave(&self, duration: Duration) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.sending += duration;
        state.active = state.active.saturating_sub(1);
        if state.active == 0 {
            if let Some(since) = state.since.take() {
                state.total += since.elapsed();
            }
        }
    }

    /// 累计的发送窗口时长（含当前还开着的那一段）。
    pub(super) fn total(&self) -> Duration {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut total = state.total;
        if let Some(since) = state.since {
            total += since.elapsed();
        }
        total
    }

    /// 各连接发送时长之和（含当前还开着的那几段）。
    pub(super) fn sending(&self) -> Duration {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state.sending
    }
}

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.clock.leave(self.started.elapsed());
    }
}
