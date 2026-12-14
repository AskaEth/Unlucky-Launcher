//! **稳定码 → 目录 `Key`** 的接线表（M475 起；M673 扩到全部原生 Toast 句）。
//!
//! ## 为什么需要这张表
//!
//! `unlucky_i18n::Key` 过不了进程边界（`i18n` 零依赖，不 derive `Serialize`），所以 presenter 那
//! 一侧只能给**字符串码**（`crates/presenter/src/toast.rs` 的 `*_CODE` 常量）。这张表是那些字符串
//! 在 UI 侧唯一的落点——与 `diagnose_keys_from_cause`（`cause_key` 字符串 → `DiagnoseKeys`）同一
//! 手法：一张显式表，而不是「拿变体名当协议」。
//!
//! ## 认不出会怎样
//!
//! [`of`] 返回 `None` ⇒ [`super::wording_of`] 退回 `Toast::text`（老事件 / 老 JSONL 的真实输入，
//! 那时没有 `key` 这个字段）。**不画空白胶囊**，也不静默画 `⟪missing:…⟫`：`text` 就是那一刻的
//! 全部真相，而新事件把 `text` 写成码本身（见 `Toast::keyed`）。
//!
//! ## 抓得住什么 / 抓不住什么
//!
//! - **抓得住**：表里每一条码在两套语言里都有译文（`toast::tests::every_code_in_the_table_has_translations`
//!   逐条 `render` 一遍，缺译会拿到 `⟪missing:…⟫`）；presenter 的 `toast::CODES` 与
//!   `dto::INSTANCE_REASON_CODES`（M676：闸门 / 删除清单）全都在这张表里，且表里**除了 K6c 的
//!   `BundleError` 五码**没有两张表之外的码（`toast::tests::every_presenter_code_maps_to_a_key`
//!   两个方向都查）。
//! - **抓不住**：presenter 明天**新增**一条码却忘了把它登记进 `toast::CODES` / `INSTANCE_REASON_CODES`
//!   ——那条会退回 `text`
//!   （画码本身），界面上看得出丑，但没有任何编译器能替它报错（两边没有共享的类型）。所以「新增码
//!   时同时改三处」（`*_CODE` 常量 / `CODES` / 本表）仍然是一条纪律，不是机器强制。

use unlucky_i18n::Key;
// M676：实例闸门 / 删除清单的稳定码住在 `dto`（`GateError` 的码表，见 `dto::instance_reasons`）。
use unlucky_presenter::dto::{
    DELETE_PROFILES_READ_FAILED_AFTER_DIR_CODE, DELETE_PROFILES_READ_FAILED_CODE,
    DELETE_PROFILES_WRITE_FAILED_AFTER_DIR_CODE, DELETE_PROFILES_WRITE_FAILED_CODE,
    DUPLICATE_CONFIG_READ_FAILED_CODE, DUPLICATE_COPY_FILE_FAILED_CODE, DUPLICATE_DISCOVERED_CODE,
    DUPLICATE_EXHAUSTED_CODE, DUPLICATE_MANIFEST_INVALID_JSON_CODE,
    DUPLICATE_MANIFEST_MISSING_CODE, DUPLICATE_MANIFEST_NOT_OBJECT_CODE,
    DUPLICATE_MANIFEST_SERIALIZE_FAILED_CODE, DUPLICATE_METADATA_FAILED_CODE,
    DUPLICATE_MKDIR_FAILED_CODE, DUPLICATE_NOT_IN_PROFILES_CODE, DUPLICATE_READ_DIR_FAILED_CODE,
    DUPLICATE_READ_MANIFEST_FAILED_CODE, DUPLICATE_REMOVE_OLD_MANIFEST_FAILED_CODE,
    DUPLICATE_RENAME_JAR_FAILED_CODE, DUPLICATE_ROLLBACK_FAILED_CODE, DUPLICATE_ROLLED_BACK_CODE,
    DUPLICATE_WRITE_CONFIG_FAILED_CODE, DUPLICATE_WRITE_MANIFEST_FAILED_CODE,
    DUPLICATE_WRITE_PROFILES_FAILED_CODE, GATE_ALREADY_EXISTS_CODE, GATE_BAD_SEGMENT_CODE,
    GATE_DIR_MISSING_CODE, GATE_LOCATE_FAILED_CODE, GATE_METADATA_FAILED_CODE,
    GATE_NOT_DIRECTORY_CODE, GATE_NOT_IN_SNAPSHOT_CODE, GATE_OUTSIDE_PARENT_CODE,
    GATE_PARENT_UNAVAILABLE_CODE, GATE_PROFILES_UNREADABLE_COPY_CODE,
    GATE_PROFILES_UNREADABLE_DELETE_CODE, GATE_STALE_CODE, GATE_SYMLINK_CODE,
    INSTANCE_PATH_MISSING_CODE, INSTANCE_REASON_MISSING_CODE,
};
// M679：启动受理 / 复核 与 打开 / 运行目录的稳定码（`dto::host_reasons`）。
use unlucky_presenter::dto::{
    LAUNCH_AMBIGUOUS_NAME_CODE, LAUNCH_INSTANCE_GONE_CODE, LAUNCH_NOT_IN_SNAPSHOT_CODE,
    LAUNCH_PROFILES_UNREADABLE_CODE, LAUNCH_ROOT_GONE_CODE, LAUNCH_SNAPSHOT_SCANNING_CODE,
    LAUNCH_VERSION_CHANGED_CODE, LAUNCH_VERSION_UNAVAILABLE_CODE, OPEN_URL_INVALID_CODE,
    OPEN_URL_LAUNCH_FAILED_CODE, RUN_DIR_CONFIG_READ_FAILED_CODE, RUN_DIR_DERIVE_FAILED_CODE,
};
use unlucky_presenter::toast::{
    CRASH_IMPORTED_CODE, CRASH_NOT_FOUND_CODE, CRASH_NO_FINDING_CODE, CRASH_READ_FAILED_CODE,
};
use unlucky_presenter::toast::{
    DELETED_CODE, DELETE_CLEANED_STALE_CODE, DELETE_DIR_FAILED_CODE, DELETE_NOTHING_TO_CLEAN_CODE,
    DELETE_WHILE_RUNNING_CODE, DELETING_IN_PROGRESS_CODE, DUPLICATED_CODE,
    DUPLICATE_WHILE_RUNNING_CODE, INSTALL_ALREADY_RUNNING_CODE, INSTALL_DONE_CODE,
    INSTANCE_NOT_RUNNING_CODE, ISOLATION_UPDATED_CODE, LAUNCH_ALREADY_RUNNING_CODE,
    LAUNCH_ARGS_SAVED_CODE, LOADER_VERSIONS_FAILED_CODE, OPEN_FOLDER_FAILED_CODE,
    SHARED_REMOVED_CODE, STOP_REQUESTED_CODE, VERSION_LIST_FAILED_CODE,
};

mod content;
// M691：内容页检索 / 详情失败（`dto::content_failure_reasons`）。
mod content_failure;
// K6c：诊断包导出失败（core 的 `BundleError` 四码 + M712/M713 缺参码）。
mod crash_bundle;
// K6a：启动失败链的 core 稳定码 + 身份五分支（装配 / 启动 / natives / 游戏）。
mod launch_failure;
// K6b：自更新失败的 17 条码（`dto::update_failure_reasons`）。
mod update_failure;
// K7：Java / Termux 失败码（`JavaErrorKind` 六类 + `AttemptOutcome` 四结局）。
mod java_failure;
// K8：导入已有版本失败码（`AdoptProblem` 12 + `AdoptError` 11）。
mod adopt_failure;
// M692：整合包导入告警 / 致命失败（`dto::pack::import_reasons`）。
mod pack_import;
// M684：版本安装（install.rs / routes.rs / install_processors.rs）的稳定码（`dto::install_reasons`）。
mod install;
// M685：设置页写盘 / 类型转换与自更新开关（`dto::settings_reasons`）。
mod settings;
// M686：版本清单 / 加载器版本失败的类别码（`dto::versions_reasons`）。
mod versions;
// M687：启动联网失败三码（`dto::startup_net_reasons`）。
mod startup_net;
// M690：打开目录 / 启动参数 / 存档失败（`dto::host_reasons` 的 `OPEN_DIR_*` / 两张新表）。
mod m690;
// M707：本地 Mod 读写失败 + 存档目录的两条可达原因（`dto::mods_reasons` / `saves_reasons`）。
mod mods_saves_failure;
// K8：安装错误 + installer 处理器错误（core 的两张 `*_kind` 码表）。
mod install_failure;
// M681：启动失败详情（身份 / 装配链 / spawn）的稳定码（`dto::launch_failure_reasons`）。
use unlucky_presenter::dto::{
    LAUNCH_FAILURE_ACCOUNTS_AMBIGUOUS_CODE, LAUNCH_FAILURE_ACCOUNT_NOT_FOUND_CODE,
    LAUNCH_FAILURE_AUTHLIB_CREDENTIALS_MISSING_CODE, LAUNCH_FAILURE_AUTHLIB_IDENTITY_CONVERT_CODE,
    LAUNCH_FAILURE_INHERITANCE_CODE, LAUNCH_FAILURE_INSTANCE_CONFIG_CODE,
    LAUNCH_FAILURE_ISOLATION_CODE, LAUNCH_FAILURE_MANIFEST_PARSE_CODE,
    LAUNCH_FAILURE_MANIFEST_READ_CODE, LAUNCH_FAILURE_MS_CREDENTIALS_MISSING_CODE,
    LAUNCH_FAILURE_MS_IDENTITY_CONVERT_CODE, LAUNCH_FAILURE_MS_TOKEN_REFRESH_CODE,
    LAUNCH_FAILURE_MS_UNAVAILABLE_CODE, LAUNCH_FAILURE_OFFLINE_PARSE_CODE,
    LAUNCH_FAILURE_SPAWN_CODE,
};

/// 全部接线：`(稳定码, 目录 key)`。
///
/// 码本身**不在这里定义**（它在 presenter 的 `toast.rs`，与发事件那一侧同一个常量）——这张表只
/// 负责「这个码用哪条译文」。
pub(super) const TABLE: &[(&str, Key)] = &[
    (CRASH_NOT_FOUND_CODE, Key::LogsCrashNotFound),
    (CRASH_READ_FAILED_CODE, Key::LogsCrashReadFailed),
    (CRASH_NO_FINDING_CODE, Key::LogsCrashNoFinding),
    (CRASH_IMPORTED_CODE, Key::LogsCrashImported),
    (STOP_REQUESTED_CODE, Key::ToastStopRequested),
    (INSTANCE_NOT_RUNNING_CODE, Key::ToastInstanceNotRunning),
    (
        INSTALL_ALREADY_RUNNING_CODE,
        Key::ToastInstallAlreadyRunning,
    ),
    (ISOLATION_UPDATED_CODE, Key::ToastIsolationUpdated),
    (LAUNCH_ARGS_SAVED_CODE, Key::ToastLaunchArgsSaved),
    (DELETE_WHILE_RUNNING_CODE, Key::ToastDeleteWhileRunning),
    (DELETE_CLEANED_STALE_CODE, Key::ToastDeleteCleanedStale),
    (DELETE_NOTHING_TO_CLEAN_CODE, Key::ToastDeleteNothingToClean),
    (
        DUPLICATE_WHILE_RUNNING_CODE,
        Key::ToastDuplicateWhileRunning,
    ),
    (LAUNCH_ALREADY_RUNNING_CODE, Key::ToastLaunchAlreadyRunning),
    (INSTALL_DONE_CODE, Key::ToastInstallDone),
    (VERSION_LIST_FAILED_CODE, Key::ToastVersionListFailed),
    (LOADER_VERSIONS_FAILED_CODE, Key::ToastLoaderVersionsFailed),
    (OPEN_FOLDER_FAILED_CODE, Key::ToastOpenFolderFailed),
    (DELETING_IN_PROGRESS_CODE, Key::ToastDeletingInProgress),
    (SHARED_REMOVED_CODE, Key::ToastSharedRemoved),
    (DELETE_DIR_FAILED_CODE, Key::ToastDeleteDirFailed),
    (DELETED_CODE, Key::ToastDeleted),
    (DUPLICATED_CODE, Key::ToastDuplicated),
    // M687：启动联网失败三条码在 `keys::startup_net::TABLE`（旧码已退役，Key 保留为 legacy）。
    // M676：实例闸门 / 删除清单（presenter `dto::instance_reasons` 的码）
    (GATE_BAD_SEGMENT_CODE, Key::ToastGateBadSegment),
    (
        GATE_PARENT_UNAVAILABLE_CODE,
        Key::ToastGateParentUnavailable,
    ),
    (GATE_DIR_MISSING_CODE, Key::ToastGateDirMissing),
    (GATE_SYMLINK_CODE, Key::ToastGateSymlink),
    (GATE_NOT_DIRECTORY_CODE, Key::ToastGateNotDirectory),
    (GATE_OUTSIDE_PARENT_CODE, Key::ToastGateOutsideParent),
    (GATE_ALREADY_EXISTS_CODE, Key::ToastGateAlreadyExists),
    (GATE_METADATA_FAILED_CODE, Key::ToastGateMetadataFailed),
    (GATE_NOT_IN_SNAPSHOT_CODE, Key::ToastGateNotInSnapshot),
    (GATE_STALE_CODE, Key::ToastGateStale),
    (GATE_LOCATE_FAILED_CODE, Key::ToastGateLocateFailed),
    (
        GATE_PROFILES_UNREADABLE_DELETE_CODE,
        Key::ToastGateProfilesUnreadableDelete,
    ),
    (
        GATE_PROFILES_UNREADABLE_COPY_CODE,
        Key::ToastGateProfilesUnreadableCopy,
    ),
    (
        DELETE_PROFILES_READ_FAILED_CODE,
        Key::ToastDeleteProfilesReadFailed,
    ),
    (
        DELETE_PROFILES_WRITE_FAILED_CODE,
        Key::ToastDeleteProfilesWriteFailed,
    ),
    (
        DELETE_PROFILES_READ_FAILED_AFTER_DIR_CODE,
        Key::ToastDeleteProfilesReadFailedAfterDir,
    ),
    (
        DELETE_PROFILES_WRITE_FAILED_AFTER_DIR_CODE,
        Key::ToastDeleteProfilesWriteFailedAfterDir,
    ),
    // M678：复制失败（presenter `dto::instance_reasons` 的码）
    (DUPLICATE_DISCOVERED_CODE, Key::ToastDuplicateDiscovered),
    (
        DUPLICATE_NOT_IN_PROFILES_CODE,
        Key::ToastDuplicateNotInProfiles,
    ),
    (
        DUPLICATE_MANIFEST_MISSING_CODE,
        Key::ToastDuplicateManifestMissing,
    ),
    (
        DUPLICATE_CONFIG_READ_FAILED_CODE,
        Key::ToastDuplicateConfigReadFailed,
    ),
    (DUPLICATE_EXHAUSTED_CODE, Key::ToastDuplicateExhausted),
    (DUPLICATE_MKDIR_FAILED_CODE, Key::ToastDuplicateMkdirFailed),
    (
        DUPLICATE_READ_DIR_FAILED_CODE,
        Key::ToastDuplicateReadDirFailed,
    ),
    (
        DUPLICATE_METADATA_FAILED_CODE,
        Key::ToastDuplicateMetadataFailed,
    ),
    (
        DUPLICATE_COPY_FILE_FAILED_CODE,
        Key::ToastDuplicateCopyFileFailed,
    ),
    (
        DUPLICATE_READ_MANIFEST_FAILED_CODE,
        Key::ToastDuplicateReadManifestFailed,
    ),
    (
        DUPLICATE_MANIFEST_INVALID_JSON_CODE,
        Key::ToastDuplicateManifestInvalidJson,
    ),
    (
        DUPLICATE_MANIFEST_NOT_OBJECT_CODE,
        Key::ToastDuplicateManifestNotObject,
    ),
    (
        DUPLICATE_MANIFEST_SERIALIZE_FAILED_CODE,
        Key::ToastDuplicateManifestSerializeFailed,
    ),
    (
        DUPLICATE_WRITE_MANIFEST_FAILED_CODE,
        Key::ToastDuplicateWriteManifestFailed,
    ),
    (
        DUPLICATE_REMOVE_OLD_MANIFEST_FAILED_CODE,
        Key::ToastDuplicateRemoveOldManifestFailed,
    ),
    (
        DUPLICATE_RENAME_JAR_FAILED_CODE,
        Key::ToastDuplicateRenameJarFailed,
    ),
    (
        DUPLICATE_WRITE_CONFIG_FAILED_CODE,
        Key::ToastDuplicateWriteConfigFailed,
    ),
    (
        DUPLICATE_WRITE_PROFILES_FAILED_CODE,
        Key::ToastDuplicateWriteProfilesFailed,
    ),
    (DUPLICATE_ROLLED_BACK_CODE, Key::ToastDuplicateRolledBack),
    (
        DUPLICATE_ROLLBACK_FAILED_CODE,
        Key::ToastDuplicateRollbackFailed,
    ),
    // M730：闸门 / 清单 / 复制的缺参兜底（模板不含占位符）
    (INSTANCE_PATH_MISSING_CODE, Key::InstancePathMissing),
    (INSTANCE_REASON_MISSING_CODE, Key::InstanceReasonMissing),
    // M679：启动受理 / 复核 与 打开 / 运行目录（presenter `dto::host_reasons` 的码）
    (
        LAUNCH_SNAPSHOT_SCANNING_CODE,
        Key::ToastLaunchSnapshotScanning,
    ),
    (LAUNCH_NOT_IN_SNAPSHOT_CODE, Key::ToastLaunchNotInSnapshot),
    (LAUNCH_AMBIGUOUS_NAME_CODE, Key::ToastLaunchAmbiguousName),
    (
        LAUNCH_PROFILES_UNREADABLE_CODE,
        Key::ToastLaunchProfilesUnreadable,
    ),
    (LAUNCH_INSTANCE_GONE_CODE, Key::ToastLaunchInstanceGone),
    (LAUNCH_VERSION_CHANGED_CODE, Key::ToastLaunchVersionChanged),
    (
        LAUNCH_VERSION_UNAVAILABLE_CODE,
        Key::ToastLaunchVersionUnavailable,
    ),
    (LAUNCH_ROOT_GONE_CODE, Key::ToastLaunchRootGone),
    (OPEN_URL_INVALID_CODE, Key::ToastOpenUrlInvalid),
    (OPEN_URL_LAUNCH_FAILED_CODE, Key::ToastOpenUrlFailed),
    (
        RUN_DIR_CONFIG_READ_FAILED_CODE,
        Key::ToastRunDirConfigReadFailed,
    ),
    (RUN_DIR_DERIVE_FAILED_CODE, Key::ToastRunDirDeriveFailed),
    // M681：启动失败详情（presenter `dto::launch_failure_reasons` 的码）
    (
        LAUNCH_FAILURE_ACCOUNT_NOT_FOUND_CODE,
        Key::LaunchFailureAccountNotFound,
    ),
    (
        LAUNCH_FAILURE_ACCOUNTS_AMBIGUOUS_CODE,
        Key::LaunchFailureAccountsAmbiguous,
    ),
    (
        LAUNCH_FAILURE_OFFLINE_PARSE_CODE,
        Key::LaunchFailureOfflineParse,
    ),
    (
        LAUNCH_FAILURE_MS_CREDENTIALS_MISSING_CODE,
        Key::LaunchFailureMsCredentialsMissing,
    ),
    (
        LAUNCH_FAILURE_MS_UNAVAILABLE_CODE,
        Key::LaunchFailureMsUnavailable,
    ),
    (
        LAUNCH_FAILURE_MS_TOKEN_REFRESH_CODE,
        Key::LaunchFailureMsTokenRefresh,
    ),
    (
        LAUNCH_FAILURE_MS_IDENTITY_CONVERT_CODE,
        Key::LaunchFailureMsIdentityConvert,
    ),
    (
        LAUNCH_FAILURE_AUTHLIB_CREDENTIALS_MISSING_CODE,
        Key::LaunchFailureAuthlibCredentialsMissing,
    ),
    (
        LAUNCH_FAILURE_AUTHLIB_IDENTITY_CONVERT_CODE,
        Key::LaunchFailureAuthlibIdentityConvert,
    ),
    (
        LAUNCH_FAILURE_MANIFEST_READ_CODE,
        Key::LaunchFailureManifestRead,
    ),
    (
        LAUNCH_FAILURE_MANIFEST_PARSE_CODE,
        Key::LaunchFailureManifestParse,
    ),
    (
        LAUNCH_FAILURE_INHERITANCE_CODE,
        Key::LaunchFailureInheritance,
    ),
    (
        LAUNCH_FAILURE_INSTANCE_CONFIG_CODE,
        Key::LaunchFailureInstanceConfig,
    ),
    (LAUNCH_FAILURE_ISOLATION_CODE, Key::LaunchFailureIsolation),
    (LAUNCH_FAILURE_SPAWN_CODE, Key::LaunchFailureSpawn),
];
/// 码 → 目录 key；表里没有就是 `None`（调用方退回 `Toast::text`）。
///
/// M683–M690：内容 / 安装 / 设置 / 版本 / 启动联网 / 打开目录与启动参数各段合成一条序列——`of`
/// 与守卫都只认这里。
pub(super) fn table() -> impl Iterator<Item = &'static (&'static str, Key)> {
    TABLE
        .iter()
        .chain(content::TABLE.iter())
        .chain(install::TABLE.iter())
        .chain(settings::TABLE.iter())
        .chain(versions::TABLE.iter())
        .chain(startup_net::TABLE.iter())
        .chain(m690::TABLE.iter())
        .chain(content_failure::TABLE.iter())
        .chain(pack_import::TABLE.iter())
        .chain(crash_bundle::TABLE.iter())
        .chain(launch_failure::TABLE.iter())
        .chain(update_failure::TABLE.iter())
        .chain(java_failure::TABLE.iter())
        .chain(adopt_failure::TABLE.iter())
        .chain(mods_saves_failure::TABLE.iter())
        .chain(install_failure::TABLE.iter())
}
pub(crate) fn of(code: &str) -> Option<Key> {
    table().find(|(name, _)| *name == code).map(|(_, key)| *key)
}

// M691：渲染入口与「缺 reason 回退 detail」的判据从本文件拆出（本文件已 400 行）。
mod failure;

pub(crate) use failure::{failure_detail, render_reason, FailureDomain};
// M692：致命块的「大类名」查表（导入页 `packui/model/report_fatal.rs` 用）。
pub(crate) use pack_import::label_of as pack_import_label;
