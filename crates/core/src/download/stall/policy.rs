//! 失速的**取值**那一半：吞吐下限、两段共存的界、分块作业的总期限。
//!
//! 从 `stall.rs` 拆出（M691：那个文件正好 400 行、零余量，`StallReport::code/args` 塞不进去）。
//! **纯搬移**：常量 / 结构的文档与实现逐字未动，公开路径由 `stall.rs` 的 `pub use` 保持原样
//! （`stall::MIN_AVG_THROUGHPUT` / `stall::Deadlines` / `stall::job_budget`）。

use std::time::Duration;

/// 分块作业的**出厂**最低平均吞吐（字节/秒）：整作业总期限按它反推（见 [`job_budget`]）。
///
/// 这是 `download.throughput_floor_kib` 的默认值来源（`download::config` 的
/// `DEFAULT_THROUGHPUT_FLOOR_KIB` 由它算出）。用户改过之后 [`job_budget`] 收的是
/// `EngineConfig::min_avg_throughput`，**不是**这个常量——别把它当成「引擎一定用的值」。
pub const MIN_AVG_THROUGHPUT: u64 = 32 * 1024;

/// 两段可以共存的界（等响应头 / 等下一块字节），由 `EngineConfig::deadlines()` 构造。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deadlines {
    /// 发出请求 → 响应头到手的上界（单次请求，不含正文）。
    pub response: Duration,
    /// 两块正文之间的空闲上界（字节在动就一直续期）。
    pub read_idle: Duration,
}

/// 分块作业的总期限：`max(floor, 总字节 / min_throughput)`。
///
/// `min_throughput` 是**字节/秒**，来自 `EngineConfig::min_avg_throughput`（出厂
/// [`MIN_AVG_THROUGHPUT`]，可被 `download.throughput_floor_kib` 改）。除零在**这一层**就挡住：
/// `0` 按 1 B/s 算（期限变成天文数字但仍是有限的 `Duration`，不 panic）——设置层的区间过滤
/// 本来就不让 0 进来，这里是纵深防御（手拼 `EngineConfig` 的调用点、老 schema 允许的旧值）。
///
/// 为什么不是固定秒数：固定值对小作业太松、对大作业太紧；按平均吞吐反推，
/// 「能下得完的慢链路」永远不会撞上它，撞上的只有「慢到已经没意义」的作业。
#[must_use]
pub fn job_budget(total: u64, floor: Duration, min_throughput: u64) -> Duration {
    // `total / 1 = total` 秒在 `Duration` 里装得下（u64 秒 ≈ 5840 亿年），不会溢出。
    floor.max(Duration::from_secs(total / min_throughput.max(1)))
}
