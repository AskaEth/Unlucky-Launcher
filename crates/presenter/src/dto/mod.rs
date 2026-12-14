//! presenter ↔ core/agent 的 IPC 边界（01c §5 纪律）。
//!
//! 这里只允许出现「扁平 DTO / 事件 / 指令」：本 crate 的 DTO 里不得出现 `unlucky_core::*`
//! 或 `use unlucky_agent::*` 的内部类型。core/agent 侧的 host 层负责把自身类型翻译成本模块的类型，
//! 反向的 [`AppCommand`] 也一样。P0 阶段由 [`crate::mock`] 的假后端实现 [`Backend`] 驱动骨架，
//! P3 起由 [`crate::host`] 的真实后端驱动全部页面。
//!
//! 结构：**按领域拆子模块**（instances / versions / logs / agent / accounts / java /
//! settings / install / notices / content / events），全量 `pub use` 出去，调用方依旧写
//! `crate::dto::InstanceSummary` 这类路径。
//! 契约说明（字段口径、事件顺序、错误语义）见 `DevDocs/SubAgentsTalk/app-DTO通道约定.md`；
//! UI 侧的唯一入口与 iced 接线用法见 crate 文档（`src/lib.rs`）。
//!
//! 全部跨界类型 `Serialize + Deserialize`（AGENTS §6）：事件与快照是 IPC 契约，
//! 序列化能力由 derive 钉住，`dto` 的单测做 round-trip 断言。

mod accounts;
// M625：`Backend` trait 从 `events.rs` 拆出（那边加三个命令变体后越过 400 行硬线）。
mod backend;
// M223: 导入已有版本（从别的启动器只读登记 versions/<id>）
mod adopt;
// K8：导入失败的稳定码 → 模板参数（码的产地是 core 的 `AdoptProblem` / `AdoptError`）
mod adopt_reasons;
mod agent;
mod content;
// M691：内容页检索 / 详情失败的稳定码（码的产地是 core，这里只转出；也供 app-iced 接线表引用）
mod content_failure_reasons;
// M683：内容安装摘要 / 依赖计划失败的稳定码（码表也供 app-iced 接线表引用）
mod content_reasons;
mod events;
// M679: 启动受理 / 复核 与 打开 / 运行目录失败的稳定码（码表也供 app-iced 接线表引用）
mod host_reasons;
mod install;
// K8：安装错误 / installer 处理器错误的稳定码（码的产地是 core 的两张 `as_str()` 表）
mod install_failure_reasons;
// M684：版本安装（install.rs / routes.rs / install_processors.rs）的稳定码
mod install_reasons;
// M676: 实例闸门 / 删除清单失败的稳定码（GateError 的码表，也供 app-iced 接线表引用）
mod instance_reasons;
mod instances;
mod java;
// K7：Java / Termux 失败的稳定码（码的产地是 core 的 `JavaError` / `VendorAttempt`）
mod java_reasons;
// M157: 实例启动参数（启动参数区的读取视图 + 写回补丁）
mod launch_args;
// M690：启动参数校验失败的稳定码（与 core 的 `LaunchOverridesError::code` 同源）
mod launch_args_reasons;
mod launch_failure;
// M681：启动失败详情的稳定码（身份 / 装配链 / spawn；码表也供 app-iced 接线表引用）
mod launch_failure_reasons;
mod logs;
mod notices;
// M113: import/export —— 整合包导入/导出的 DTO（M111/M112 管线的 IPC 面）
mod pack;
// M675: 「为什么失败」的三段形状（码 / 原文 / 参数），M485 的 `SettingFailure` 提升版
mod reason;
// M224: 本地 Mod 列表与启停（实例详情页的 MODS 区）
mod mods;
// M707：本地 Mod 读写失败的稳定码（码的产地是 core 的 `ModError::code()`）
mod mods_reasons;
// M235: 实例存档 / 截图的只读列表（详情页的「存档」区）
mod saves;
// M690：存档失败视图的稳定码（实例不可用 / 底层读写失败）
mod saves_reasons;
// M685：设置页写盘 / 类型转换与自更新开关失败的稳定码（码表也供 app-iced 接线表引用）
mod settings;
mod settings_reasons;
// M687：启动联网失败提示的稳定码（哪一段失败一条码，参数为空）
mod startup_net_reasons;
pub use settings_reasons::{
    keyed as settings_reason, plain as settings_reason_plain, SETTINGS_REASON_CODES,
    SETTING_BOOL_REQUIRED_CODE, SETTING_FLOAT_REQUIRED_CODE, SETTING_INT_REQUIRED_CODE,
    SETTING_REGION_CACHE_CLEAR_FAILED_CODE, SETTING_SAVE_FAILED_CODE, SETTING_WRITE_FAILED_CODE,
    UPDATE_AUTO_CHECK_NOT_SAVED_CODE, UPDATE_AUTO_CHECK_WRITE_REFUSED_CODE,
    UPDATE_CONFIG_WRITE_FAILED_CODE,
};
// M159: 自更新（检查结论 / 候选 / 就位状态）
mod update;
// K6b：自更新失败的 17 条稳定码（码表也供 app-iced 接线表引用）
mod update_failure_reasons;
mod versions;
// M686：版本清单 / 加载器版本失败的稳定码（码表也供 app-iced 接线表引用）
mod versions_reasons;

pub use accounts::{
    looks_like_jwt, redact, valid_offline_name, AccountKind, AccountNotice, AccountNoticeCode,
    AccountView, AuthlibLoginView, AuthlibRequest, BrowserLoginNote, DeviceLoginPhase,
    DeviceLoginView, LoginFailure, SkinImage, REDACTED,
};
pub use adopt::{
    AdoptCandidateView, AdoptCommand, AdoptDoneView, AdoptEvent, AdoptFailureView,
    AdoptIsolationView, AdoptPlanView, AdoptProblemView, AdoptRequestView, AdoptRootView,
    AdoptScanView, AdoptStage, AdoptState, AdoptTargetView,
};
pub use adopt_reasons::{
    error_reason as adopt_error_reason, problem_reason as adopt_problem_reason, ADOPT_ERROR_CODES,
    ADOPT_PROBLEM_CODES,
};
pub use agent::{AgentEvent, ChatMessage, ChatRole, ConfirmRequest, Sensitivity, ToolCallView};
// M316: CurseForge 远端条目 → 内容库 DTO 的映射（core 客户端 `addon::curseforge` 的薄面）
pub use backend::Backend;
pub use content::curseforge::{
    cf_failure, cf_key_available, cf_page_total, cf_version, cf_version_list, hit_of_cf,
};
// M725：详情页两条外链的唯一拼装点（项目页过主机白名单，MC百科在这里做百分号编码）。
pub use content::link::{mcmod_search_url, project_page_url};
pub use content::{
    date_part, loader_facet, ContentDetail, ContentDetailRequest, ContentFailure,
    ContentFailureKind, ContentHit, ContentInstallRequest, ContentKind, ContentQuery,
    ContentResults, ContentSort, ContentSource, ContentState, ContentVersionView,
};
pub use content_failure_reasons::{
    keyed as content_failure_reason, CF_INVALID_KEY_CODE, CF_MALFORMED_CODE, CF_NETWORK_CODE,
    CF_NOT_CONFIGURED_CODE, CF_NOT_FOUND_CODE, CF_RATE_LIMITED_CODE, CF_RATE_LIMITED_WAIT_CODE,
    CF_SERVER_CODE, CF_UNSUPPORTED_CODE, CONTENT_FAILURE_CF_DETAIL_UNSUPPORTED_CODE,
    CONTENT_FAILURE_REASON_CODES, ONLINE_INTEGRITY_CODE, ONLINE_IO_CODE, ONLINE_MALFORMED_CODE,
    ONLINE_NOT_FOUND_CODE, ONLINE_OFFLINE_CODE, ONLINE_SERVER_CODE, ONLINE_UNSUPPORTED_CODE,
};
pub use content_reasons::{
    keyed as content_install_reason, CONTENT_INSTALL_ALREADY_INSTALLED_CODE,
    CONTENT_INSTALL_CURSEFORGE_UNSUPPORTED_CODE, CONTENT_INSTALL_DEPENDENCY_LINE_CODE,
    CONTENT_INSTALL_DESCRIBE_CODE, CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE,
    CONTENT_INSTALL_DOWNLOAD_PLAN_CODE, CONTENT_INSTALL_FILE_CODE,
    CONTENT_INSTALL_INCOMPATIBLE_CODE, CONTENT_INSTALL_INSTALLED_CODE,
    CONTENT_INSTALL_INSTALLED_WITH_DEPS_CODE, CONTENT_INSTALL_KIND_UNSUPPORTED_CODE,
    CONTENT_INSTALL_MKDIR_FAILED_CODE, CONTENT_INSTALL_NOTHING_CODE,
    CONTENT_INSTALL_NOTHING_TO_DOWNLOAD_CODE, CONTENT_INSTALL_REASON_CODES,
    CONTENT_INSTALL_RETRY_ONLY_CODE, CONTENT_INSTALL_SKIPPED_CODE,
    CONTENT_INSTALL_SKIPPED_PRESENT_CODE, CONTENT_INSTALL_TRUNCATED_CODE,
    CONTENT_INSTALL_UNREACHABLE_CODE, CONTENT_INSTALL_UNRESOLVED_ITEM_CODE,
    CONTENT_INSTALL_UNRESOLVED_NOTE_CODE, CONTENT_INSTALL_VERSION_MISSING_CODE,
};
pub use events::{AppCommand, AppEvent, CoreEvent, LaunchFinished, LiveLogBatch};
pub use host_reasons::{
    keyed as host_reason, plain as host_reason_plain, static_code as host_reason_static_code,
    HOST_REASON_CODES, LAUNCH_AMBIGUOUS_NAME_CODE, LAUNCH_INSTANCE_GONE_CODE,
    LAUNCH_NOT_IN_SNAPSHOT_CODE, LAUNCH_PROFILES_UNREADABLE_CODE, LAUNCH_ROOT_GONE_CODE,
    LAUNCH_SNAPSHOT_SCANNING_CODE, LAUNCH_VERSION_CHANGED_CODE, LAUNCH_VERSION_UNAVAILABLE_CODE,
    OPEN_DIR_LAUNCH_FAILED_CODE, OPEN_DIR_MISSING_CODE, OPEN_DIR_NOT_A_DIRECTORY_CODE,
    OPEN_URL_INVALID_CODE, OPEN_URL_LAUNCH_FAILED_CODE, RUN_DIR_CONFIG_READ_FAILED_CODE,
    RUN_DIR_DERIVE_FAILED_CODE,
};
// M690：启动参数校验失败的稳定码（与 core 的 `LaunchOverridesError` 同源）。
pub use install::{
    derive_speed, human_bytes, InstallFailureKind, InstallFailureView, InstallProgressView,
    InstallStage,
};
pub use install_failure_reasons::{
    INSTALL_FAILURE_CANCELLED_CODE, INSTALL_FAILURE_CODES, INSTALL_FAILURE_INTEGRITY_CODE,
    INSTALL_FAILURE_IO_CODE, INSTALL_FAILURE_METADATA_CODE, INSTALL_FAILURE_NETWORK_CODE,
    INSTALL_FAILURE_VERSION_NOT_FOUND_CODE, INSTALL_VERSION_MISSING_CODE, PROCESSOR_FAILURE_CODES,
    PROCESSOR_FAILURE_FAILED_CODE, PROCESSOR_FAILURE_IO_CODE, PROCESSOR_FAILURE_JAVA_CODE,
    PROCESSOR_FAILURE_LIBRARY_CODE, PROCESSOR_FAILURE_OUTPUT_CODE, PROCESSOR_FAILURE_PLAN_CODE,
};
pub use install_reasons::{
    keyed as install_reason, log_line as install_log_line, machine_line as install_machine_line,
    plain as install_plain_reason, INSTALL_CANCELLED_CODE, INSTALL_ERROR_CODE,
    INSTALL_ERROR_HINT_CODE, INSTALL_FINISHED_CODE, INSTALL_INCOMPLETE_CODE,
    INSTALL_JAVA_MISSING_CODE, INSTALL_LIBRARIES_FAILED_CODE, INSTALL_LOG_HINT_CODE,
    INSTALL_METADATA_MISSING_CODE, INSTALL_METER_LOCK_CODE, INSTALL_NO_VERSION_CODE,
    INSTALL_PLAN_INCOMPLETE_CODE, INSTALL_PROCESSORS_DONE_CODE, INSTALL_PROCESSORS_ERROR_CODE,
    INSTALL_PROCESSORS_ERROR_HINT_CODE, INSTALL_PROCESSORS_LIBRARIES_CODE,
    INSTALL_PROCESSORS_PLANNING_CODE, INSTALL_PROCESSORS_RUNNING_CODE,
    INSTALL_PROCESSORS_STEP_CODE, INSTALL_PROCESSORS_STEP_SKIPPED_CODE, INSTALL_REASON_CODES,
    INSTALL_REGISTER_FAILED_CODE, INSTALL_STAGE_DOWNLOADING_CODE,
    INSTALL_STAGE_LOADER_DOWNLOADING_CODE, INSTALL_STAGE_PLANNING_CODE,
    INSTALL_STAGE_REGISTERING_CODE, INSTALL_UNKNOWN_LOADER_CODE, INSTALL_UNSUPPORTED_LOADER_CODE,
};
pub use instance_reasons::{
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
    INSTANCE_PATH_MISSING_CODE, INSTANCE_REASON_CODES, INSTANCE_REASON_MISSING_CODE,
};
pub use instances::{
    is_discovered_instance, AdvisoryEvidence, AdvisoryTier, CreateRequest, InstanceId,
    InstancePhase, InstanceRuntime, InstanceSource, InstanceSummary, JavaGuardDirection,
    LaunchBlockedView, LaunchFailureCause, LaunchFailureStage, LaunchFailureView, LaunchStage,
    LoaderInfo, LoaderKind, Progress, DISCOVERED_ID_PREFIX,
};
pub use java::{JavaChainOutcome, JavaChainStep, JavaPageView, JavaRuntimeView, JavaVendorView};
pub use java_reasons::{
    from_attempt as java_attempt_reason, from_java_error as java_failure_reason,
    JAVA_ATTEMPT_CODES, JAVA_ERROR_CODES,
};
pub use launch_args::{LaunchArgsPatch, LaunchArgsView};
pub use launch_args_reasons::{
    keyed as launch_args_reason, LAUNCH_ARGS_BACKEND_UNKNOWN_CODE,
    LAUNCH_ARGS_CONFIG_WRITE_FAILED_CODE, LAUNCH_ARGS_INSTANCE_FAILED_CODE,
    LAUNCH_ARGS_MEMORY_NOT_INTEGER_CODE, LAUNCH_ARGS_MEMORY_OUT_OF_RANGE_CODE,
    LAUNCH_ARGS_REASON_CODES,
};
pub use launch_failure_reasons::{
    from_core as launch_failure_from_core, keyed as launch_failure_reason,
    LAUNCH_FAILURE_ACCOUNTS_AMBIGUOUS_CODE, LAUNCH_FAILURE_ACCOUNT_NOT_FOUND_CODE,
    LAUNCH_FAILURE_AUTHLIB_CREDENTIALS_MISSING_CODE, LAUNCH_FAILURE_AUTHLIB_IDENTITY_CONVERT_CODE,
    LAUNCH_FAILURE_CORE_CODES, LAUNCH_FAILURE_IDENTITY_BRANCH_CODES,
    LAUNCH_FAILURE_INHERITANCE_CODE, LAUNCH_FAILURE_INSTANCE_CONFIG_CODE,
    LAUNCH_FAILURE_ISOLATION_CODE, LAUNCH_FAILURE_MANIFEST_PARSE_CODE,
    LAUNCH_FAILURE_MANIFEST_READ_CODE, LAUNCH_FAILURE_MS_CREDENTIALS_MISSING_CODE,
    LAUNCH_FAILURE_MS_IDENTITY_CONVERT_CODE, LAUNCH_FAILURE_MS_TOKEN_REFRESH_CODE,
    LAUNCH_FAILURE_MS_UNAVAILABLE_CODE, LAUNCH_FAILURE_OFFLINE_PARSE_CODE,
    LAUNCH_FAILURE_REASON_CODES, LAUNCH_FAILURE_SPAWN_CODE,
    LAUNCH_IDENTITY_AUTHLIB_IDENTITY_CONVERT_CODE, LAUNCH_IDENTITY_MS_IDENTITY_CONVERT_CODE,
    LAUNCH_IDENTITY_MS_TOKEN_REFRESH_CODE, LAUNCH_IDENTITY_MS_UNAVAILABLE_CODE,
    LAUNCH_IDENTITY_OFFLINE_PARSE_CODE,
};
pub use logs::{
    Diagnosis, DiagnosisReport, DiagnosisSeverity, LogLevel, LogLine, LogOutcome, LogSession,
    SessionId,
};
// M224: 本地 Mod 列表与启停（M312：+ 重复 / 前置报告）
pub use mods::{
    locate, ModCopyView, ModDuplicateView, ModEntryView, ModFailureKind, ModFailureView,
    ModListView, ModPrerequisiteView, ModProblemView, ModSkipKind, ModSkipView, ModsCommand,
};
// M707：本地 Mod 读写失败的稳定码（`MODS_*_CODE` + 集合）。
pub use mods_reasons::{
    MODS_COLLISION_CODE, MODS_DIR_MISSING_CODE, MODS_DIR_UNUSABLE_CODE, MODS_ERROR_CODES,
    MODS_FILE_MISSING_CODE, MODS_NOT_A_REGULAR_FILE_CODE, MODS_NOT_FOUND_CODE, MODS_RENAME_CODE,
    MODS_UNSAFE_NAME_CODE,
};
pub use notices::{NoticeLevel, NoticeView, ISOLATION_SWITCHED_CODE, LAUNCH_WARNING_CODE};
// M113: import/export
pub use pack::{
    pack_import_fatal_reason, pack_import_issue_reason, pack_import_reason, ConflictChoiceView,
    ConflictDecisionView, ConflictDecisionsView, ConflictFileView, ConflictReasonView,
    ConflictSourceView, ExportClassView, ExportDoneView, ExportFileView, ExportPreviewView,
    ExportReasonView, ExportRequestView, ExportState, FileActionView, ImportCancelView,
    ImportConflictView, ImportErrorView, ImportFailureStageView, ImportIssueLevelView,
    ImportIssueView, ImportProgressView, ImportReportView, ImportRequestView, ImportScanView,
    ImportStageView, ImportState, ImportStatusView, ImportedFileView, JavaOriginView,
    MissingFileView, MissingReasonView, PackCommand, PackEvent, PackFormatView, PackState,
    ProbeView, ProcessorStepStatusView, ProcessorStepView, ProcessorSummaryView,
    IMPORT_BASELINE_PACK_MISMATCH_CODE, IMPORT_BASELINE_UNREADABLE_CODE, IMPORT_FATAL_FETCH_CODE,
    IMPORT_FATAL_INSTANCE_CODE, IMPORT_FATAL_INTEGRITY_CODE, IMPORT_FATAL_LOADER_CODE,
    IMPORT_FATAL_PACK_IO_CODE, IMPORT_FATAL_PACK_LIMITS_CODE, IMPORT_FATAL_PACK_METADATA_CODE,
    IMPORT_FATAL_PACK_SYMLINK_CODE, IMPORT_FATAL_PACK_TRAVERSAL_CODE,
    IMPORT_FATAL_PACK_UNSUPPORTED_CODE, IMPORT_FATAL_REASON_CODES, IMPORT_HOST_CREATE_FAILED_CODE,
    IMPORT_HOST_INSTANCE_GONE_CODE, IMPORT_HOST_OCCUPIED_CODE, IMPORT_HOST_UNREADABLE_CODE,
    IMPORT_INSTANCE_BINDING_FAILED_CODE, IMPORT_INSTANCE_BOUND_CODE, IMPORT_ISSUE_REASON_CODES,
    IMPORT_PATH_MISSING_CODE,
};
// M675: 失败三段（码认不出时画 prose）
pub use reason::Reason;
pub use settings::{
    find_row, SettingControl, SettingGroupView, SettingRowView, SETTINGS_REFRESH_ACTION,
};
// M235: 实例存档 / 截图的只读列表（M251 加逐张缩略图预览）
pub use saves::{
    SavesArea, SavesCommand, SavesFailureKind, SavesFailureOp, SavesFailureView, SavesListView,
    SavesOped, SavesSkipKind, SavesSkipView, ScreenshotPreview, ScreenshotThumbFailure,
    ScreenshotThumbKind, ScreenshotView, ThumbnailView, WorldView,
};
// M690：存档失败视图的稳定码（实例不可用 / 底层读写失败）；M709 加写路径三类。
pub use saves_reasons::{
    keyed as saves_reason, SAVES_DIR_NOT_DIR_CODE, SAVES_DIR_REASON_CODES, SAVES_DIR_SYMLINK_CODE,
    SAVES_FS_FAILURE_CODE, SAVES_INSTANCE_UNAVAILABLE_CODE, SAVES_PATH_MISSING_CODE,
    SAVES_REASON_CODES, SAVES_WRITE_NOT_DIR_CODE, SAVES_WRITE_NOT_FOUND_CODE,
    SAVES_WRITE_PATH_MISSING_CODE, SAVES_WRITE_REASON_CODES, SAVES_WRITE_SYMLINK_CODE,
};
// M687：启动联网失败三码（哪一段失败一条码，参数为空）。
pub use startup_net_reasons::{
    STARTUP_NET_BOTH_CODE, STARTUP_NET_REASON_CODES, STARTUP_NET_UPDATE_CODE,
    STARTUP_NET_VERSIONS_CODE,
};
// M159: 自更新
pub use update::{
    ReadyUpdate, UpdateBanner, UpdateCandidateView, UpdateFailureView, UpdateOutcome, UpdateView,
};
// K6b：自更新失败的 17 条稳定码（`UpdateErrorKind::as_str` 的只读转发）。
pub use update_failure_reasons::{
    UPDATE_FAILURE_CODES, UPDATE_KEY_MISSING_CODE, UPDATE_PATH_MISSING_CODE,
    UPDATE_URL_MISSING_CODE, UPDATE_VERSION_MISSING_CODE,
};
pub use versions::{AncientKind, VersionCategory, VersionKind, VersionSummary};
pub use versions_reasons::{
    keyed as versions_reason, LOADER_UNKNOWN_REASON, LOADER_VERSIONS_CONTENT_CODE,
    LOADER_VERSIONS_IO_CODE, LOADER_VERSIONS_NETWORK_CODE, LOADER_VERSIONS_NOT_FOUND_CODE,
    LOADER_VERSIONS_NO_GAME_VERSION_CODE, LOADER_VERSIONS_UNSUPPORTED_CODE, VERSIONS_REASON_CODES,
    VERSION_LIST_CONTENT_CODE, VERSION_LIST_IO_CODE, VERSION_LIST_NETWORK_CODE,
};
