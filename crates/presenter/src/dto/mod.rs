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
mod agent;
mod content;
mod events;
mod install;
mod instances;
mod java;
// M157: 实例启动参数（启动参数区的读取视图 + 写回补丁）
mod launch_args;
mod launch_failure;
mod logs;
mod notices;
// M113: import/export —— 整合包导入/导出的 DTO（M111/M112 管线的 IPC 面）
mod pack;
// M224: 本地 Mod 列表与启停（实例详情页的 MODS 区）
mod mods;
// M235: 实例存档 / 截图的只读列表（详情页的「存档」区）
mod saves;
mod settings;
// M159: 自更新（检查结论 / 候选 / 就位状态）
mod update;
mod versions;

pub use accounts::{
    looks_like_jwt, redact, valid_offline_name, AccountKind, AccountNotice, AccountNoticeCode,
    AccountView, AuthlibLoginView, AuthlibRequest, BrowserLoginNote, DeviceLoginPhase,
    DeviceLoginView, LoginFailure, SkinImage, REDACTED,
};
pub use adopt::{
    AdoptCandidateView, AdoptCommand, AdoptDoneView, AdoptEvent, AdoptFailureView,
    AdoptIsolationView, AdoptPlanView, AdoptProblemView, AdoptRequestView, AdoptScanView,
    AdoptStage, AdoptState, AdoptTargetView,
};
pub use agent::{AgentEvent, ChatMessage, ChatRole, ConfirmRequest, Sensitivity, ToolCallView};
// M316: CurseForge 远端条目 → 内容库 DTO 的映射（core 客户端 `addon::curseforge` 的薄面）
pub use backend::Backend;
pub use content::curseforge::{
    cf_failure, cf_key_available, cf_page_total, cf_version, cf_version_list, hit_of_cf,
};
pub use content::{
    date_part, loader_facet, ContentDetail, ContentDetailRequest, ContentFailure,
    ContentFailureKind, ContentHit, ContentInstallRequest, ContentKind, ContentQuery,
    ContentResults, ContentSort, ContentSource, ContentState, ContentVersionView,
};
pub use events::{AppCommand, AppEvent, CoreEvent, LaunchFinished, LiveLogBatch};
pub use install::{
    derive_speed, human_bytes, InstallFailureKind, InstallFailureView, InstallProgressView,
    InstallStage,
};
pub use instances::{
    is_discovered_instance, AdvisoryEvidence, AdvisoryTier, CreateRequest, InstanceId,
    InstancePhase, InstanceRuntime, InstanceSource, InstanceSummary, JavaGuardDirection,
    LaunchBlockedView, LaunchFailureCause, LaunchFailureStage, LaunchFailureView, LaunchStage,
    LoaderInfo, LoaderKind, Progress, DISCOVERED_ID_PREFIX,
};
pub use java::{JavaChainOutcome, JavaChainStep, JavaPageView, JavaRuntimeView, JavaVendorView};
pub use launch_args::{LaunchArgsPatch, LaunchArgsView};
pub use logs::{
    Diagnosis, DiagnosisReport, DiagnosisSeverity, LogLevel, LogLine, LogOutcome, LogSession,
    SessionId,
};
// M224: 本地 Mod 列表与启停（M312：+ 重复 / 前置报告）
pub use mods::{
    locate, ModCopyView, ModDuplicateView, ModEntryView, ModFailureKind, ModFailureView,
    ModListView, ModPrerequisiteView, ModProblemView, ModSkipKind, ModSkipView, ModsCommand,
};
pub use notices::{NoticeLevel, NoticeView};
// M113: import/export
pub use pack::{
    ConflictChoiceView, ConflictDecisionView, ConflictDecisionsView, ConflictFileView,
    ConflictReasonView, ConflictSourceView, ExportClassView, ExportDoneView, ExportFileView,
    ExportPreviewView, ExportReasonView, ExportRequestView, ExportState, FileActionView,
    ImportCancelView, ImportConflictView, ImportErrorView, ImportFailureStageView,
    ImportIssueLevelView, ImportIssueView, ImportProgressView, ImportReportView, ImportRequestView,
    ImportScanView, ImportStageView, ImportState, ImportStatusView, ImportedFileView,
    JavaOriginView, MissingFileView, MissingReasonView, PackCommand, PackEvent, PackFormatView,
    PackState, ProbeView, ProcessorStepStatusView, ProcessorStepView, ProcessorSummaryView,
};
pub use settings::{
    find_row, SettingControl, SettingGroupView, SettingRowView, SETTINGS_REFRESH_ACTION,
};
// M235: 实例存档 / 截图的只读列表（M251 加逐张缩略图预览）
pub use saves::{
    SavesArea, SavesCommand, SavesFailureKind, SavesFailureOp, SavesFailureView, SavesListView,
    SavesOped, SavesSkipKind, SavesSkipView, ScreenshotPreview, ScreenshotThumbFailure,
    ScreenshotThumbKind, ScreenshotView, ThumbnailView, WorldView,
};
// M159: 自更新
pub use update::{
    ReadyUpdate, UpdateBanner, UpdateCandidateView, UpdateFailureView, UpdateOutcome, UpdateView,
};
pub use versions::{AncientKind, VersionCategory, VersionKind, VersionSummary};
