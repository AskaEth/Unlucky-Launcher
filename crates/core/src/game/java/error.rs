//! Java 管理模块的错误形状：稳定分类 + 人读说明 + 下一步提示。
//!
//! 与 `core::game::install::InstallError` 同一个套路（分类进 `--json` 的 `error.code`，
//! 说明给人看，提示告诉用户下一步做什么），只是没有复用那个类型——安装层的错误语义
//! 绑在版本本体上，JDK 下载的失败面（API 不可达 / 无对应产物 / 解压后跑不起来）不一样。

use std::fmt;

use super::source::ChainLog;
use crate::download::{DownloadError, DownloadErrorKind};
use crate::update::neutral::is_neutral_arg_value;

/// 失败大类（CLI 映射成稳定错误码，脚本可分流）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JavaErrorKind {
    /// 网络侧：Adoptium API 不可达，或所有候选镜像源都失败。
    Network,
    /// 元数据不认识：API 返回体缺字段、空列表、要的大版本没有 GA 产物。
    Metadata,
    /// 摘要校验不符（镜像给了错内容）或 API 没给可用的 sha256。
    Integrity,
    /// 本地 IO：建目录 / 解压 / 落盘。
    Io,
    /// 当前平台没有对应的 Temurin 产物（架构不认识等）。
    Unsupported,
    /// 装完探测不到可用 java（解压成功但跑不起来 / 版本不符）。
    Probe,
}

impl JavaErrorKind {
    /// 稳定字符串 id（进 `--json` 的 `error.code`）。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Network => "java_network",
            Self::Metadata => "java_metadata",
            Self::Integrity => "java_integrity",
            Self::Io => "java_io",
            Self::Unsupported => "java_unsupported",
            Self::Probe => "java_probe",
        }
    }
}

/// Java 管理期错误。
///
/// `chain` 是**这次失败的回退链**（逐家试过的记录，M334 / 复审 r2 P2-1）：没有它，调用方只能
/// 把 `message` 里那句「没有装成 Java 8（试过 4）：temurin：…；oracle：…」整句往上抛——内部
/// id 与中文散文一起进界面，还要在调用方重新拼一遍「哪一家、为什么」。有了它，**安装编排只有
/// core 一处**（调用方只调一次 `java::install`），失败详情照样逐家可读。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JavaError {
    kind: JavaErrorKind,
    message: String,
    hint: Option<String>,
    /// 语言中立的模板参数（白名单见 [`Self::with_arg`]）。
    args: Option<Box<ErrorArgs>>,
    /// 回退链的执行记录（`None` = 还没走到任何一家，比如落点都解析不出来）。
    chain: Option<ChainLog>,
}

/// 语言中立的附加参数（空错误不分配）。
#[derive(Debug, Clone, PartialEq, Eq)]
struct ErrorArgs(Vec<(&'static str, String)>);

impl JavaError {
    /// 构造。
    #[must_use]
    pub fn new(kind: JavaErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            hint: None,
            args: None,
            chain: None,
        }
    }

    /// 挂上这次失败的回退链（**逐家结构**，不是一句话——拼接会把「哪一家、什么原因」丢掉）。
    #[must_use]
    pub fn with_chain(mut self, chain: ChainLog) -> Self {
        self.chain = Some(chain);
        self
    }

    /// 这次失败的回退链（`None` = 还没走到任何一家）。调用方据此逐家说「哪一家、为什么」。
    #[must_use]
    pub fn chain(&self) -> Option<&ChainLog> {
        self.chain.as_ref()
    }

    /// 补一句「下一步怎么办」。
    #[must_use]
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// 分类。
    #[must_use]
    pub const fn kind(&self) -> JavaErrorKind {
        self.kind
    }

    /// 稳定错误码。
    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.kind.as_str()
    }

    /// 语言中立的模板参数：`major` / `vendor` / `majors` / `path` / `status` / `dir`。
    ///
    /// 只放机器事实（版本号、发行版 id、逗号分隔的大版本、路径、HTTP 码）。
    /// 中文散文（[`Self::message`] / [`Self::hint`]）永远不在这里。
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, String)> {
        self.args
            .as_ref()
            .map_or_else(Vec::new, |args| args.0.clone())
    }

    /// 附加一个语言中立参数（键不在白名单内、或值含 CJK / 控制字符时直接丢弃）。
    #[must_use]
    pub fn with_arg(mut self, key: &'static str, value: impl Into<String>) -> Self {
        if !NEUTRAL_ARG_KEYS.contains(&key) {
            return self;
        }
        let value = value.into();
        if is_neutral_arg_value(&value) {
            self.args
                .get_or_insert_with(|| Box::new(ErrorArgs(Vec::new())))
                .0
                .push((key, value));
        }
        self
    }

    /// 人读说明。
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// 下一步提示。
    #[must_use]
    pub fn hint(&self) -> Option<&str> {
        self.hint.as_deref()
    }

    /// 在说明前面加一段上下文（保留分类与提示）。
    #[must_use]
    pub fn with_context(mut self, context: impl fmt::Display) -> Self {
        self.message = format!("{context}：{}", self.message);
        self
    }
}

impl fmt::Display for JavaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for JavaError {}

/// 白名单参数键（i18n 模板占位符；除此之外的键一律丢弃）。
const NEUTRAL_ARG_KEYS: [&str; 6] = ["major", "vendor", "majors", "path", "status", "dir"];

impl From<DownloadError> for JavaError {
    fn from(error: DownloadError) -> Self {
        let kind = match error.kind {
            DownloadErrorKind::Integrity => JavaErrorKind::Integrity,
            DownloadErrorKind::Io => JavaErrorKind::Io,
            DownloadErrorKind::InvalidRequest => JavaErrorKind::Metadata,
            DownloadErrorKind::NotFound
            | DownloadErrorKind::ServerError
            | DownloadErrorKind::Timeout
            | DownloadErrorKind::Network
            | DownloadErrorKind::RangeUnsupported
            | DownloadErrorKind::AllSourcesFailed => JavaErrorKind::Network,
        };
        let mut message = error.message.clone();
        if let Some(source) = &error.source {
            message.push_str(&format!("（源 {source}）"));
        }
        // 逐源失败摘要：没有这一段，「全部失败」在现场只能靠复现去猜（本轮真机验收就踩到了）。
        if !error.suppressed.is_empty() {
            message.push_str(&format!("；逐源明细：{}", error.suppressed.join(" / ")));
        }
        Self::new(kind, message)
    }
}

/// IO 错误包装（带上「在做什么 / 哪个路径」，日志里才追得动）。
#[must_use]
pub fn io_error(op: &'static str, path: impl fmt::Display, source: &std::io::Error) -> JavaError {
    let path = path.to_string();
    JavaError::new(JavaErrorKind::Io, format!("{op} 失败（{path}）：{source}"))
        .with_arg("path", path)
}

#[cfg(test)]
mod tests;
