//! K8：安装错误（`core::game::install::InstallError` 六类）与 installer 处理器错误
//! （`core::addon::loader::processors::ProcessorError` 六类）→ 目录 `Key`。
//!
//! 段位与 `mods_saves_failure::TABLE` 同形，由父模块 [`super::table`] 串成一条序列。

use unlucky_i18n::Key;
use unlucky_presenter::dto::{
    INSTALL_FAILURE_CANCELLED_CODE, INSTALL_FAILURE_INTEGRITY_CODE, INSTALL_FAILURE_IO_CODE,
    INSTALL_FAILURE_METADATA_CODE, INSTALL_FAILURE_NETWORK_CODE,
    INSTALL_FAILURE_VERSION_NOT_FOUND_CODE, INSTALL_VERSION_MISSING_CODE,
    PROCESSOR_FAILURE_FAILED_CODE, PROCESSOR_FAILURE_IO_CODE, PROCESSOR_FAILURE_JAVA_CODE,
    PROCESSOR_FAILURE_LIBRARY_CODE, PROCESSOR_FAILURE_OUTPUT_CODE, PROCESSOR_FAILURE_PLAN_CODE,
};

/// 安装错误 6 条 + 处理器错误 6 条（顺序 = `catalog/install_failure.rs`）。
pub(super) const TABLE: &[(&str, Key)] = &[
    (
        INSTALL_FAILURE_VERSION_NOT_FOUND_CODE,
        Key::InstallFailureVersionNotFound,
    ),
    // M714：版本 id 被 `with_arg` 拒掉（空 / CJK）后的缺参码。
    (INSTALL_VERSION_MISSING_CODE, Key::InstallVersionMissing),
    (INSTALL_FAILURE_NETWORK_CODE, Key::InstallFailureNetwork),
    (INSTALL_FAILURE_INTEGRITY_CODE, Key::InstallFailureIntegrity),
    (INSTALL_FAILURE_IO_CODE, Key::InstallFailureIo),
    (INSTALL_FAILURE_METADATA_CODE, Key::InstallFailureMetadata),
    (INSTALL_FAILURE_CANCELLED_CODE, Key::InstallFailureCancelled),
    (PROCESSOR_FAILURE_PLAN_CODE, Key::ProcessorFailurePlan),
    (PROCESSOR_FAILURE_JAVA_CODE, Key::ProcessorFailureJava),
    (PROCESSOR_FAILURE_LIBRARY_CODE, Key::ProcessorFailureLibrary),
    (PROCESSOR_FAILURE_FAILED_CODE, Key::ProcessorFailureFailed),
    (PROCESSOR_FAILURE_OUTPUT_CODE, Key::ProcessorFailureOutput),
    (PROCESSOR_FAILURE_IO_CODE, Key::ProcessorFailureIo),
];
