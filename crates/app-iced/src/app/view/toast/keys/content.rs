//! M683：内容安装摘要 / 依赖计划失败的**码 → 目录 Key**（从 `keys.rs` 拆出：那边已 382 行，
//! 21 条接线塞不进去）。
//!
//! 码住在 presenter 的 `dto::content_reasons`；这里只负责「这个码用哪条译文」。判据与主表同一条
//! （`keys::of` 会 chain 本表），所以 `toast/tests.rs` 的逐码覆盖与英文渲染守卫把这里一起扫。
//!
//! 顺序与 `catalog/toast.rs` 链尾的声明顺序一致；新增一条码必须同时改 `content_reasons` 的码表、
//! 本表与 `args_guard_content.rs` 的夹具。

use unlucky_i18n::Key;
use unlucky_presenter::dto::{
    CONTENT_INSTALL_ALREADY_INSTALLED_CODE, CONTENT_INSTALL_CURSEFORGE_UNSUPPORTED_CODE,
    CONTENT_INSTALL_DEPENDENCY_LINE_CODE, CONTENT_INSTALL_DESCRIBE_CODE,
    CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE, CONTENT_INSTALL_DOWNLOAD_PLAN_CODE,
    CONTENT_INSTALL_FILE_CODE, CONTENT_INSTALL_INCOMPATIBLE_CODE, CONTENT_INSTALL_INSTALLED_CODE,
    CONTENT_INSTALL_INSTALLED_WITH_DEPS_CODE, CONTENT_INSTALL_KIND_UNSUPPORTED_CODE,
    CONTENT_INSTALL_MKDIR_FAILED_CODE, CONTENT_INSTALL_NOTHING_CODE,
    CONTENT_INSTALL_NOTHING_TO_DOWNLOAD_CODE, CONTENT_INSTALL_RETRY_ONLY_CODE,
    CONTENT_INSTALL_SKIPPED_CODE, CONTENT_INSTALL_SKIPPED_PRESENT_CODE,
    CONTENT_INSTALL_TRUNCATED_CODE, CONTENT_INSTALL_UNREACHABLE_CODE,
    CONTENT_INSTALL_UNRESOLVED_ITEM_CODE, CONTENT_INSTALL_UNRESOLVED_NOTE_CODE,
    CONTENT_INSTALL_VERSION_MISSING_CODE,
};

/// 内容安装段：`(稳定码, 目录 key)`。
pub(super) const TABLE: &[(&str, Key)] = &[
    (
        CONTENT_INSTALL_INCOMPATIBLE_CODE,
        Key::ContentInstallReportIncompatible,
    ),
    (
        CONTENT_INSTALL_UNREACHABLE_CODE,
        Key::ContentInstallReportUnreachable,
    ),
    (
        CONTENT_INSTALL_ALREADY_INSTALLED_CODE,
        Key::ContentInstallReportAlreadyInstalled,
    ),
    (
        CONTENT_INSTALL_SKIPPED_PRESENT_CODE,
        Key::ContentInstallReportSkippedPresent,
    ),
    (
        CONTENT_INSTALL_TRUNCATED_CODE,
        Key::ContentInstallReportTruncated,
    ),
    (
        CONTENT_INSTALL_RETRY_ONLY_CODE,
        Key::ContentInstallReportRetryOnly,
    ),
    (CONTENT_INSTALL_DESCRIBE_CODE, Key::ContentInstallDescribe),
    (
        CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE,
        Key::ContentInstallDescribeRequired,
    ),
    (
        CONTENT_INSTALL_VERSION_MISSING_CODE,
        Key::ContentInstallVersionMissing,
    ),
    (
        CONTENT_INSTALL_UNRESOLVED_ITEM_CODE,
        Key::ContentInstallUnresolvedItem,
    ),
    (
        CONTENT_INSTALL_UNRESOLVED_NOTE_CODE,
        Key::ContentInstallUnresolvedNote,
    ),
    (CONTENT_INSTALL_NOTHING_CODE, Key::ContentInstallNothing),
    (
        CONTENT_INSTALL_DEPENDENCY_LINE_CODE,
        Key::ContentInstallDependencyLine,
    ),
    (CONTENT_INSTALL_INSTALLED_CODE, Key::ContentInstallInstalled),
    (
        CONTENT_INSTALL_INSTALLED_WITH_DEPS_CODE,
        Key::ContentInstallInstalledWithDeps,
    ),
    (CONTENT_INSTALL_SKIPPED_CODE, Key::ContentInstallSkipped),
    (
        CONTENT_INSTALL_KIND_UNSUPPORTED_CODE,
        Key::ContentInstallKindUnsupported,
    ),
    (
        CONTENT_INSTALL_MKDIR_FAILED_CODE,
        Key::ContentInstallMkdirFailed,
    ),
    (
        CONTENT_INSTALL_CURSEFORGE_UNSUPPORTED_CODE,
        Key::ContentInstallCurseforgeUnsupported,
    ),
    (
        CONTENT_INSTALL_NOTHING_TO_DOWNLOAD_CODE,
        Key::ContentInstallNothingToDownload,
    ),
    (
        CONTENT_INSTALL_DOWNLOAD_PLAN_CODE,
        Key::ContentInstallDownloadPlan,
    ),
    (CONTENT_INSTALL_FILE_CODE, Key::ContentInstallFile),
];
