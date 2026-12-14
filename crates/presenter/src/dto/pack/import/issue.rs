//! 报告里**一条一条列出来的东西**：一条注记（带级别）与一个「搞不到」的文件（带成因）。
//!
//! ## 这一族放什么
//!
//! **一行一条、可逐条数**的东西：`ImportIssueView`（报告里的一句注记，带级别）与
//! `MissingFileView` / `MissingReasonView`（报告里的一条缺件，带成因）。它们的共同点是
//! 「`ImportReportView` 里那些 `Vec<…>` 的元素」——界面把每一个都画成一行。
//!
//! **不放**整份报告的属性：三态 / 阶段 / 取消三档 / processor 那一段各有自己的文件
//! （`super` 与 `processor.rs`），它们描述的是**整次导入**，不是一行。
//!
//! ## 下一件东西该加在哪
//!
//! 新的一种「逐条」条目（例如将来的「被覆盖的文件」）加在这里；新的一种「整份报告属性」加到
//! `super`（或像 `processor.rs` 那样自成一段）。`ImportReportView` 里出现新的 `Vec<T>` 时，
//! `T` 十有八九属于这里。
//!
//! 搬移说明：`MissingReasonView` / `MissingFileView` 是从 `super`（`dto/pack/import.rs`，加
//! M339 期间正好顶到 400 行）**原样**搬来的，`super` 的 `pub use` 让外部路径一个字都没变。

use serde::{Deserialize, Serialize};

use crate::dto::Reason;

/// 一条注记的**级别**（M339：core 数据里就写着，界面与命令行按它分档）。
///
/// 与 core 的 `ImportIssueLevel` 一一对应（`warning` / `note`）。**界面不许再按 `message_key`
/// 的前缀猜**：`pack.import.note.*` 前缀下既有「加载器没装」（告警）也有「登记成功」（注记）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportIssueLevelView {
    /// 要用户处理：东西没装上 / 可能起不来 / 语义降级。
    Warning,
    /// 事实陈述：成功确认、有意跳过、可选优化。
    Note,
}

impl ImportIssueLevelView {
    /// 稳定 slug（`--json` 与日志用）。
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Warning => "warning",
            Self::Note => "note",
        }
    }

    /// 从 slug 反解（`None` = 不认识的档位，**不猜**）。
    #[must_use]
    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug {
            "warning" => Some(Self::Warning),
            "note" => Some(Self::Note),
            _ => None,
        }
    }

    /// 是告警吗（分档标题与计数只认它）。
    #[must_use]
    pub const fn is_warning(self) -> bool {
        matches!(self, Self::Warning)
    }
}

/// 一条注记（级别 + 稳定码 + 上屏原因 / 人读细节）。
///
/// ## M692：`message` 是**细节**，不是上屏文案
///
/// 改前界面直接画 `message`（core 的中文原句 / 宿主拼的句子）。现在：
///
/// - [`Self::reason`]（`Option<Reason>`）才是上屏的那一句（`render_reason` → 目录模板）；
/// - [`Self::message`] 降级为**日志 / 老事件回退**——码认不出时界面才画它，并留一行 diag；
/// - [`Self::code`] 是 core / presenter 的稳定字符串（`--json` 与排查用，不上屏）。
///
/// 三条都在同一条记录里，于是「键化换的是句子住哪，不是把细节丢掉」这件事在类型上成立：
/// `reason` 有值而 `message` 仍保留 core 原话（M692 的硬要求）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportIssueView {
    /// 级别。
    pub level: ImportIssueLevelView,
    /// 渲染码（正常是 core 的 `message_key` 或宿主侧码；空基线路径时是
    /// `pack.import.path_missing`），与 `reason.code` 同源；本身不上屏。
    #[serde(default)]
    pub code: Option<String>,
    /// 人读细节（**只进日志 / 老事件回退**；M692 起不再直接上屏）。
    pub message: String,
    /// 上屏的原因（`None` = 这条还没键化，界面回退 `message` 并留 diag）。
    #[serde(default)]
    pub reason: Option<Reason>,
}

impl ImportIssueView {
    /// 一条告警（只有细节，没有码——demo / 老事件用）。
    #[must_use]
    pub fn warning(message: impl Into<String>) -> Self {
        Self::of(ImportIssueLevelView::Warning, message.into())
    }

    /// 一条注记（只有细节，没有码）。
    #[must_use]
    pub fn note(message: impl Into<String>) -> Self {
        Self::of(ImportIssueLevelView::Note, message.into())
    }

    /// 一条**键化**告警：`code` + 参数进 `reason`，`message` 仍留细节。
    #[must_use]
    pub fn warning_keyed(code: &str, message: impl Into<String>, reason: Reason) -> Self {
        Self::keyed(ImportIssueLevelView::Warning, code, message.into(), reason)
    }

    /// 一条**键化**注记。
    #[must_use]
    pub fn note_keyed(code: &str, message: impl Into<String>, reason: Reason) -> Self {
        Self::keyed(ImportIssueLevelView::Note, code, message.into(), reason)
    }

    fn of(level: ImportIssueLevelView, message: String) -> Self {
        Self {
            level,
            code: None,
            message,
            reason: None,
        }
    }

    fn keyed(level: ImportIssueLevelView, code: &str, message: String, reason: Reason) -> Self {
        Self {
            level,
            code: Some(code.to_string()),
            message,
            reason: Some(reason),
        }
    }
}

/// 一个文件「搞不到」的成因（**容忍**域）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MissingReasonView {
    /// 调用方没给 fetcher（离线导入）。
    Offline,
    /// 条目补不出下载地址（CF 缺 API 客户端 / `downloads` 为空）。
    NoSource,
    /// 尝试过但失败（404 / 网络）。
    FetchFailed,
}

impl MissingReasonView {
    /// 从 core 的 id 反解。
    #[must_use]
    pub fn from_slug(slug: &str) -> Option<Self> {
        match slug {
            "offline" => Some(Self::Offline),
            "no_source" => Some(Self::NoSource),
            "fetch_failed" => Some(Self::FetchFailed),
            _ => None,
        }
    }
}

/// 一个「搞不到」的文件（容忍，但逐条列出）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissingFileView {
    /// 实例内路径（CF 补全失败时没有）。
    pub path: Option<String>,
    /// 人读标识（CF 条目是 `projectID:fileID`，其余是路径）。
    pub display: String,
    /// 为什么搞不到。
    pub reason: MissingReasonView,
    /// 细节（错误原文）。
    pub detail: String,
}
