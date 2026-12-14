//! K8 / M714：安装错误 7 码（6 类 + 版本缺参码）+ installer 处理器错误 6 码的 args 夹具。
//!
//! 判据仍在 [`super::args_guard_extra`]（逐码覆盖 + En 无 CJK + 占位符填全）。
//! 夹具值口径：`path` / `file` / `version` 是用户数据位；`status` / `source` / `field` /
//! `library` 是诊断参数，这里只放语言中立样本。中文用户路径放行 / 中文诊断参数被拒由 core 的
//! `InstallError::with_arg` / `ProcessorError::with_arg` 单测守。

use unlucky_presenter::dto::{
    INSTALL_FAILURE_CANCELLED_CODE, INSTALL_FAILURE_INTEGRITY_CODE, INSTALL_FAILURE_IO_CODE,
    INSTALL_FAILURE_METADATA_CODE, INSTALL_FAILURE_NETWORK_CODE,
    INSTALL_FAILURE_VERSION_NOT_FOUND_CODE, INSTALL_VERSION_MISSING_CODE,
    PROCESSOR_FAILURE_FAILED_CODE, PROCESSOR_FAILURE_IO_CODE, PROCESSOR_FAILURE_JAVA_CODE,
    PROCESSOR_FAILURE_LIBRARY_CODE, PROCESSOR_FAILURE_OUTPUT_CODE, PROCESSOR_FAILURE_PLAN_CODE,
};

/// 每个码的**真实参数名 + 夹具值**（顺序同 `catalog/install_failure.rs`）。
pub(crate) const INSTALL_FAILURE_FIXTURES: &[(&str, &[(&str, &str)])] = &[
    (
        INSTALL_FAILURE_VERSION_NOT_FOUND_CODE,
        &[("version", "1.20.1")],
    ),
    // M714：缺参码没有参数（模板不含占位符）。
    (INSTALL_VERSION_MISSING_CODE, &[]),
    (
        INSTALL_FAILURE_NETWORK_CODE,
        &[("status", "timeout"), ("source", "bmclapi")],
    ),
    (INSTALL_FAILURE_INTEGRITY_CODE, &[("status", "integrity")]),
    (INSTALL_FAILURE_IO_CODE, &[("path", "D:/ULL/run/libraries")]),
    (
        INSTALL_FAILURE_METADATA_CODE,
        &[("file", "version_manifest_v2")],
    ),
    (INSTALL_FAILURE_CANCELLED_CODE, &[]),
    (PROCESSOR_FAILURE_PLAN_CODE, &[("library", "g:a:1")]),
    (PROCESSOR_FAILURE_JAVA_CODE, &[]),
    (
        PROCESSOR_FAILURE_LIBRARY_CODE,
        &[("library", "g:a:1"), ("path", "D:/ULL/libraries")],
    ),
    (
        PROCESSOR_FAILURE_FAILED_CODE,
        &[("library", "g:a:1"), ("status", "1")],
    ),
    (PROCESSOR_FAILURE_OUTPUT_CODE, &[("library", "g:a:1")]),
    (PROCESSOR_FAILURE_IO_CODE, &[("path", "D:/ULL/scratch")]),
];
