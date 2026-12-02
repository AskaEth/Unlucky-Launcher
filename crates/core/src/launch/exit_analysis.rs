//! 退出分析：退出码语义 + `exit 0` 静默失败检测。
//!
//! 平移自 `analyse/02` §6.3/§7.2（`ExitWaiter` 的三源判定），并按 §8.4-2 / §7.10-10 做两处升级：
//!
//! 1. **完整退出码表**：不只认 Linux 的 `137`，Windows 的 NTSTATUS
//!    （`0xC0000005` 等）也要能说清是什么；
//! 2. **静默失败单独立标**：退出码 0 但存活 <30s 或 stderr 带错误特征时标记
//!    `silent_failure`——HMCL 会判 NORMAL 放过（LaunchWrapper 吞异常后 `exit 0` 是
//!    真实存在的失败形态）。
//!
//! ## M588：窗口证据优先于「日志里有 ERROR 行」
//!
//! T10 实机：正常关窗 ⇒ 游戏跑了 40.4s、`window_detected=true`、退出码 0，却被
//! `error_output` 打成「疑似静默失败」——那几条 ERROR 只是 401 与无音频设备。
//! 判据改为**先看窗口证据**（窗口见过 = 游戏真的起来了）：`Some(true)` + 退出 0 + 无硬崩溃
//! 信号 + 非秒退 ⇒ 成功；`Some(false)` + 退出 0 ⇒ 静默失败；`None`（没有窗口检测证据的离线
//! /测试构造）沿用旧判据。秒退与非 0 退出照旧要报；错误行不整体当崩溃、也不整体排除。

use crate::launch::pump::LogLine;

/// 退出判定类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitType {
    /// 正常退出。
    Normal,
    /// 应用层崩溃（游戏起来了但崩了）。
    ApplicationError,
    /// JVM 都没起来（`-Xmx` 过大、JVM 参数非法等）。
    JvmError,
    /// 被 `SIGKILL` 结束（POSIX 137）。
    SigKill,
    /// 被 `SIGTERM` 结束（POSIX 143）。
    SigTerm,
    /// 被启动器主动结束（用户点取消 / 看门狗强制）。
    Killed,
    /// 等待被中断。
    Interrupted,
}

impl ExitType {
    /// 事件流里的字符串形式（与 M15 `ExitType` 刻意保持一致）。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::ApplicationError => "application_error",
            Self::JvmError => "jvm_error",
            Self::SigKill => "sigkill",
            Self::SigTerm => "sigterm",
            Self::Killed => "killed",
            Self::Interrupted => "interrupted",
        }
    }

    /// 是否属于“非正常退出”。
    pub fn is_abnormal(self) -> bool {
        self != Self::Normal
    }
}

/// JVM 未能启动的三条关键字（`analyse/02` §7.2）。
pub const JVM_FAILURE_KEYWORDS: &[&str] = &[
    "Could not create the Java Virtual Machine.",
    "Error occurred during initialization of VM",
    "A fatal exception has occurred. Program will exit.",
];

/// 应用层崩溃的五条关键字（`analyse/02` §7.2，覆盖三种崩法）。
pub const CRASH_KEYWORDS: &[&str] = &[
    "Crash report saved to",
    "Could not save crash report to",
    "This crash report has been saved to:",
    "Unable to launch",
    "An exception was thrown, the game will display an error screen and halt.",
];

/// 静默失败的存活阈值（毫秒）：<30s 视为“没真正跑起来”。
pub const SHORT_LIVED_MS: u64 = 30_000;

/// 硬崩溃信号（小写子串）：出现这些就不再是「正常关窗」，哪怕窗口出现过、退出码 0。
///
/// 只收**进程级致命**的形态——JVM 的 `hs_err` 转储头、Rust panic。401 / 无音频设备这类
/// 应用内 ERROR 行不在此列（M588）：它们不改变「游戏起来过」这个事实。
pub const HARD_CRASH_MARKERS: &[&str] = &[
    "hs_err_pid",
    "a fatal error has been detected by the java runtime environment",
    "panicked at",
];

/// 「被外部结束」在 Windows 上的退出码。
///
/// 任务管理器「结束任务」与 `taskkill /F` 都走 `TerminateProcess(h, 1)`，进程侧只能看到 1；
/// 真正的应用崩溃在 Windows 上给的是 NTSTATUS 异常码（`0xC0000005` 等），不会落在 1。
pub const WINDOWS_TERMINATED_CODE: i32 = 1;

/// 退出分析的输入。
#[derive(Debug, Clone, Copy)]
pub struct ExitSignals<'a> {
    /// 退出码。
    pub code: i32,
    /// 进程存活毫秒数。
    pub uptime_ms: u64,
    /// 环形缓冲里的日志行。
    pub lines: &'a [LogLine],
    /// 是否启动器主动结束。
    pub killed: bool,
    /// 等待是否被中断。
    pub interrupted: bool,
    /// 是否 POSIX（决定 137/143 是否按信号解读）。
    pub is_posix: bool,
    /// 游戏窗口是否出现过。
    ///
    /// - `Some(true)`：整场至少命中一次窗口启发式（`window_detected` 事件），这是
    ///   「游戏真的起来了」的确定性证据（M588）；
    /// - `Some(false)`：整场没见着窗口；
    /// - `None`：没有窗口检测证据（离线诊断 / 直接构造），沿用 M588 之前的判据。
    ///
    /// 真实启动路径由 [`crate::launch::launch_session::LaunchSession::finish`] 从
    /// `SessionSink::window_detected()` 填入；**不要**在新分支里假设它一定可靠——
    /// 它是日志启发式（`lwjgl version` / `lwjgl openal` / `sound engine started`），
    /// 日志被静音的游戏会假阴。
    pub window_detected: Option<bool>,
}

impl<'a> ExitSignals<'a> {
    /// 构造（`window_detected = None`：调用方没有窗口检测证据）。
    pub fn new(code: i32, uptime_ms: u64, lines: &'a [LogLine]) -> Self {
        Self {
            code,
            uptime_ms,
            lines,
            killed: false,
            interrupted: false,
            is_posix: cfg!(unix),
            window_detected: None,
        }
    }
}

/// 静默失败标记。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SilentFailure {
    /// 整场没有窗口出现的证据（`window_detected == Some(false)`）。
    pub window_missing: bool,
    /// 存活时间过短。
    pub short_lived: bool,
    /// 输出里有硬崩溃信号（见 [`HARD_CRASH_MARKERS`]）。
    pub hard_crash: bool,
    /// stderr/日志里有错误特征。
    pub error_output: bool,
}

impl SilentFailure {
    /// 人读说明。
    pub fn describe(&self) -> String {
        let mut reasons = Vec::new();
        if self.window_missing {
            reasons.push("窗口从未出现");
        }
        if self.short_lived {
            reasons.push("存活不足 30 秒");
        }
        if self.hard_crash {
            reasons.push("输出含致命崩溃信号");
        }
        if self.error_output {
            reasons.push("输出含错误特征");
        }
        if reasons.is_empty() {
            "退出码 0".to_string()
        } else {
            format!("退出码 0，但{}", reasons.join("、"))
        }
    }
}

/// 退出分析结果（`exit` 事件的 payload 来源）。
#[derive(Debug, Clone)]
pub struct ExitAnalysis {
    /// 退出码。
    pub code: i32,
    /// 判定类型。
    pub exit_type: ExitType,
    /// 存活毫秒数。
    pub uptime_ms: u64,
    /// 错误级日志行数。
    pub error_lines: u32,
    /// 命中的崩溃关键字。
    pub crash_keywords: Vec<String>,
    /// 命中的 JVM 失败关键字。
    pub jvm_keywords: Vec<String>,
    /// 静默失败标记（仅 `Normal` 时可能非空）。
    pub silent_failure: Option<SilentFailure>,
    /// Windows NTSTATUS 解释（例 `0xC0000005 ACCESS_VIOLATION`）。
    pub windows_status: Option<String>,
    /// 是否**疑似被外部结束**（任务管理器 / 强杀），而不是应用自己崩了（D10）。
    ///
    /// 判据见 [`looks_externally_terminated`]：Windows 上退出码 1 且零错误输出。
    /// 与「我们杀的」区分开：那条路有 [`crate::launch::kill_registry`] 作据，是**确知**的。
    pub terminated_externally: bool,
    /// 是否应该进入诊断流水线（M15）。
    pub needs_diagnosis: bool,
}

impl ExitAnalysis {
    /// 一句话摘要（UI/agent 可直接展示）。
    pub fn summary(&self) -> String {
        let mut text = format!(
            "退出码 {}（{}），存活 {:.1}s，错误行 {}",
            self.code,
            self.exit_type.as_str(),
            self.uptime_ms as f64 / 1000.0,
            self.error_lines
        );
        if let Some(status) = &self.windows_status {
            text.push_str(&format!("，{status}"));
        }
        if self.terminated_externally {
            text.push_str("，零错误输出：疑似被外部结束（任务管理器 / 强杀）");
        }
        if !self.crash_keywords.is_empty() {
            text.push_str(&format!("，崩溃关键字 {}", self.crash_keywords.len()));
        }
        if let Some(silent) = &self.silent_failure {
            text.push_str(&format!("，{}", silent.describe()));
        }
        text
    }
}

/// 做退出分析。
///
/// 判定优先级（从上到下，先命中者赢）：
///
/// 1. 等待被中断 → `Interrupted`；
/// 2. 启动器主动结束 → `Killed`；
/// 3. 非 0 退出 + JVM 失败关键字 → `JvmError`；
/// 4. POSIX 137 / 143 → `SigKill` / `SigTerm`；
/// 5. Windows「退出码 1 + 零错误输出」→ `Killed`（D10 外部结束）；
/// 6. 非 0 退出或崩溃关键字 → `ApplicationError`；
/// 7. 其余 → `Normal`。
///
/// `silent_failure` 只在 `Normal` 上继续判（M588）：
///
/// | 窗口证据 | 其他 | 结论 |
/// |---|---|---|
/// | `Some(true)` | 无硬崩溃信号、存活 ≥30s | **不是失败**（ERROR 行不改变「起来过」） |
/// | `Some(false)` | — | 静默失败（窗口从未出现） |
/// | `None` | — | 旧判据：存活 <30s 或输出含错误特征 |
/// | 任意 | 存活 <30s（秒退） | 静默失败 |
/// | 任意 | 硬崩溃信号 | 静默失败（`hard_crash` 置位） |
pub fn analyze(signals: &ExitSignals<'_>) -> ExitAnalysis {
    let error_lines = signals.lines.iter().filter(|line| line.is_error()).count();
    let crash_keywords = matched_keywords(signals.lines, CRASH_KEYWORDS);
    let jvm_keywords = matched_keywords(signals.lines, JVM_FAILURE_KEYWORDS);
    let error_output = signals
        .lines
        .iter()
        .any(|line| line.is_error() && looks_like_failure(&line.text));
    let hard_crash = !crash_keywords.is_empty()
        || !jvm_keywords.is_empty()
        || has_hard_crash_marker(signals.lines);

    let exit_type = if signals.interrupted {
        ExitType::Interrupted
    } else if signals.killed {
        ExitType::Killed
    } else if signals.code != 0 && !jvm_keywords.is_empty() {
        ExitType::JvmError
    } else if signals.is_posix && signals.code == 137 {
        ExitType::SigKill
    } else if signals.is_posix && signals.code == 143 {
        ExitType::SigTerm
    } else if looks_externally_terminated(signals, error_lines, &crash_keywords, &jvm_keywords) {
        // D10：任务管理器 / `taskkill /F` 给的就是「1 + 零错误输出」，不是应用错误。
        ExitType::Killed
    } else if signals.code != 0 || !crash_keywords.is_empty() {
        ExitType::ApplicationError
    } else {
        ExitType::Normal
    };

    let silent_failure = if exit_type == ExitType::Normal {
        let short_lived = signals.uptime_ms < SHORT_LIVED_MS;
        let window_missing = signals.window_detected == Some(false);
        // M588 的核心：窗口出现过、没有硬崩溃信号、也不是秒退 ⇒ 游戏真的跑起来了。
        // 日志里的 ERROR（401、无音频设备……）不是「没起来」的证据，不许据此把人家的
        // 正常关窗说成失败。秒退仍按旧判据报——「窗口启发式命中过」不等于窗口真的来过。
        let ran = signals.window_detected == Some(true) && !hard_crash && !short_lived;
        if ran {
            None
        } else if window_missing || short_lived || hard_crash || error_output {
            Some(SilentFailure {
                window_missing,
                short_lived,
                hard_crash,
                error_output,
            })
        } else {
            None
        }
    } else {
        None
    };

    ExitAnalysis {
        code: signals.code,
        exit_type,
        uptime_ms: signals.uptime_ms,
        error_lines: u32::try_from(error_lines).unwrap_or(u32::MAX),
        crash_keywords: crash_keywords.clone(),
        jvm_keywords,
        silent_failure,
        windows_status: windows_status_name(signals.code),
        terminated_externally: exit_type == ExitType::Killed
            && !signals.killed
            && !signals.interrupted,
        needs_diagnosis: exit_type.is_abnormal()
            || silent_failure.is_some()
            || !crash_keywords.is_empty(),
    }
}

/// 外部结束的判据（D10）。
///
/// 三条同时成立才算：
///
/// 1. **不是我们杀的**（`signals.killed`）——那条路有 [`crate::launch::kill_registry`] 作据；
/// 2. Windows 上退出码 [`WINDOWS_TERMINATED_CODE`]（`TerminateProcess(h, 1)` 的痕迹）；
/// 3. **零错误输出**：没有错误行、没有崩溃关键字、没有 JVM 失败关键字。
///
/// 「1 + 一句话的报错都没有」不属于应用崩溃：应用崩在 Windows 上给 NTSTATUS 异常码，
/// JVM 起不来会打 `Could not create the Java Virtual Machine.`，`System.exit(1)` 之前
/// 一般也有日志。剩下最可能的解释就是「被外面按了结束」——挂死之后任务管理器强杀正是这种形态。
#[must_use]
pub fn looks_externally_terminated(
    signals: &ExitSignals<'_>,
    error_lines: usize,
    crash_keywords: &[String],
    jvm_keywords: &[String],
) -> bool {
    !signals.killed
        && !signals.interrupted
        && !signals.is_posix
        && signals.code == WINDOWS_TERMINATED_CODE
        && error_lines == 0
        && crash_keywords.is_empty()
        && jvm_keywords.is_empty()
}

/// Windows NTSTATUS → 解释。
pub fn windows_status_name(code: i32) -> Option<String> {
    let (hex, name) = match code {
        -1_073_741_819 => ("0xC0000005", "ACCESS_VIOLATION"),
        -1_073_740_791 => ("0xC0000409", "STACK_BUFFER_OVERRUN"),
        -1_073_741_515 => ("0xC0000135", "DLL_NOT_FOUND"),
        -1_073_741_571 => ("0xC00000FD", "STACK_OVERFLOW"),
        -1_073_741_510 => ("0xC000013A", "CONTROL_C_EXIT"),
        _ => return None,
    };
    Some(format!("{hex} {name}"))
}

/// 退出码的人工提示（附录 C 速查表的裁剪版）。
pub fn exit_code_hint(code: i32, is_posix: bool) -> Option<&'static str> {
    match code {
        0 => Some("正常退出"),
        1 => Some("通用失败（含 JVM 启动失败）"),
        137 if is_posix => Some("SIGKILL：被强杀"),
        143 if is_posix => Some("SIGTERM：被请求退出"),
        _ => None,
    }
}

fn matched_keywords(lines: &[LogLine], keywords: &[&str]) -> Vec<String> {
    keywords
        .iter()
        .filter(|keyword| lines.iter().any(|line| line.text.contains(**keyword)))
        .map(|keyword| (*keyword).to_string())
        .collect()
}

/// 日志里有没有硬崩溃信号（大小写不敏感；只认进程级致命形态）。
fn has_hard_crash_marker(lines: &[LogLine]) -> bool {
    lines.iter().any(|line| {
        let lower = line.text.to_ascii_lowercase();
        HARD_CRASH_MARKERS
            .iter()
            .any(|marker| lower.contains(marker))
    })
}

/// “像失败的输出”：显式异常/错误特征（不是任何 stderr 输出都算）。
fn looks_like_failure(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("exception")
        || lower.contains("caused by")
        || lower.contains("fatal")
        || lower.contains("error:")
        || lower.contains("failed")
}
