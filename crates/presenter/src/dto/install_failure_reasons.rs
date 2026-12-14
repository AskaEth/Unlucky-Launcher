//! K8：安装链残留的**稳定码**（`core::game::install::InstallError` 六类 +
//! `core::addon::loader::processors::ProcessorError` 六类）。
//!
//! 码的产地是 core：`InstallErrorKind::as_str()` / `ProcessorErrorKind::as_str()`（`install_*` /
//! `processor_*`）。本表存在只为让 app-iced 的接线表 / 夹具能按**集合**遍历——`unlucky_i18n::Key`
//! 过不了进程边界，UI 只能认字符串码。
//!
//! | 码 | 参数 |
//! |---|---|
//! | [`INSTALL_FAILURE_VERSION_NOT_FOUND_CODE`] | `{version}` |
//! | [`INSTALL_VERSION_MISSING_CODE`] | —（`{version}` 清洗后为空） |
//! | [`INSTALL_FAILURE_NETWORK_CODE`] | `{status}` `{source}` |
//! | [`INSTALL_FAILURE_INTEGRITY_CODE`] | `{status}` |
//! | [`INSTALL_FAILURE_IO_CODE`] | `{path}` `{field}` |
//! | [`INSTALL_FAILURE_METADATA_CODE`] | `{file}` `{version}` `{path}` `{field}` |
//! | [`INSTALL_FAILURE_CANCELLED_CODE`] | — |
//! | [`PROCESSOR_FAILURE_PLAN_CODE`] | `{library}` |
//! | [`PROCESSOR_FAILURE_JAVA_CODE`] | — |
//! | [`PROCESSOR_FAILURE_LIBRARY_CODE`] | `{library}` `{path}` |
//! | [`PROCESSOR_FAILURE_FAILED_CODE`] | `{library}` `{status}` |
//! | [`PROCESSOR_FAILURE_OUTPUT_CODE`] | `{library}` |
//! | [`PROCESSOR_FAILURE_IO_CODE`] | `{path}` |
//!
//! 模板只引用**生产上一定有值**的键（`version` / `status`），其余事实作为参数随 `Reason` 过边界
//! （日志 / 后续句子可用）。中文 `Display` / hint / stderr 尾部一律留在 `prose`，不进模板。

use unlucky_core::addon::loader::processors::ProcessorErrorKind;
use unlucky_core::game::install::{InstallError, InstallErrorKind};

/// 版本 id 在清单与本地 `versions/` 下都不存在。
pub const INSTALL_FAILURE_VERSION_NOT_FOUND_CODE: &str = InstallErrorKind::VersionNotFound.as_str();
/// M714：版本 id 为空 / 含 CJK 被 `with_arg` 拒掉时的缺参码（模板不含占位符）。
pub const INSTALL_VERSION_MISSING_CODE: &str = InstallError::CODE_VERSION_MISSING;
/// 网络侧失败。
pub const INSTALL_FAILURE_NETWORK_CODE: &str = InstallErrorKind::Network.as_str();
/// 内容校验不符。
pub const INSTALL_FAILURE_INTEGRITY_CODE: &str = InstallErrorKind::Integrity.as_str();
/// 本地 IO 失败。
pub const INSTALL_FAILURE_IO_CODE: &str = InstallErrorKind::Io.as_str();
/// 元数据解析失败。
pub const INSTALL_FAILURE_METADATA_CODE: &str = InstallErrorKind::Metadata.as_str();
/// 用户取消。
pub const INSTALL_FAILURE_CANCELLED_CODE: &str = InstallErrorKind::Cancelled.as_str();
/// installer profile 形状不对。
pub const PROCESSOR_FAILURE_PLAN_CODE: &str = ProcessorErrorKind::Plan.as_str();
/// 找不到可用的 Java。
pub const PROCESSOR_FAILURE_JAVA_CODE: &str = ProcessorErrorKind::Java.as_str();
/// processor 依赖不在盘上。
pub const PROCESSOR_FAILURE_LIBRARY_CODE: &str = ProcessorErrorKind::Library.as_str();
/// 外调 java 非零退出。
pub const PROCESSOR_FAILURE_FAILED_CODE: &str = ProcessorErrorKind::Failed.as_str();
/// processor 产物没落盘。
pub const PROCESSOR_FAILURE_OUTPUT_CODE: &str = ProcessorErrorKind::Output.as_str();
/// processor 段本地 IO 失败。
pub const PROCESSOR_FAILURE_IO_CODE: &str = ProcessorErrorKind::Io.as_str();

/// 全部安装错误码（顺序 = `catalog/install_failure.rs` 的声明顺序，缺参码紧随其模板）。
pub const INSTALL_FAILURE_CODES: &[&str] = &[
    INSTALL_FAILURE_VERSION_NOT_FOUND_CODE,
    INSTALL_VERSION_MISSING_CODE,
    INSTALL_FAILURE_NETWORK_CODE,
    INSTALL_FAILURE_INTEGRITY_CODE,
    INSTALL_FAILURE_IO_CODE,
    INSTALL_FAILURE_METADATA_CODE,
    INSTALL_FAILURE_CANCELLED_CODE,
];

/// 全部 installer 处理器错误码（顺序 = `catalog/install_failure.rs` 的声明顺序）。
pub const PROCESSOR_FAILURE_CODES: &[&str] = &[
    PROCESSOR_FAILURE_PLAN_CODE,
    PROCESSOR_FAILURE_JAVA_CODE,
    PROCESSOR_FAILURE_LIBRARY_CODE,
    PROCESSOR_FAILURE_FAILED_CODE,
    PROCESSOR_FAILURE_OUTPUT_CODE,
    PROCESSOR_FAILURE_IO_CODE,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_matches_the_core_variant() {
        for kind in [
            InstallErrorKind::VersionNotFound,
            InstallErrorKind::Network,
            InstallErrorKind::Integrity,
            InstallErrorKind::Io,
            InstallErrorKind::Metadata,
            InstallErrorKind::Cancelled,
        ] {
            assert!(
                INSTALL_FAILURE_CODES.contains(&kind.as_str()),
                "{kind:?} 的码没进表"
            );
        }
        for kind in [
            ProcessorErrorKind::Plan,
            ProcessorErrorKind::Java,
            ProcessorErrorKind::Library,
            ProcessorErrorKind::Failed,
            ProcessorErrorKind::Output,
            ProcessorErrorKind::Io,
        ] {
            assert!(
                PROCESSOR_FAILURE_CODES.contains(&kind.as_str()),
                "{kind:?} 的码没进表"
            );
        }
        assert_eq!(INSTALL_FAILURE_CODES.len(), 7, "6 类 + 版本缺参码");
        assert_eq!(PROCESSOR_FAILURE_CODES.len(), 6);
    }

    #[test]
    fn every_code_is_ascii_and_unique() {
        for code in INSTALL_FAILURE_CODES.iter().chain(PROCESSOR_FAILURE_CODES) {
            assert!(code.is_ascii(), "{code}");
            assert!(
                code.starts_with("install_")
                    || code.starts_with("install.")
                    || code.starts_with("processor_"),
                "{code}"
            );
        }
        let mut sorted: Vec<&str> = INSTALL_FAILURE_CODES
            .iter()
            .chain(PROCESSOR_FAILURE_CODES)
            .copied()
            .collect();
        let count = sorted.len();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), count, "码表里有重复项");
    }

    /// M714：缺参码与 core 的 `effective_code()` 同源；语义码与 `Display` 不动。
    #[test]
    fn version_missing_follows_the_core_effective_code() {
        let missing = InstallError::version_not_found("版本一");
        assert_eq!(missing.code(), INSTALL_FAILURE_VERSION_NOT_FOUND_CODE);
        assert_eq!(missing.effective_code(), INSTALL_VERSION_MISSING_CODE);
        assert!(missing.to_string().contains("版本一"), "Display 原文不动");

        let named = InstallError::version_not_found("1.21.4");
        assert_eq!(
            named.effective_code(),
            INSTALL_FAILURE_VERSION_NOT_FOUND_CODE
        );
    }
}
