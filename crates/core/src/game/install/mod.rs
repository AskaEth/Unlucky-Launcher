//! 安装层：版本链 → 下载计划 → 分区落盘 → 实例登记（P2 核心闭环「装一个版本并启动它」）。
//!
//! 设计输入：`DevDocs/analyse/03-version-download.md` §6（逐类资源拆解）、
//! `DevDocs/PlanDoc/04-data-and-config.md` §4（D20 实例模型）、§2（`.ULL/` 四分区）、
//! `DevDocs/PlanDoc/05-download-and-mirrors.md` §2（分层下载策略）、
//! `DevDocs/PlanDoc/research/04-launcher-configs.md` §5（实例键草案）。
//!
//! # 分工（每层只做一件事，谁都不越界）
//!
//! ```text
//! source    网络：版本清单（带 TTL 缓存）→ 版本 JSON 链 → 资源索引      （异步）
//! plan      纯计算：清单 + 索引 → InstallPlan（文件清单 / 总大小 / 角色）  （同步、可 dry-run）
//! execute   落盘：逐文件跳过判定 + 下载引擎 + 原子写版本 JSON            （异步）
//! instance  登记：profiles.json + config/instances/<id>.json（稀疏、幂等）（同步）
//! ```
//!
//! # 三条硬约定
//!
//! 1. **恒共享层**（D20）：`versions/` `assets/` `libraries/` 一律进游戏根，任何模式都不按实例复制；
//! 2. **幂等**：重复装同一版本不重复下载（按 sha1 跳过）、不重复建实例（按 `versionId` 复用档案）；
//! 3. **如实告知**：清单缺件（旧版无 `downloads.client` / 无 `assetIndex`）只降级成计划告警，
//!    不静默假装成功，也不编造 URL。
//!
//! # 同步宿主怎么用
//!
//! `crates/cli` 不依赖 tokio：整段「规划 + 下载」包在一次
//! [`crate::download::blocking::block_on`] 里，见 `ull install` 的实现。

pub mod assets;
pub mod execute;
pub mod instance;
pub mod libraries;
pub mod pack_dir;
pub mod plan;
pub mod plan_view;
mod report;
pub mod source;

use std::fmt;
use std::path::Path;

pub use assets::{AssetIndex, AssetObject, ASSET_OBJECT_BASE};
pub use execute::{execute, execute_with_cancel};
pub use instance::{register, InstanceConfig, Registration};
pub use plan::{FileRole, InstallPlan, PlanFile, PlanInput};
pub use report::{
    FileFailure, FileOutcome, FileStatus, InstallReport, ManifestWrite, ProgressSink,
};
pub use source::{ManifestFreshness, RemoteSource, MANIFEST_TTL_MS};

use crate::download::{DownloadError, DownloadErrorKind};
use crate::game::error::GameError;
use crate::update::neutral::{is_neutral_arg_value, is_user_data_arg_value};

/// 安装失败的大类（CLI 据此给稳定错误码，脚本可分流）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallErrorKind {
    /// 版本 id 在官方清单与本地仓库里都不存在。
    VersionNotFound,
    /// 网络侧失败（所有候选源都失败 / 超时 / 连接错误）。
    Network,
    /// 内容校验不符（镜像给了错内容）。
    Integrity,
    /// 本地 IO（写盘失败、目录权限）。
    Io,
    /// 元数据解析失败（清单/版本 JSON/资源索引坏了）。
    Metadata,
    /// 用户取消（`execute_with_cancel` 看到取消标志；不是失败，也不是网络问题）。
    ///
    /// CLI 永远走 [`execute()`]（不传取消标志），所以这个大类只可能从 GUI 的取消路径出来。
    Cancelled,
}

impl InstallErrorKind {
    /// 稳定字符串 id（进 `--json` 的 `error.code`）。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::VersionNotFound => "install_version_not_found",
            Self::Network => "install_network",
            Self::Integrity => "install_integrity",
            Self::Io => "install_io",
            Self::Metadata => "install_metadata",
            Self::Cancelled => "install_cancelled",
        }
    }
}

/// 安装期错误：大类 + 人读说明 + 可选提示。
#[derive(Debug, Clone)]
pub struct InstallError {
    kind: InstallErrorKind,
    message: String,
    hint: Option<String>,
    neutral: Vec<(&'static str, String)>,
}

impl InstallError {
    /// 构造。
    #[must_use]
    pub fn new(kind: InstallErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            hint: None,
            neutral: Vec::new(),
        }
    }

    /// 版本不存在。
    #[must_use]
    pub fn version_not_found(id: &str) -> Self {
        Self::new(
            InstallErrorKind::VersionNotFound,
            format!("版本 {id} 不在版本清单里，也不在本地 versions/ 下"),
        )
        .with_hint("用 `ull --json install <version>` 前先确认版本 id（如 26.3 / 1.21.4）；快照版本 id 形如 24w14a")
        .with_arg("version", id)
    }

    /// 补一句提示。
    #[must_use]
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// 本地 IO 失败（带出错路径；`path` 按用户数据放行 CJK）。
    #[must_use]
    pub fn io(path: &Path, error: impl fmt::Display) -> Self {
        Self::new(InstallErrorKind::Io, error.to_string())
            .with_arg("path", path.display().to_string())
    }

    /// 补一条语言中立的模板参数（`path` 按用户数据放行，其余键拒 CJK / 控制字符）。
    ///
    /// 判据与 `crate::update::neutral` 同一份：用户机器上的路径可以有中文，诊断参数不行。
    /// 被拒的值不入表——模板里对应的 `{名字}` 会原样留下，所以只有「生产上一定有」的键才配
    /// 写进模板（见 `dto::install_failure_reasons` 的说明）。
    #[must_use]
    pub fn with_arg(mut self, name: &'static str, value: impl Into<String>) -> Self {
        let value = value.into();
        let allowed = if name == "path" {
            is_user_data_arg_value(&value)
        } else {
            is_neutral_arg_value(&value)
        };
        if allowed {
            self.neutral.push((name, value));
        }
        self
    }

    /// 大类。
    #[must_use]
    pub const fn kind(&self) -> InstallErrorKind {
        self.kind
    }

    /// 人读说明。
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// 下一步提示。
    #[must_use]
    pub fn hint(&self) -> Option<&str> {
        self.hint.as_deref()
    }

    /// 模板里的 `{version}` 清洗后为空时的缺参码（模板不含占位符）。
    ///
    /// 与 [`InstallErrorKind::VersionNotFound`] 的语义码分开：版本 id 被拒（空 / 含 CJK）后，
    /// `install_failure.version_not_found` 模板里的 `{version}` 会原样上屏；缺参码换成一句
    /// 不含占位符的可执行建议。
    pub const CODE_VERSION_MISSING: &'static str = "install.version_missing";

    /// 稳定码：失败大类，与 CLI `--json` 的 `error.code` **同一词表**
    /// （[`InstallErrorKind::as_str`]，ASCII）。
    ///
    /// M686 的**加法**：清单失败要过 presenter 的 `Reason` 上屏，而 `Display` 是中文、不能进
    /// `{reason}` 这类参数位。码给调用方选模板 / 分类，人读原话仍走 [`Self::message`]。
    /// **`Display` 一个字没动**（CLI 与老调用方照旧打中文）。
    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.kind.as_str()
    }

    /// **实际使用的码**：`version_not_found` 的 `{version}` 清洗后为空时换成
    /// [`Self::CODE_VERSION_MISSING`]。
    ///
    /// `{status}` 不进表：它只来自下载大类 / 退出码的 `as_str()`（恒 ASCII），生产上不可能
    /// 被 `with_arg` 拒掉。其余 `install_*` 模板不带占位符，`self.code()` 与语义分类不变。
    #[must_use]
    pub fn effective_code(&self) -> &'static str {
        if self.kind == InstallErrorKind::VersionNotFound && !self.has_arg("version") {
            Self::CODE_VERSION_MISSING
        } else {
            self.code()
        }
    }

    /// 清洗后的参数表里有没有这个键（被 `with_arg` 拒掉的值不会入表）。
    fn has_arg(&self, name: &str) -> bool {
        self.neutral.iter().any(|(key, _)| *key == name)
    }

    /// 上屏参数：`(占位符名, 值)`。名字与中英模板里的 `{名字}` 逐字相同，调用方原样透传。
    ///
    /// 与 [`crate::setting::error::SettingError::args`] 同一口径：这里只给**语言中立**的机器串，
    /// 绝不放 `Display`（那是中文）。清单这一跳的兜底模板用 `{reason}`，取的就是 [`Self::code`]；
    /// 具体变体再由 [`Self::with_arg`] 补 `version` / `status` / `path` 等事实。
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, String)> {
        let mut args = vec![("reason", self.code().to_string())];
        args.extend(self.neutral.iter().cloned());
        args
    }
}

impl fmt::Display for InstallError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for InstallError {}

impl From<DownloadError> for InstallError {
    fn from(error: DownloadError) -> Self {
        let kind = match error.kind {
            DownloadErrorKind::Integrity => InstallErrorKind::Integrity,
            DownloadErrorKind::Io => InstallErrorKind::Io,
            DownloadErrorKind::InvalidRequest => InstallErrorKind::Metadata,
            DownloadErrorKind::NotFound
            | DownloadErrorKind::ServerError
            | DownloadErrorKind::Timeout
            | DownloadErrorKind::Network
            | DownloadErrorKind::RangeUnsupported
            | DownloadErrorKind::AllSourcesFailed => InstallErrorKind::Network,
        };
        let mut message = error.message.clone();
        if let Some(source) = &error.source {
            message.push_str(&format!("（源 {source}）"));
        }
        let status = error.leaf.unwrap_or(error.kind).as_str();
        let mut mapped = Self::new(kind, message).with_arg("status", status);
        if let Some(source) = error.source {
            mapped = mapped.with_arg("source", source);
        }
        mapped
    }
}

impl From<GameError> for InstallError {
    fn from(error: GameError) -> Self {
        let kind = match &error {
            GameError::Io { .. } => InstallErrorKind::Io,
            GameError::Json { .. }
            | GameError::InvalidAssetHash { .. }
            | GameError::InvalidInstallPath { .. } => InstallErrorKind::Metadata,
            GameError::MissingVersionId
            | GameError::MissingParent { .. }
            | GameError::CircularInheritance { .. }
            | GameError::InvalidCoordinate { .. }
            | GameError::CustomIsolationWithoutDir { .. }
            | GameError::DraftBusy => InstallErrorKind::Metadata,
        };
        let mut mapped = Self::new(kind, error.to_string());
        match &error {
            GameError::Json { context, .. } => mapped = mapped.with_arg("file", context.clone()),
            GameError::MissingParent {
                parent,
                required_by,
            } => {
                mapped = mapped
                    .with_arg("version", required_by.clone())
                    .with_arg("parent", parent.clone());
            }
            GameError::CircularInheritance { chain } => {
                mapped = mapped.with_arg("version", chain.join(" -> "));
            }
            GameError::InvalidCoordinate { raw, .. } => {
                mapped = mapped.with_arg("library", raw.clone());
            }
            GameError::InvalidAssetHash { hash } => mapped = mapped.with_arg("file", hash.clone()),
            GameError::InvalidInstallPath { field, raw, .. } => {
                mapped = mapped
                    .with_arg("field", *field)
                    .with_arg("path", raw.clone());
            }
            GameError::Io { path, .. } => {
                mapped = mapped.with_arg("path", path.display().to_string());
            }
            GameError::CustomIsolationWithoutDir { instance } => {
                mapped = mapped.with_arg("instance", instance.clone());
            }
            GameError::MissingVersionId | GameError::DraftBusy => {}
        }
        mapped
    }
}

impl From<crate::platform::error::PlatformError> for InstallError {
    fn from(error: crate::platform::error::PlatformError) -> Self {
        use crate::platform::error::PlatformError;
        let mut mapped = Self::new(InstallErrorKind::Io, error.to_string());
        match &error {
            PlatformError::Io { path, .. }
            | PlatformError::RedirectCorrupt { path, .. }
            | PlatformError::ReceiptCorrupt { path, .. }
            | PlatformError::DataRootLocked { root: path, .. }
            | PlatformError::RedirectTargetUnusable { from: path, .. } => {
                mapped = mapped.with_arg("path", path.display().to_string());
            }
            PlatformError::InvalidDataRoot { key, root } => {
                mapped = mapped
                    .with_arg("field", *key)
                    .with_arg("path", root.display().to_string());
            }
            PlatformError::InvalidInstanceId { id } => {
                mapped = mapped.with_arg("instance", id.clone())
            }
            PlatformError::NoExecutableDir
            | PlatformError::NoStandardDataDir { .. }
            | PlatformError::OverlappingDataRoots { .. }
            | PlatformError::RedirectCycle { .. }
            | PlatformError::MigrationRefused { .. }
            | PlatformError::RollbackFailed { .. } => {}
        }
        mapped
    }
}

#[cfg(test)]
mod tests;
