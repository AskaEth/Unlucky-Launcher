//! 后端通道：core/agent host 实现它；[`crate::mock::MockBackend`] 验证通道语义。
//!
//! M625 从 `dto/events.rs` 拆出（那边加了三个命令变体后越过 400 行硬线）：与
//! `dto/events/commands.rs` 同一条处置——**纯搬移**，trait 本身一字未改，`crate::dto::Backend`
//! 这条路径由 [`super::mod`] 的再导出原样保留。
//!
//! 轮询模型（而非回调）是为了让 Slint 的定时器成为唯一调度者，
//! 避免跨线程回调里碰 Slint 模型。

use super::{AppCommand, AppEvent};

/// 后端通道：core/agent host 实现它；[`crate::mock::MockBackend`] 验证通道语义。
pub trait Backend {
    /// 取走自上次调用以来积压的事件（FIFO，不可丢序号）。
    fn drain_events(&mut self) -> Vec<AppEvent>;

    /// 下发一条用户意图。
    fn dispatch(&mut self, command: AppCommand);

    /// 时间推进（真实后端在这里收后台线程的结果并尾随日志）。
    fn tick(&mut self, elapsed: std::time::Duration) {
        let _ = elapsed;
    }
}
