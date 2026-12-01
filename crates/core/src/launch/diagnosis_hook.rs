//! 诊断挂钩：launch 与 M15（`core::diagnose`）之间的唯一接缝。
//!
//! 分工（`DevDocs/SubAgentsTalk/launch-接口约定.md` §3）：**launch 报事实、M15 下结论**。
//! launch 在进程结束后把「退出判定 + 日志环形缓冲 + 崩溃现场文件 + 环境快照」打包成
//! [`DiagnosisRequest`] 交给挂钩；挂钩返回结构化 payload（`candidates[]` 等），由 launch
//! 脱敏后写进同一个 JSONL（单一真相源）。
//!
//! 生产默认挂钩是 [`crate::diagnose::production::RuleDiagnosis`]（M622 起，不再是
//! [`NoopDiagnosis`]）：它把五类信号采集器的结果并进同一次规则匹配。[`NoopDiagnosis`] 只留给
//! 显式 `with_diagnosis_hook` 的调用方（测试 / 关闭诊断）。

use std::path::PathBuf;
use std::time::SystemTime;

use serde_json::Value;

use crate::launch::crash_scan::CrashArtifact;
use crate::launch::exit_analysis::ExitAnalysis;
use crate::launch::pump::LogLine;

/// 诊断挂钩。
pub trait DiagnosisHook: Send + Sync {
    /// 需要诊断时调用；返回 `None` 表示“这次没有结论”（事件流里就不会有 `diagnosis` 事件）。
    fn analyze(&self, request: &DiagnosisRequest) -> Option<Value>;
}

/// 空挂钩：不诊断（占位 / 用户关闭 AI）。
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopDiagnosis;

impl DiagnosisHook for NoopDiagnosis {
    fn analyze(&self, _request: &DiagnosisRequest) -> Option<Value> {
        None
    }
}

/// 交给诊断挂钩的完整事实包。
#[derive(Debug, Clone)]
pub struct DiagnosisRequest {
    /// 会话 id（M15 可据此回读 jsonl）。
    pub session_id: String,
    /// 实例 id。
    pub instance_id: String,
    /// 实例名。
    pub instance_name: String,
    /// 游戏版本。
    pub game_version: String,
    /// 退出判定。
    pub exit: ExitAnalysis,
    /// 存活毫秒数（**进程**存活；诊断的会话时长是 [`Self::session_ms`]）。
    pub uptime_ms: u64,
    /// 会话墙钟毫秒数（与 `session_end.duration_ms`、收尾兜底算 exit-only 用的是**同一个**值）。
    ///
    /// M622 r3：旧兜底吃的是 `SessionClock::elapsed_ms()`，不是进程存活；挂钩若拿
    /// [`Self::uptime_ms`] 当 `duration_ms`，同一局的两条路就会给出不同的 `exit.uptime_ms`
    /// （实测差 100 ms 量级），「信号全缺 ⇒ 与 M622 之前逐字节相同」也就不成立。
    pub session_ms: u64,
    /// 诊断用的**原始尾窗**：最后 2000 行（按时间顺序，**未脱敏**）。
    ///
    /// M622 r2：这里是 `SessionWriter` 的 `RawWindow` 原文（与收尾兜底
    /// `conclude_from_raw` 吃的是同一份），**不是** `process.lines()` 的环缓冲视图——后者还带
    /// 无行数上限的 retained 关键行，长会话里会让挂钩的证据面比兜底更宽。
    /// 给原始行而不是脱敏副本的理由是 M241：脱敏的两条形状规则有损（`≥64` 无点号串、带点
    /// token），拿它喂规则会让 `fabric.loader_0_12` 一类证据行永不命中。
    /// 纪律没变：**原始文本只活在内存里**——挂钩返回的结论由
    /// [`crate::launch::session::SessionWriter::diagnosis`] 过 `scrub_json` 才落盘，
    /// `SessionHandle.diagnostics` 也是脱敏后的副本。挂钩实现不得把本字段直接持久化。
    pub log_lines: Vec<LogLine>,
    /// 全量错误行数（不受尾窗影响；与 `RawWindow` 的计数同源）。
    ///
    /// 与 [`Self::error_lines`]（尾窗里筛出的错误行**文本**）不是一回事：这个是整场的**计数**。
    pub error_line_count: u32,
    /// 崩溃现场文件（crash-report / hs_err / latest.log）。
    pub artifacts: Vec<CrashArtifact>,
    /// 脱敏后的完整 argv。
    pub argv: Vec<String>,
    /// 最大堆（MiB）。
    pub memory_mb: Option<u32>,
    /// Java 主版本。
    pub java_major: u32,
    /// Java 位数（32 / 64）。
    pub java_bits: u32,
    /// Java 可执行文件。
    pub java_binary: PathBuf,
    /// 运行目录（`crash-reports/`、`logs/latest.log` 都在它下面）。
    pub game_dir: PathBuf,
    /// 本会话的启动时刻：只采修改时间不早于它的现场文件（别把上一局的崩溃算到这一局）。
    pub started_at: SystemTime,
}

impl DiagnosisRequest {
    /// 错误级日志行（M15 规则匹配的主输入）。
    pub fn error_lines(&self) -> Vec<String> {
        self.log_lines
            .iter()
            .filter(|line| line.is_error())
            .map(|line| line.text.clone())
            .collect()
    }

    /// 全部日志拼成文本（M15 自己的 `LogBuffer` 也能直接用 `log_lines`）。
    pub fn log_text(&self) -> String {
        let mut text = String::new();
        for line in &self.log_lines {
            text.push_str(&line.text);
            text.push('\n');
        }
        text
    }

    /// 一句话摘要（日志/UI 展示）。
    pub fn summary(&self) -> String {
        format!(
            "会话 {} 退出：[{}]；错误行 {}；现场文件 {}；需诊断={}",
            self.session_id,
            self.exit.summary(),
            self.error_lines().len(),
            self.artifacts.len(),
            self.exit.needs_diagnosis
        )
    }
}
