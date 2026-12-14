//! 内容库的**失败分类**与**详情/版本列表** DTO（M162：在线内容源接上真数据）。
//!
//! 从 `dto/content.rs` 拆出（那个文件已贴 400 行硬线）。两件事放一起，因为它们都是
//! 「检索之后」的话：一次请求失败了要能说清是哪一类，选中一个项目要能拿到版本列表。
//!
//! # 为什么失败要分大类
//!
//! 无网时画「未联网，检查网络后重试」、站点 404 时画「换个关键词」是**两种界面**。
//! 只有字符串就只能靠 `contains("网络")` 猜文案，一改文案就失效；所以大类在 core 那一侧
//! （`OnlineErrorKind`）就分好了，这里只做一一映射，不重新判。
//!
//! # 详情为什么单独一条通道
//!
//! 检索结果里只有「支持哪些版本/加载器」（facets），拿不到「有哪些版本可以装」。
//! 版本列表是另一个端点（`/v2/project/{id}/version`），而且**只在选中某个项目时才需要**——
//! 跟着检索一起拉等于每页多 N 次请求。所以详情是一条独立命令/事件，页面选中才发。

use serde::{Deserialize, Serialize};

use super::{ContentKind, ContentSource};
use crate::dto::{LoaderKind, Reason};

/// 一次检索/详情失败的**大类**（M162：把「没联网」与「查无此项」分开）。
///
/// 为什么不是 `Option<String>`：无网时画「未联网，检查网络后重试」、站点 404 时画「换个关键词」
/// 是两件事；只有字符串就只能靠 `contains("网络")` 猜，一改文案就失效。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ContentFailureKind {
    /// 没联网 / 连不上站点（core 的 `OnlineErrorKind::NotConnected`）
    Offline,
    /// 站点说没有（404）
    NotFound,
    /// 站点出错（5xx / 退避后仍失败 / 限速）
    Server,
    /// 这条路走不通（缺密钥 / 没有可用下载地址 / 摘要格式不对）
    Unsupported,
    /// **站点有这个项目，但目标版本/加载器下没有条目**（M191；core 的 `FailureKind::Incompatible`）
    ///
    /// 与 [`Self::NotFound`] / [`Self::Offline`] 是**两种用户动作**：这里换版本或换加载器才有救，
    /// 重试同样的条件只会得到同一条结论。以前它落在 `Unsupported`（与「缺密钥」共用一档），
    /// 于是界面没法单独说「换个版本」——M191 把这一档单独拎出来。
    Incompatible,
    /// 其它（解析失败、本地 IO……）
    Other,
}

impl ContentFailureKind {
    /// 稳定字符串 id（日志 / 用例断言用，**不要改名**）。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Offline => "offline",
            Self::NotFound => "not_found",
            Self::Server => "server",
            Self::Unsupported => "unsupported",
            Self::Incompatible => "incompatible",
            Self::Other => "other",
        }
    }

    /// 是不是「所选版本/加载器下没有条目」（换版本/加载器才有救，重试没用）。
    #[must_use]
    pub const fn is_incompatible(self) -> bool {
        matches!(self, Self::Incompatible)
    }

    /// 是不是「没联网」（页面据此画独立的离线态，而不是通用失败态）。
    #[must_use]
    pub const fn is_offline(self) -> bool {
        matches!(self, Self::Offline)
    }
}

/// 一次检索/详情失败（大类 + 一句人读原因 + 可选的稳定码段）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentFailure {
    /// 大类
    pub kind: ContentFailureKind,
    /// 人读说明（原文来自 core / 站点）——**不上屏**。
    ///
    /// M683 起内容安装的**码化路径**：`detail` 降级为**日志 / 老事件回退**，装的是
    /// `code arg=value …` 的语言中立机器串（与 `LaunchFailureView.detail` 同一口径）；界面只读
    /// [`Self::reason`] / [`Self::reasons`]。M691 把检索 / 详情失败也接进这条纪律：`detail` 仍是
    /// core 原话（日志用），但界面只画 `reason`；缺 `reason` 才回退 `detail` 并留一行 diag
    /// （`app::view::toast::failure_detail`）。
    pub detail: String,
    /// 上屏的那**一句**（Toast / 页内红字用；M683 / M691）。`None` = 这条失败没有码（老路径 /
    /// 透传原文）。
    ///
    /// 多行摘要的**主句**（按 `kind` 选「用户接下来该做什么」那一句）；完整多行段在
    /// [`Self::reasons`]（面板用）。`code` 认不出时 UI 画 `prose`（这里落码本身）。
    ///
    /// 装箱是因为 [`ContentFailure`] 是大量 `Result` 的 `Err` 变体（`clippy::result_large_err`
    /// 按 128 字节判）；`Option<Box<Reason>>` 只有 8 字节，不影响调用方读 `code` / `args`。
    #[serde(default)]
    pub reason: Option<Box<Reason>>,
    /// 完整的多行摘要，每句一条 [`Reason`]（M683；`InstallProgressView.message_reasons` 的来源）。
    ///
    /// 面板把每句 `render_reason` 后用换行连起来；空 = 这条失败没有可键化的句子（回退 `detail`）。
    #[serde(default)]
    pub reasons: Vec<Reason>,
}

impl ContentFailure {
    /// 构造（没有稳定码；检索 / 详情失败与老路径用它）。
    #[must_use]
    pub fn new(kind: ContentFailureKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
            reason: None,
            reasons: Vec::new(),
        }
    }

    /// 单句失败（码 + 参数）：`reason` 与 `reasons` 同时填这一句。
    #[must_use]
    pub fn with_reason(mut self, reason: Reason) -> Self {
        self.reason = Some(Box::new(reason.clone()));
        self.reasons = vec![reason];
        self
    }

    /// 多行摘要：`primary` 是 Toast 要画的主句，`reasons` 是面板要逐句画的全量段。
    #[must_use]
    pub fn with_reason_lines(mut self, primary: Option<Reason>, reasons: Vec<Reason>) -> Self {
        self.reason = primary.map(Box::new);
        self.reasons = reasons;
        self
    }

    /// 没联网。
    #[must_use]
    pub fn offline(detail: impl Into<String>) -> Self {
        Self::new(ContentFailureKind::Offline, detail)
    }

    /// 这条路没通。
    #[must_use]
    pub fn unsupported(detail: impl Into<String>) -> Self {
        Self::new(ContentFailureKind::Unsupported, detail)
    }

    /// 没联网吗。
    #[must_use]
    pub const fn is_offline(&self) -> bool {
        self.kind.is_offline()
    }
}

impl std::fmt::Display for ContentFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}：{}", self.kind.as_str(), self.detail)
    }
}

/// 「取项目详情 + 版本列表」的请求（M162）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentDetailRequest {
    /// 项目 id
    pub project: String,
    /// 来源（M734 起两条源都接了详情；CF 缺 Key 时是 `cf_not_configured`，不是「端点未实现」）
    pub source: ContentSource,
    /// 内容类型（M734：CF 站点页的路径段由它决定；Modrinth 不使用）
    pub kind: ContentKind,
    /// 目标游戏版本（选版本用；`None` = 不限）
    pub game_version: Option<String>,
    /// 目标加载器（选版本用；`None` = 不限）
    pub loader: Option<LoaderKind>,
}

/// 一个可用版本（详情页「版本列表」的一行）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentVersionView {
    /// 版本 id
    pub id: String,
    /// 版本名
    pub name: String,
    /// 版本号
    pub number: String,
    /// 版本类型（`release` / `beta` / `alpha`）
    pub kind: String,
    /// 支持的游戏版本
    pub game_versions: Vec<String>,
    /// 支持的加载器
    pub loaders: Vec<String>,
    /// 发布日期（站点原文）
    pub published: String,
    /// 主文件名（`None` = 站点没给）
    pub file_name: Option<String>,
    /// 主文件字节数（`None` = 站点没给）
    pub file_size: Option<u64>,
}

/// 项目详情 + 版本列表（M162）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContentDetail {
    /// 项目 id
    pub project: String,
    /// 标题
    pub title: String,
    /// 简介
    pub description: String,
    /// 长文（markdown 原文；页面只当纯文本画前几行）
    pub body: String,
    /// 项目页外链（站点点此项目的主页）。`None` = 站点没给 / 主机不在白名单。
    ///
    /// M725：URL 由 presenter 拼装并过白名单（[`crate::dto::project_page_url`]），页面只把它
    /// 当成品串用——**不拼主机名、不判 scheme**；`None` 时不画「打开项目页」按钮。
    /// M734：CurseForge 的详情通道接通后，CF 项目也会带一个 `www.curseforge.com` 的站点页。
    #[serde(default)]
    pub source_url: Option<String>,
    /// 可用版本（**最新在前**，已按请求的版本/加载器过滤）
    pub versions: Vec<ContentVersionView>,
}

impl ContentDetail {
    /// 版本数量（页面「N 个可用版本」直接用）。
    #[must_use]
    pub fn version_count(&self) -> usize {
        self.versions.len()
    }
}

/// 站点原文的 ISO-8601 → 日期部分（`2024-05-01T…` → `2024-05-01`；短串原样返回）。
///
/// 两条源（Modrinth / CurseForge）都往 [`crate::dto::ContentHit::updated`] 与 [`ContentVersionView::published`]
/// 这两个字段里塞日期，**只有一份实现**：两个源各自裁一次的下场是同一个页面里两种日期格式
/// （`2026-02-03` 与 `2026-02-03T10:11:12Z`）。按字节取前 10 位；非 ASCII 边界会取不到，
/// 那时原样返回（宁可长一点，不 panic）。
#[must_use]
pub fn date_part(raw: &str) -> String {
    raw.get(..10).unwrap_or(raw).to_string()
}
