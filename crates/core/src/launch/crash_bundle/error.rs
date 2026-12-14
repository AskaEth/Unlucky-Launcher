//! 诊断包写入失败的**类型化**错误（K6c）：稳定码 + 语言中立参数。
//!
//! ## 为什么从 `String` 收敛成类型
//!
//! 旧实现每个失败点都 `format!("建目录 {} 失败：{error}")` 交一句中文。CLI 打 stderr 没问题，
//! 但导出失败的那一句会原样进崩溃弹窗的 `{error}`——英文界面上就是一行中文（K6c 的现场）。
//! 治法与 `setting::error::SettingError`（M484）同一个形状：句子留在 core 的 [`Display`] 里给
//! 日志 / CLI，UI 按 [`BundleError::code`] + [`BundleError::args`] 用当前语言现求。
//!
//! ## 码表
//!
//! | 码 | 构造点 | 参数 |
//! |---|---|---|
//! | [`BundleError::CODE_DIR`] | 建目标父目录 | `{path}` `{reason}` |
//! | [`BundleError::CODE_PACK`] | 建 zip 文件 | `{path}` `{reason}` |
//! | [`BundleError::CODE_FINALIZE`] | `ZipWriter::finish` | `{reason}` |
//! | [`BundleError::CODE_ENTRY`] | 写条目（`start_file` / `write_all`） | `{entry}` `{reason}` |
//! | [`BundleError::CODE_ENTRY_MISSING`] | `{entry}` 清洗后为空（模板不含占位符） | — |
//!
//! `{path}` / `{entry}` 是用户机器上的路径或包内名（可能本来就含中文，与设置页 `{path}` 同一条
//! 口径）；`{reason}` **只放与系统界面语言无关的机器串**——`io::Error` 走
//! [`crate::setting::error::io_reason`]（`kind` + errno）。zip 的 `ZipError::Io` 内层也是
//! `io::Error`，所以同样走 [`zip_reason`] 中立化；其余 zip 变体的文本本来就是英文。
//! 所以英文界面渲染 `{args}` 不会带出中文。
//!
//! [`Display`]: std::fmt::Display

use std::io;
use std::path::{Path, PathBuf};

use crate::setting::error::io_reason;
use crate::update::neutral::clean_user_data_arg_value;

/// 把诊断包写到磁盘时可能断在哪一步。
#[derive(Debug)]
pub enum BundleError {
    /// 建目标父目录失败。
    Dir {
        /// 要建的目录。
        path: PathBuf,
        /// 底层错误。
        source: io::Error,
    },
    /// 建包文件（`File::create`）失败。
    Pack {
        /// 包的目标路径。
        path: PathBuf,
        /// 底层错误。
        source: io::Error,
    },
    /// 收尾（`ZipWriter::finish`）失败。
    Finalize {
        /// zip 层的错误文本（英文机器串）。
        reason: String,
    },
    /// 写条目开头的 `start_file` 失败。
    EntryStart {
        /// 包内条目名。
        entry: String,
        /// zip 层的错误文本（英文机器串）。
        reason: String,
    },
    /// 写条目正文的 `write_all` 失败。
    EntryWrite {
        /// 包内条目名。
        entry: String,
        /// 底层错误。
        source: io::Error,
    },
}

impl BundleError {
    /// 建目标父目录失败（`{path}` `{reason}`）。
    pub const CODE_DIR: &'static str = "bundle.dir";
    /// 建包文件失败（`{path}` `{reason}`）。
    pub const CODE_PACK: &'static str = "bundle.pack";
    /// 收尾失败（`{reason}`）。
    pub const CODE_FINALIZE: &'static str = "bundle.finalize";
    /// 写条目失败（`{entry}` `{reason}`）。
    pub const CODE_ENTRY: &'static str = "bundle.entry";
    /// `{path}` 清洗后为空（模板不含占位符）。
    pub const CODE_PATH_MISSING: &'static str = "bundle.path_missing";
    /// `{entry}` 清洗后为空（模板不含占位符）。
    pub const CODE_ENTRY_MISSING: &'static str = "bundle.entry_missing";

    /// 全部码（守卫遍历 / 接线表核对用）。
    pub const ALL_CODES: &'static [&'static str] = &[
        Self::CODE_DIR,
        Self::CODE_PACK,
        Self::CODE_FINALIZE,
        Self::CODE_ENTRY,
        Self::CODE_PATH_MISSING,
        Self::CODE_ENTRY_MISSING,
    ];

    /// 稳定码（UI 侧按它找模板）。
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Dir { .. } => Self::CODE_DIR,
            Self::Pack { .. } => Self::CODE_PACK,
            Self::Finalize { .. } => Self::CODE_FINALIZE,
            Self::EntryStart { .. } | Self::EntryWrite { .. } => Self::CODE_ENTRY,
        }
    }

    /// **实际使用的码**：用户数据占位符清洗后为空时换成对应的缺参码。
    ///
    /// - `Dir` / `Pack` 的 `{path}` → [`Self::CODE_PATH_MISSING`]；
    /// - `EntryStart` / `EntryWrite` 的 `{entry}` → [`Self::CODE_ENTRY_MISSING`]。
    #[must_use]
    pub fn effective_code(&self) -> &'static str {
        match self {
            Self::Dir { path, .. } | Self::Pack { path, .. } if path_is_missing(path) => {
                Self::CODE_PATH_MISSING
            }
            Self::EntryStart { entry, .. } | Self::EntryWrite { entry, .. }
                if entry_is_missing(entry) =>
            {
                Self::CODE_ENTRY_MISSING
            }
            Self::Dir { .. }
            | Self::Pack { .. }
            | Self::Finalize { .. }
            | Self::EntryStart { .. }
            | Self::EntryWrite { .. } => self.code(),
        }
    }

    /// 目录参数（名字与模板占位符逐字相同，调用方原样透传）。
    ///
    /// `{reason}` 一律是语言中立串：`io::Error` 走 [`io_reason`]（不拿操作系统的界面语言），
    /// zip 错误本来就是英文。父模块的 `Display` 那条通道照旧打 OS 原文（CLI 要那句子）。
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::Dir { path, source } | Self::Pack { path, source } => {
                let mut args = Vec::new();
                let cleaned = clean_user_data_arg_value(&path.display().to_string());
                if !cleaned.is_empty() {
                    args.push(("path", cleaned));
                }
                args.push(("reason", io_reason(source)));
                args
            }
            Self::Finalize { reason } => vec![("reason", reason.clone())],
            Self::EntryStart { entry, reason } => {
                let mut args = Vec::new();
                push_entry(&mut args, entry);
                args.push(("reason", reason.clone()));
                args
            }
            Self::EntryWrite { entry, source } => {
                let mut args = Vec::new();
                push_entry(&mut args, entry);
                args.push(("reason", io_reason(source)));
                args
            }
        }
    }
}

/// 路径清洗后是否为空（剥 Cc / Cf / Zl / Zp）。
fn path_is_missing(path: &Path) -> bool {
    clean_user_data_arg_value(&path.display().to_string()).is_empty()
}

/// 包内条目名清洗后是否为空（剥 Cc / Cf / Zl / Zp）。
fn entry_is_missing(entry: &str) -> bool {
    clean_user_data_arg_value(entry).is_empty()
}

/// 收一个 `{entry}` 参数（清洗后为空才丢弃）。
fn push_entry(args: &mut Vec<(&'static str, String)>, entry: &str) {
    let cleaned = clean_user_data_arg_value(entry);
    if !cleaned.is_empty() {
        args.push(("entry", cleaned));
    }
}

impl std::error::Error for BundleError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Dir { source, .. }
            | Self::Pack { source, .. }
            | Self::EntryWrite { source, .. } => Some(source),
            Self::Finalize { .. } | Self::EntryStart { .. } => None,
        }
    }
}

/// zip 层错误里**可**中立化的那一格：`ZipError::Io` 的内层是 `io::Error`，它的 `Display`
/// 随系统界面语言（中文 Windows 上就是「拒绝访问。」），直接 `to_string()` 会漏进英文界面。
///
/// 其余变体（`InvalidArchive` / `UnsupportedArchive` …）是 zip 自己的英文机器文本，原样保留。
pub(super) fn zip_reason(error: &zip::result::ZipError) -> String {
    match error {
        zip::result::ZipError::Io(source) => io_reason(source),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests;
