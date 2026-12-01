//! 「这一场是不是启动器自己结束的」：`ExitAnalysis::launcher_stopped` 的判据与用例。
//!
//! 独立成文件只为守 `exit_analysis.rs` 的 400 行硬线（那边 M588 之后是 400/400）：
//! `impl ExitAnalysis` 放在这里，API 与写在原文件里逐字段相同。
//!
//! ## 为什么不能直接看 `exit_type == Killed`
//!
//! `ExitType::Killed` 有两个来源：
//!
//! - `signals.killed == true`：`LaunchSession::stop()`（用户点停止 / 看门狗兜底）或发送侧
//!   `kill_registry` 的登记（GUI 从别的线程 `tree_kill`）——**确知是我们杀的**；
//! - D10 的 `looks_externally_terminated`：Windows 上「退出码 1 + 零错误输出」，最可能是
//!   任务管理器 / `taskkill /F` 的外部强杀——**不是**用户停止。
//!
//! ## 判据表
//!
//! | `exit_type` | `terminated_externally` | `launcher_stopped()` | 含义 |
//! |---|---|---|---|
//! | `Killed` | `false` | `true` | 我们发的停止（有登记作据） |
//! | `Killed` | `true` | `false` | 外部强杀（D10），按崩溃处理 |
//! | `Interrupted` | — | `true` | 等待被中断；当前**没有生产写入点**，语义上是启动器结束了这次等待 |
//! | 其余（`Normal` / `ApplicationError` / `JvmError` / `SigKill` / `SigTerm`） | — | `false` | 游戏自己退出 / 崩溃 / 外部信号 |
//!
//! **已知边界**：外部强杀与用户停止在进程侧同形（都是 exit 1、零错误），只有经过启动器
//! `stop()`（或 `kill_registry`）的那条路有登记；没经过的强杀落 `terminated_externally`，
//! 这里判 `false`——宁可把它按崩溃处理，也不把外部强杀误判成用户停止。

use crate::launch::exit_analysis::{ExitAnalysis, ExitType};

impl ExitAnalysis {
    /// 这一场是不是**启动器自己**结束的（用户点停止 / `tree_kill` 兜底 / 等待被中断）。
    ///
    /// 表与边界见模块文档。调用方（presenter 的 `LaunchFinished.killed`）只读这一位，
    /// **不要**再用「结局不是 Ok」「快照不是 Running」之类的旁证重新推一遍。
    #[must_use]
    pub fn launcher_stopped(&self) -> bool {
        match self.exit_type {
            ExitType::Killed => !self.terminated_externally,
            ExitType::Interrupted => true,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::launch::exit_analysis::{analyze, ExitSignals};

    fn stopped(signals: &ExitSignals<'_>) -> bool {
        analyze(signals).launcher_stopped()
    }

    /// 用户点停止（`signals.killed`）⇒ true；外部强杀（D10 的 exit 1 + 零输出）⇒ false。
    ///
    /// 变异证明：把判据改成 `exit_type == Killed` ⇒ 第二条红（外部强杀被误判成用户停止）；
    /// 把判据恒置 `false` ⇒ 第一条红。
    #[test]
    fn only_our_own_kill_counts_as_launcher_stopped() {
        let mut signals = ExitSignals::new(1, 60_000, &[]);
        signals.killed = true;
        assert!(
            stopped(&signals),
            "有 kill_registry / stop() 登记 ⇒ 我们杀的"
        );

        // 同一形态但没有登记：Windows 的「1 + 零错误输出」= D10 外部强杀。
        let external = ExitSignals::new(1, 60_000, &[]);
        assert!(!stopped(&external), "外部强杀不是用户停止（按崩溃处理）");
    }

    /// 等待被中断 ⇒ 启动器结束了这次等待（当前无生产写入点，语义上算）。
    #[test]
    fn an_interrupted_wait_counts_as_launcher_stopped() {
        let mut signals = ExitSignals::new(1, 60_000, &[]);
        signals.interrupted = true;
        assert!(stopped(&signals));
    }

    /// 游戏自己退出 / 崩溃 / 外部信号都不算。
    #[test]
    fn the_game_exiting_on_its_own_is_not_launcher_stopped() {
        for code in [0, 1, 137, -1_073_741_819] {
            let mut signals = ExitSignals::new(code, 60_000, &[]);
            signals.is_posix = false;
            assert!(!stopped(&signals), "退出码 {code} 不是我们杀的");
        }
    }
}
