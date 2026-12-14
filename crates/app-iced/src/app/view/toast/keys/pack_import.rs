//! M692：整合包导入告警 / 致命失败的码 → 目录模板（`render_reason` 的查表源）。
//!
//! 码的产地是 core 与 presenter（`dto::pack::import_reasons`）；这里只做「码 → [`Key`]」。
//! 十类 core 致命失败各有两条 key：大类名（`LABELS`）与具体原因（`TABLE`）——界面那一块是三行，
//! 只键化一行会让英文界面剩下的那行仍是中文。
//!
//! 宿主侧四码复用 M336 的 `PackHost*` 句子（人读名是同一个 `PackHostTargetUnusable`）：同一句话
//! 只写一遍；M692 起宿主侧也走 `render_reason`，词仍从这里取。

use unlucky_i18n::Key;
use unlucky_presenter::dto::{
    IMPORT_BASELINE_PACK_MISMATCH_CODE, IMPORT_BASELINE_UNREADABLE_CODE, IMPORT_FATAL_FETCH_CODE,
    IMPORT_FATAL_INSTANCE_CODE, IMPORT_FATAL_INTEGRITY_CODE, IMPORT_FATAL_LOADER_CODE,
    IMPORT_FATAL_PACK_IO_CODE, IMPORT_FATAL_PACK_LIMITS_CODE, IMPORT_FATAL_PACK_METADATA_CODE,
    IMPORT_FATAL_PACK_SYMLINK_CODE, IMPORT_FATAL_PACK_TRAVERSAL_CODE,
    IMPORT_FATAL_PACK_UNSUPPORTED_CODE, IMPORT_HOST_CREATE_FAILED_CODE,
    IMPORT_HOST_INSTANCE_GONE_CODE, IMPORT_HOST_OCCUPIED_CODE, IMPORT_HOST_UNREADABLE_CODE,
    IMPORT_INSTANCE_BINDING_FAILED_CODE, IMPORT_INSTANCE_BOUND_CODE, IMPORT_PATH_MISSING_CODE,
};

/// 码 → 上屏原因模板（`render_reason` 只查这张表）。
pub(super) const TABLE: &[(&str, Key)] = &[
    // 告警 / 注记
    (
        IMPORT_BASELINE_UNREADABLE_CODE,
        Key::PackImportIssueBaselineUnreadable,
    ),
    // M712：基线路径清洗后为空
    (IMPORT_PATH_MISSING_CODE, Key::PackImportPathMissing),
    (
        IMPORT_BASELINE_PACK_MISMATCH_CODE,
        Key::PackImportIssueBaselinePackMismatch,
    ),
    (
        IMPORT_INSTANCE_BOUND_CODE,
        Key::PackImportIssueInstanceBound,
    ),
    (
        IMPORT_INSTANCE_BINDING_FAILED_CODE,
        Key::PackImportIssueInstanceBindingFailed,
    ),
    // core 致命失败十类
    (
        IMPORT_FATAL_PACK_UNSUPPORTED_CODE,
        Key::PackFatalUnsupported,
    ),
    (IMPORT_FATAL_PACK_METADATA_CODE, Key::PackFatalMetadata),
    (IMPORT_FATAL_PACK_TRAVERSAL_CODE, Key::PackFatalTraversal),
    (IMPORT_FATAL_PACK_SYMLINK_CODE, Key::PackFatalSymlink),
    (IMPORT_FATAL_PACK_LIMITS_CODE, Key::PackFatalLimits),
    (IMPORT_FATAL_PACK_IO_CODE, Key::PackFatalIo),
    (IMPORT_FATAL_INTEGRITY_CODE, Key::PackFatalIntegrity),
    (IMPORT_FATAL_FETCH_CODE, Key::PackFatalFetch),
    (IMPORT_FATAL_LOADER_CODE, Key::PackFatalLoader),
    (IMPORT_FATAL_INSTANCE_CODE, Key::PackFatalInstance),
    // 宿主侧（M336 的句子）
    (IMPORT_HOST_OCCUPIED_CODE, Key::PackHostOccupied),
    (IMPORT_HOST_UNREADABLE_CODE, Key::PackHostUnreadable),
    (IMPORT_HOST_CREATE_FAILED_CODE, Key::PackHostCreateFailed),
    (IMPORT_HOST_INSTANCE_GONE_CODE, Key::PackHostInstanceGone),
];

/// 致命块的「大类名」：core 十类各一条，宿主侧四码共用一句。
pub(super) const LABELS: &[(&str, Key)] = &[
    (
        IMPORT_FATAL_PACK_UNSUPPORTED_CODE,
        Key::PackFatalLabelUnsupported,
    ),
    (IMPORT_FATAL_PACK_METADATA_CODE, Key::PackFatalLabelMetadata),
    (
        IMPORT_FATAL_PACK_TRAVERSAL_CODE,
        Key::PackFatalLabelTraversal,
    ),
    (IMPORT_FATAL_PACK_SYMLINK_CODE, Key::PackFatalLabelSymlink),
    (IMPORT_FATAL_PACK_LIMITS_CODE, Key::PackFatalLabelLimits),
    (IMPORT_FATAL_PACK_IO_CODE, Key::PackFatalLabelIo),
    (IMPORT_FATAL_INTEGRITY_CODE, Key::PackFatalLabelIntegrity),
    (IMPORT_FATAL_FETCH_CODE, Key::PackFatalLabelFetch),
    (IMPORT_FATAL_LOADER_CODE, Key::PackFatalLabelLoader),
    (IMPORT_FATAL_INSTANCE_CODE, Key::PackFatalLabelInstance),
    (IMPORT_HOST_OCCUPIED_CODE, Key::PackHostTargetUnusable),
    (IMPORT_HOST_UNREADABLE_CODE, Key::PackHostTargetUnusable),
    (IMPORT_HOST_CREATE_FAILED_CODE, Key::PackHostTargetUnusable),
    (IMPORT_HOST_INSTANCE_GONE_CODE, Key::PackHostTargetUnusable),
];

/// 致命块的大类名（码不在表里 ⇒ `None`，调用方回退 DTO 的 `label`）。
pub(crate) fn label_of(code: &str) -> Option<Key> {
    LABELS
        .iter()
        .find(|(name, _)| *name == code)
        .map(|(_, key)| *key)
}
