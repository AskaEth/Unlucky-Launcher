//! 下载错误：三态分类（同源重试 / 立刻换源 / 整体失败）+ 失败摘要。
//!
//! core 不引 `thiserror`（P0 阶段少一个依赖），手写 `Display`/`Error` 足够。

use std::fmt;

use serde::{Deserialize, Serialize};

use super::stall::{StallReason, StallReport, StallStage};

/// 错误分类：决定「同源重试」「立刻换源」还是「整体失败」。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadErrorKind {
    /// 请求本身不合法（不重试）。
    InvalidRequest,
    /// 404/410/403：该源没有这个资源，立刻换源。
    NotFound,
    /// 5xx / 429：同源退避重试。
    ServerError,
    /// 超时：同源退避重试，多次后换源。
    Timeout,
    /// 连接/传输层错误。
    Network,
    /// 校验不符：同源重试一次后换源（可能是镜像内容不一致）。
    Integrity,
    /// 服务器不支持 Range（内部用于退化单连接，不向上暴露为失败）。
    RangeUnsupported,
    /// 本地 IO 错误（不重试）。
    Io,
    /// 所有候选源都失败。
    AllSourcesFailed,
}

impl DownloadErrorKind {
    /// 稳定字符串 id。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::NotFound => "not_found",
            Self::ServerError => "server_error",
            Self::Timeout => "timeout",
            Self::Network => "network",
            Self::Integrity => "integrity",
            Self::RangeUnsupported => "range_unsupported",
            Self::Io => "io",
            Self::AllSourcesFailed => "all_sources_failed",
        }
    }

    /// 是否值得在同源上退避重试。
    #[must_use]
    pub const fn is_retryable(self) -> bool {
        matches!(
            self,
            Self::ServerError | Self::Timeout | Self::Network | Self::Integrity
        )
    }
}

/// 下载错误。
#[derive(Debug, Clone)]
pub struct DownloadError {
    /// 分类。
    pub kind: DownloadErrorKind,
    /// 出错的源（整体失败时为 `None`）。
    pub source: Option<String>,
    /// 人类可读描述。
    pub message: String,
    /// 已经尝试的次数（含本次）。
    pub attempts: usize,
    /// 其它候选源的失败摘要，便于诊断「到底哪一层挂了」。
    pub suppressed: Vec<String>,
    /// **叶子成因**：整体失败（[`DownloadErrorKind::AllSourcesFailed`]）之前，各候选源到底
    /// 是怎么挂的。
    ///
    /// 为什么需要它：候选源循环结束后只剩一条 `AllSourcesFailed`，上层（在线内容源、
    /// 导入补全、自更新）拿到它就无法区分「这个项目不存在（404）」与「没联网」——
    /// 前者要提示换关键词，后者要提示检查网络。`suppressed` 里虽然有文字，但从错误串里
    /// 反解状态码是靠文案猜，改一句提示就失效。
    ///
    /// 汇总规则（[`leaf_of`]）：全 404 ⇒ `NotFound`；出现 `Network`/`Timeout` ⇒ `Network`；
    /// 全 5xx ⇒ `ServerError`；混合按「网络错 > 5xx > 404」取最可诊断的那个。
    /// `None` = 没有汇总过（单源直接失败，或调用方自己构造的错误）。
    pub leaf: Option<DownloadErrorKind>,
    /// **失速现场**（M289）：卡在哪一段、已收/预期多少字节、多久没进展。
    ///
    /// 为什么挂在错误上而不是只拼进 `message`：上层（CLI、诊断页）要能不解字符串就分类；
    /// `message` 里也照抄一份（见 [`DownloadError::stalled`]），因为整体失败时
    /// `suppressed` 只搬 `message`，而那一行正是用户唯一看得见的「卡在哪」。
    /// `None` = 不是失速失败（或没带现场）。
    ///
    /// 为什么是 `Box`：`DownloadError` 已经贴着 clippy 的 `result_large_err` 上限
    /// （128 字节），再加 48 字节的现场会让**所有** `Result<_, DownloadError>` 变红；
    /// 失速是罕见事件，多一次分配换回小错误类型是划算的。
    pub stall: Option<Box<StallReport>>,
    /// 这次失败是不是发生在**连接阶段**（TCP 连不上 / 连接超时 / DNS 解析不了）。
    ///
    /// 唯一的置位点是 `super::http::send_bounded`——那里看得见 `reqwest::Error::is_connect()`。
    /// 引擎靠它区分「源级不可达（快速失败 + 本次会话封禁）」与「传输中的普通网络抖动」
    /// （后者照旧同源退避重试）。
    pub connect_failure: bool,
}

impl DownloadError {
    /// 构造错误。
    #[must_use]
    pub fn new(kind: DownloadErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            source: None,
            message: message.into(),
            attempts: 0,
            suppressed: Vec::new(),
            leaf: None,
            stall: None,
            connect_failure: false,
        }
    }

    /// 失速错误（`kind = Timeout`）：`message` 里带阶段 + 已收/预期/无进展三个数。
    ///
    /// 为什么 `message` 也要带一份：候选源外循环最后只剩下
    /// `format!("{source}: {message}")` 进 `suppressed`，上层拿到的就是这行字；
    /// 只把现场放在结构化字段里，用户照样只看到「下载失败」。
    #[must_use]
    pub fn stalled(stall: StallReport, context: impl fmt::Display) -> Self {
        Self::new(DownloadErrorKind::Timeout, format!("{context}：{stall}")).with_stall(stall)
    }

    /// 标注失速现场。
    #[must_use]
    pub fn with_stall(mut self, stall: StallReport) -> Self {
        self.stall = Some(Box::new(stall));
        self
    }

    /// 有现场就挂上（整体失败时把**最后一个**源的现场带上来；`None` 表示最后一次尝试
    /// 不是失速失败，那就别拿更早的源来冒充根因）。
    #[must_use]
    pub fn with_last_stall(mut self, stall: Option<StallReport>) -> Self {
        self.stall = stall.map(Box::new);
        self
    }

    /// 标注出错的源。
    #[must_use]
    pub fn with_source(mut self, source: impl Into<String>) -> Self {
        self.source = Some(source.into());
        self
    }

    /// 标注「连接阶段就失败」（见字段 [`DownloadError::connect_failure`]）。
    #[must_use]
    pub const fn with_connect_failure(mut self) -> Self {
        self.connect_failure = true;
        self
    }

    /// 这次失败是否发生在连接阶段（源级不可达的判据之一）。
    #[must_use]
    pub const fn is_connect_failure(&self) -> bool {
        self.connect_failure
    }

    /// 标注尝试次数。
    #[must_use]
    pub fn with_attempts(mut self, attempts: usize) -> Self {
        self.attempts = attempts;
        self
    }

    /// 汇总其它源的失败摘要。
    #[must_use]
    pub fn with_suppressed(mut self, suppressed: Vec<String>) -> Self {
        self.suppressed = suppressed;
        self
    }

    /// 标注整体失败之前的叶子成因。
    #[must_use]
    pub const fn with_leaf(mut self, leaf: DownloadErrorKind) -> Self {
        self.leaf = Some(leaf);
        self
    }

    /// **候选源循环的收尾**：一条 `AllSourcesFailed`，带逐源摘要、叶子成因与最后一次失速现场。
    ///
    /// 为什么收成一处：两条路径（文件下载 `engine::download`、文本下载 `bytes::download_bytes`）
    /// 以前各写一遍同样的
    /// `.with_suppressed(..).with_leaf(..).with_last_stall(..)`，结果 M318 在文件路径上漏了中间
    /// 那一行。而 [`Self::effective_kind`] 的三个消费者（`addon::online::transport`、
    /// `addon::import::fetch`、`download::font`）全靠叶子判定，于是「内容与声明不符」被读成
    /// 可容忍的网络失败，报告因而说了假话。
    ///
    /// 这三个后缀只在这里写，调用方只给素材（消息、逐源摘要、逐源叶子、失速现场）：
    /// 少写一行不再是「另一条路径的事」，而是这一处的事。
    #[must_use]
    pub fn all_sources_failed(
        message: impl Into<String>,
        suppressed: Vec<String>,
        kinds: impl IntoIterator<Item = DownloadErrorKind>,
        last_stall: Option<StallReport>,
    ) -> Self {
        Self::new(DownloadErrorKind::AllSourcesFailed, message)
            .with_suppressed(suppressed)
            .with_leaf(leaf_of(kinds))
            .with_last_stall(last_stall)
    }

    /// 最可诊断的成因：有叶子就用叶子，否则用自身的 kind。
    ///
    /// 上层（`addon::online::transport` / `addon::import::fetch`）靠这一处判定，不各自
    /// 再写一遍「AllSourcesFailed 到底算哪一类」。
    #[must_use]
    pub fn effective_kind(&self) -> DownloadErrorKind {
        if self.kind == DownloadErrorKind::AllSourcesFailed {
            return self.leaf.unwrap_or(self.kind);
        }
        self.kind
    }

    /// **整作业总期限用完**：分块作业的平均吞吐掉到 [`super::stall::MIN_AVG_THROUGHPUT`] 以下。
    ///
    /// 这是一个**链路级**判决（同一份字节、同一条链路），不是「这个源暂时不顺」。
    #[must_use]
    pub fn job_budget_exhausted(&self) -> bool {
        self.stall.as_deref().is_some_and(|stall| {
            stall.stage == StallStage::AwaitChunkJoin && stall.reason == StallReason::Deadline
        })
    }

    /// 这次失败值不值得再试一次。
    ///
    /// 除了 `kind.is_retryable()`，**整作业总期限用完不再重试**：每个候选源（乃至同一源的
    /// 每一次重试）都要再烧满一整个预算，而它是链路级判决——复审 r1 p2-2 的算术：188MB 在
    /// 20 KiB/s 上要 160 min，预算 100.3 min，按默认「每源 3 次 × 多个候选」重试会让用户
    /// 从「1.6 小时慢慢下完」变成「几小时反复重下，最后全部源失败」。
    #[must_use]
    pub fn is_retryable(&self) -> bool {
        !self.job_budget_exhausted() && self.kind.is_retryable()
    }

    /// 稳定码（M691 加法；诊断 / 遥测用，`Display` 的中文照旧不动）。
    ///
    /// 取的是**最可诊断的成因**（[`Self::effective_kind`]），不是折叠后的
    /// `AllSourcesFailed`：后者会把「404 / 没网 / 5xx」压成同一档。前缀 `download.` 与
    /// `stall::StallReport::CODE` 同族；今天没有目录条目消费它（上层的内容页走
    /// `OnlineError::code` / `CfError::code`），所以它是机器码而不是 i18n key。
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self.effective_kind() {
            DownloadErrorKind::InvalidRequest => "download.invalid_request",
            DownloadErrorKind::NotFound => "download.not_found",
            DownloadErrorKind::ServerError => "download.server_error",
            DownloadErrorKind::Timeout => "download.timeout",
            DownloadErrorKind::Network => "download.network",
            DownloadErrorKind::Integrity => "download.integrity",
            DownloadErrorKind::RangeUnsupported => "download.range_unsupported",
            DownloadErrorKind::Io => "download.io",
            DownloadErrorKind::AllSourcesFailed => "download.all_sources_failed",
        }
    }

    /// 结构化参数（M691 加法；语言中立）。
    ///
    /// 只放机器事实：尝试次数、出错源（站点 URL 的 host 或源 id）、以及失速现场的那几个数。
    /// **不放 `message` / `suppressed`**：它们是中文散文，进参数就等于给上屏留了后门
    /// （M691 的 P1 正是「中文原文被直画」）。
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, String)> {
        let mut args = vec![("attempts", self.attempts.to_string())];
        if let Some(source) = &self.source {
            args.push(("source", source.clone()));
        }
        if let Some(stall) = self.stall.as_deref() {
            args.extend(stall.args());
        }
        args
    }
}

/// 从各候选源的失败里汇总出**最可诊断**的叶子成因。
///
/// 规则（与 `online::transport` 的映射表配套，判据只此一处）：
///
/// | 各源的情况 | 叶子 |
/// |------------|------|
/// | 全部 404/410/403（`NotFound`） | `NotFound` |
/// | 出现 `Network` / `Timeout` | `Network` |
/// | 全部 5xx（`ServerError`） | `ServerError` |
/// | 其它（`Integrity` / `Io` / `InvalidRequest`） | 该条自己的 kind（后出现的赢） |
/// | 混合了 404 与 5xx | `ServerError`（比「不存在」更可诊断） |
///
/// `kinds` 为空时返回 `AllSourcesFailed`（调用方据此保留原 kind）。
#[must_use]
pub fn leaf_of(kinds: impl IntoIterator<Item = DownloadErrorKind>) -> DownloadErrorKind {
    let mut leaf = DownloadErrorKind::AllSourcesFailed;
    let mut rank = 0u8;
    for kind in kinds {
        let (candidate, weight) = match kind {
            DownloadErrorKind::Network | DownloadErrorKind::Timeout => {
                (DownloadErrorKind::Network, 4)
            }
            DownloadErrorKind::ServerError => (DownloadErrorKind::ServerError, 3),
            DownloadErrorKind::Integrity => (DownloadErrorKind::Integrity, 3),
            DownloadErrorKind::Io => (DownloadErrorKind::Io, 3),
            DownloadErrorKind::InvalidRequest => (DownloadErrorKind::InvalidRequest, 3),
            DownloadErrorKind::NotFound => (DownloadErrorKind::NotFound, 1),
            DownloadErrorKind::RangeUnsupported | DownloadErrorKind::AllSourcesFailed => (kind, 2),
        };
        if weight >= rank {
            rank = weight;
            leaf = candidate;
        }
    }
    leaf
}

impl fmt::Display for DownloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.source {
            Some(source) => write!(
                f,
                "[{}] {}（源 {}）",
                self.kind.as_str(),
                self.message,
                source
            ),
            None => write!(f, "[{}] {}", self.kind.as_str(), self.message),
        }
    }
}

impl std::error::Error for DownloadError {}

#[cfg(test)]
#[path = "error/tests.rs"]
mod tests;
