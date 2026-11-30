//! `rollback` 的类型面：升级尝试标记、启动记账、回滚原因与结论（M548 从 `rollback.rs` 拆出，
//! 那边贴着 400 行硬线）。
//!
//! 只搬形状、不搬判据：这些类型全部由 `rollback` 根 `pub use` 再导出，所以
//! `update::rollback::Attempt` 这类路径与 `rollback_io` 的 `use` 都逐字不变。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// 一次「新版启动尝试」的记账。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trial {
    /// 新版**第一次**被启动的时刻（毫秒 since UNIX_EPOCH；窗口从这里算）。
    pub started_ms: u64,
    /// 新版被启动过几次（含当前这次）。
    pub starts: u32,
}

/// 「升级尝试」标记：装上新版的那一刻写，进了主界面才清。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attempt {
    /// 格式版本（`SCHEMA`）。
    pub schema: u32,
    /// 旧版本号（回滚回去的就是它）。
    pub from: String,
    /// 新版本号（可能是起不来的那个）。
    pub to: String,
    /// 被替换的目标（启动器本体路径）。
    pub dest: PathBuf,
    /// 旧版本备份（[`crate::update::install`] 留在 dest 同目录的 `.ullold-*`）。
    pub backup: PathBuf,
    /// 标记写下的时刻（只用于诊断；判定看 [`Trial::started_ms`]）。
    pub written_ms: u64,
    /// 启动记账（`None` = 新版还一次都没被启动过）。
    pub trial: Option<Trial>,
}

/// 为什么会回滚（用户看到的那一格原因）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RollbackCause {
    /// 注册过不止一次启动，但都没进主界面 ⇒ 启动即崩。
    Crash,
    /// 只启动过一次、却过了窗口还没进主界面 ⇒ 启动阶段挂住 / 被杀。
    Timeout,
}

impl RollbackCause {
    /// 稳定 id（日志 / 诊断用；**不要改名**）。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Crash => "crash",
            Self::Timeout => "timeout",
        }
    }
}

/// 一条要告诉用户的结论属于哪一类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoticeKind {
    /// 已经退回上一版。
    RolledBack,
    /// 这一版之前已经回退过，这次不再自动回退。
    GaveUp,
    /// 该回滚但没搬动（旧版本还在备份名上）。
    RollbackFailed,
}

/// 一条给用户看的结论（壳层按 `kind` + `cause` 现求文案，这里不带任何自然语言）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    /// 哪一类结论。
    pub kind: NoticeKind,
    /// 回退到的旧版本号。
    pub from: String,
    /// 出问题的新版本号。
    pub to: String,
    /// 原因（`GaveUp` 沿用当初那次的原因）。
    pub cause: RollbackCause,
    /// 补充细节（只有 [`NoticeKind::RollbackFailed`] 会填；其余是空串）。
    pub detail: String,
}

/// 这次启动对「升级尝试」做了什么。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// 没有标记、标记不属于正在跑的这一版、或读不懂：什么都没做。
    Nothing,
    /// 登记（或累加）了一次新版启动，**没有**回滚（还在窗口内）。
    TrialRecorded,
    /// 已经回滚（旧版本回到了 `dest`）。
    RolledBack,
    /// 这个版本之前已经回退过：不再自动回滚，只给具名结论。
    GaveUp,
    /// 该回滚但搬运失败（旧版本还在备份名上，需要人工处理）。
    RollbackFailed,
}

/// [`super::reconcile`] 的返回值。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outcome {
    /// 做了什么。
    pub action: Action,
    /// 要**现在**告诉用户的结论（`None` = 一切正常，别弹任何东西）。
    ///
    /// 两个来源：上一次进程留下的一次性凭证（回滚进程当场死掉的那条路），或本次刚写下的。
    pub notice: Option<Notice>,
}

/// [`super::confirm`] 的返回值（成功路径**不产生任何用户可见结论**，这两格只用于日志与单测）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Confirmed {
    /// 有没有清掉标记（`false` = 本来就没有这一版待确认的标记）。
    pub marker_cleared: bool,
    /// 有没有删掉旧版本备份（`false` = 没有备份、或删不掉）。
    pub backup_removed: bool,
}
