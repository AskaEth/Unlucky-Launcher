//! Termux 系统包安装的错误类型（M700）。
//!
//! 中文原句留在 `termux.rs` 的构造点（CJK 基线按「路径 + 文本」记账，整块搬文件会被判新增），
//! 这里只放分类、稳定码、语言中立参数与 `Display`——`Display` 逐字等于旧 `String`。

use std::fmt;

use super::super::error::{JavaError, JavaErrorKind};
use crate::update::neutral::is_neutral_arg_value;

/// Termux 安装失败的稳定分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermuxErrorKind {
    /// 主源没有这个 Java 大版本。
    UnsupportedMajor,
    /// 当前宿主不是 Termux。
    NotTermux,
    /// 建安装工作区失败。
    Workspace,
    /// `spawn_blocking` 任务没能完成。
    Task,
    /// 写隔离的 `sources.list` 失败。
    SourcesWrite,
    /// 建 apt 的 lists/cache/archives 目录失败。
    TmpDir,
    /// `apt-get` 启动失败（找不到可执行文件等）。
    Apt,
    /// `apt-get` 非零退出。
    AptExit,
    /// 所有镜像都失败。
    Install,
}

impl TermuxErrorKind {
    /// 稳定错误码（ASCII；`termux.*`）。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnsupportedMajor => "termux.unsupported_major",
            Self::NotTermux => "termux.not_termux",
            Self::Workspace => "termux.workspace",
            Self::Task => "termux.task",
            Self::SourcesWrite => "termux.sources_write",
            Self::TmpDir => "termux.tmp_dir",
            Self::Apt => "termux.apt",
            Self::AptExit => "termux.apt_exit",
            Self::Install => "termux.install",
        }
    }
}

/// Termux 安装错误：分类 + 旧中文原句 + 语言中立参数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TermuxError {
    kind: TermuxErrorKind,
    message: String,
    hint: Option<&'static str>,
    args: Vec<(&'static str, String)>,
}

impl TermuxError {
    /// 构造（原句由 `termux.rs` 的构造点拼好传入）。
    #[must_use]
    pub(crate) fn new(kind: TermuxErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            hint: None,
            args: Vec::new(),
        }
    }

    /// 分类。
    #[must_use]
    pub const fn kind(&self) -> TermuxErrorKind {
        self.kind
    }

    /// 稳定错误码。
    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.kind.as_str()
    }

    /// 人读原句（与旧 `String` 逐字相同）。
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// 下一步提示（转成 [`JavaError`] 时一并带过去）。
    #[must_use]
    pub fn hint(&self) -> Option<&str> {
        self.hint
    }

    /// 语言中立的模板参数：`major` / `path` / `dir` / `status`。
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, String)> {
        self.args.clone()
    }

    /// 附加一个语言中立参数（非白名单 / 含 CJK 的值直接丢弃）。
    #[must_use]
    pub(crate) fn with_arg(mut self, key: &'static str, value: impl Into<String>) -> Self {
        if !TERMUX_ARG_KEYS.contains(&key) {
            return self;
        }
        let value = value.into();
        if is_neutral_arg_value(&value) {
            self.args.push((key, value));
        }
        self
    }

    /// 补一句提示。
    #[must_use]
    pub(crate) fn with_hint(mut self, hint: &'static str) -> Self {
        self.hint = Some(hint);
        self
    }
}

impl fmt::Display for TermuxError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for TermuxError {}

impl From<TermuxError> for JavaError {
    fn from(error: TermuxError) -> Self {
        let kind = match error.kind {
            TermuxErrorKind::UnsupportedMajor | TermuxErrorKind::NotTermux => {
                JavaErrorKind::Unsupported
            }
            TermuxErrorKind::Workspace
            | TermuxErrorKind::Task
            | TermuxErrorKind::SourcesWrite
            | TermuxErrorKind::TmpDir
            | TermuxErrorKind::Apt => JavaErrorKind::Io,
            TermuxErrorKind::AptExit | TermuxErrorKind::Install => JavaErrorKind::Network,
        };
        let TermuxError {
            message,
            hint,
            args,
            ..
        } = error;
        let mut java = JavaError::new(kind, message);
        if let Some(hint) = hint {
            java = java.with_hint(hint);
        }
        for (key, value) in args {
            java = java.with_arg(key, value);
        }
        java
    }
}

/// 白名单参数键（i18n 模板占位符）。
const TERMUX_ARG_KEYS: [&str; 4] = ["major", "path", "dir", "status"];

#[cfg(test)]
mod tests;
