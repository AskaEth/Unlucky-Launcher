//! 会话结束原因（`session_end.reason` 的取值）。
//!
//! 从 `session.rs` 拆出（M622 r3）：那边要同时容纳挂钩窗口/时长与收尾，拆掉这一块才有余量。

/// 会话结束原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    /// 进程自然退出。
    Exit,
    /// 被主动结束。
    Killed,
    /// 启动前失败（组装/组件检查）。
    AssemblyFailed,
    /// 进程派生失败。
    SpawnFailed,
    /// 看门狗到点停止等待，进程仍在运行（D6：不杀进程，只结束本次会话）。
    StillRunning,
}

impl EndReason {
    /// JSONL 里的 `reason` 字符串。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exit => "exit",
            Self::Killed => "killed",
            Self::AssemblyFailed => "assembly_failed",
            Self::SpawnFailed => "spawn_failed",
            Self::StillRunning => "still_running",
        }
    }
}
