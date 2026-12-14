//! M684：版本安装（`dto::install_reasons` 的 27 条码）的**接线表**。
//!
//! 从 `keys.rs` 拆出（那边已 387 行，27 条映射塞不进去）。判据仍在 `keys.rs`：`table()` 把本表
//! 与主表 / 内容安装段合成一条序列，`of` 与守卫都只认那里。
//!
//! 中文句与码的对照表见 `crates/presenter/src/dto/install_reasons.rs`。

use unlucky_i18n::Key;
use unlucky_presenter::dto::{
    INSTALL_CANCELLED_CODE, INSTALL_ERROR_CODE, INSTALL_ERROR_HINT_CODE, INSTALL_FINISHED_CODE,
    INSTALL_INCOMPLETE_CODE, INSTALL_JAVA_MISSING_CODE, INSTALL_LIBRARIES_FAILED_CODE,
    INSTALL_LOG_HINT_CODE, INSTALL_METADATA_MISSING_CODE, INSTALL_METER_LOCK_CODE,
    INSTALL_NO_VERSION_CODE, INSTALL_PLAN_INCOMPLETE_CODE, INSTALL_PROCESSORS_DONE_CODE,
    INSTALL_PROCESSORS_ERROR_CODE, INSTALL_PROCESSORS_ERROR_HINT_CODE,
    INSTALL_PROCESSORS_LIBRARIES_CODE, INSTALL_PROCESSORS_PLANNING_CODE,
    INSTALL_PROCESSORS_RUNNING_CODE, INSTALL_PROCESSORS_STEP_CODE,
    INSTALL_PROCESSORS_STEP_SKIPPED_CODE, INSTALL_REGISTER_FAILED_CODE,
    INSTALL_STAGE_DOWNLOADING_CODE, INSTALL_STAGE_LOADER_DOWNLOADING_CODE,
    INSTALL_STAGE_PLANNING_CODE, INSTALL_STAGE_REGISTERING_CODE, INSTALL_UNKNOWN_LOADER_CODE,
    INSTALL_UNSUPPORTED_LOADER_CODE,
};

/// 码 → 目录 key（顺序与 `catalog/toast.rs` / `dto::install_reasons::INSTALL_REASON_CODES` 一致）。
pub(super) const TABLE: &[(&str, Key)] = &[
    (INSTALL_CANCELLED_CODE, Key::InstallCancelled),
    (INSTALL_NO_VERSION_CODE, Key::InstallNoVersion),
    (
        INSTALL_UNSUPPORTED_LOADER_CODE,
        Key::InstallUnsupportedLoader,
    ),
    (INSTALL_METER_LOCK_CODE, Key::InstallMeterLock),
    (INSTALL_STAGE_PLANNING_CODE, Key::InstallStagePlanning),
    (INSTALL_STAGE_REGISTERING_CODE, Key::InstallStageRegistering),
    (INSTALL_FINISHED_CODE, Key::InstallFinished),
    (INSTALL_REGISTER_FAILED_CODE, Key::InstallRegisterFailed),
    (INSTALL_ERROR_CODE, Key::InstallError),
    (INSTALL_ERROR_HINT_CODE, Key::InstallErrorHint),
    (INSTALL_INCOMPLETE_CODE, Key::InstallIncomplete),
    (INSTALL_LOG_HINT_CODE, Key::InstallLogHint),
    (INSTALL_PLAN_INCOMPLETE_CODE, Key::InstallPlanIncomplete),
    (INSTALL_STAGE_DOWNLOADING_CODE, Key::InstallStageDownloading),
    (INSTALL_UNKNOWN_LOADER_CODE, Key::InstallUnknownLoader),
    (
        INSTALL_STAGE_LOADER_DOWNLOADING_CODE,
        Key::InstallStageLoaderDownloading,
    ),
    (
        INSTALL_PROCESSORS_PLANNING_CODE,
        Key::InstallProcessorsPlanning,
    ),
    (
        INSTALL_PROCESSORS_LIBRARIES_CODE,
        Key::InstallProcessorsLibraries,
    ),
    (
        INSTALL_PROCESSORS_RUNNING_CODE,
        Key::InstallProcessorsRunning,
    ),
    (INSTALL_PROCESSORS_DONE_CODE, Key::InstallProcessorsDone),
    (INSTALL_PROCESSORS_STEP_CODE, Key::InstallProcessorsStep),
    (
        INSTALL_PROCESSORS_STEP_SKIPPED_CODE,
        Key::InstallProcessorsStepSkipped,
    ),
    (INSTALL_PROCESSORS_ERROR_CODE, Key::InstallProcessorsError),
    (
        INSTALL_PROCESSORS_ERROR_HINT_CODE,
        Key::InstallProcessorsErrorHint,
    ),
    (INSTALL_JAVA_MISSING_CODE, Key::InstallJavaMissing),
    (INSTALL_LIBRARIES_FAILED_CODE, Key::InstallLibrariesFailed),
    (INSTALL_METADATA_MISSING_CODE, Key::InstallMetadataMissing),
];
