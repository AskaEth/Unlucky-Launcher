//! `core::game` 的错误类型。
//!
//! 采用手写 `Display`/`Error` 而不用 `thiserror`：core 的依赖面越窄越好（D3 模块纪律），
//! 且这里的变体数量固定、不需要派生宏的收益。

use std::fmt;
use std::path::{Path, PathBuf};

use crate::setting::error::io_reason;
use crate::update::neutral::clean_user_data_arg_value;

/// `core::game` 的失败集合。
#[derive(Debug)]
pub enum GameError {
    /// JSON 解析/序列化失败（版本清单、版本 JSON、profiles）。
    Json {
        /// 出错的文档种类，用于给用户看上下文（如 `version_manifest_v2`）。
        context: String,
        /// 底层 serde_json 错误。
        source: serde_json::Error,
    },
    /// 清单或版本 JSON 缺少必需的 `id`。
    MissingVersionId,
    /// `inheritsFrom` 指向的父版本在本仓库中不存在。
    MissingParent {
        /// 缺失的父版本 id。
        parent: String,
        /// 发起继承的子版本 id。
        required_by: String,
    },
    /// `inheritsFrom` 成环。
    CircularInheritance {
        /// 从根到环的 id 链（首尾为同一个 id）。
        chain: Vec<String>,
    },
    /// Maven 坐标（`group:artifact:version[:classifier][@ext]`）不合法。
    InvalidCoordinate {
        /// 原始字符串。
        raw: String,
        /// 不合法的原因。
        reason: &'static str,
    },
    /// 资源对象哈希不合法（长度不足以做两级分片）。
    InvalidAssetHash {
        /// 原始哈希。
        hash: String,
    },
    /// 清单给的安装落点不合法（绝对路径 / 盘符 / `..` / NUL …），拒绝按它落盘。
    ///
    /// 判据只有一份：[`super::install_path::judge`]（四个落点与 adopt 的版本 id 白名单共用）。
    InvalidInstallPath {
        /// 字段名（`downloads.artifact.path` / `jar` / `assetIndex.id` …）。
        field: &'static str,
        /// 原始字符串。
        raw: String,
        /// 拒收原因。
        reason: &'static str,
    },
    /// 文件系统错误。
    Io {
        /// 出错的路径。
        path: PathBuf,
        /// 底层 IO 错误。
        source: std::io::Error,
    },
    /// 已有草稿持有写权，同一仓库同时只允许一个写会话。
    DraftBusy,
    /// 实例隔离档位是 `custom`，但没有可用的自定义目录（不猜默认值）。
    CustomIsolationWithoutDir {
        /// 实例 id（可能为空：调用方没给实例上下文）。
        instance: String,
    },
}

impl fmt::Display for GameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json { context, source } => write!(f, "解析 {context} 失败: {source}"),
            Self::MissingVersionId => write!(f, "版本 JSON 缺少 id"),
            Self::MissingParent {
                parent,
                required_by,
            } => write!(
                f,
                "版本 {required_by} 继承的父版本 {parent} 不存在（缺失前置版本）"
            ),
            Self::CircularInheritance { chain } => {
                write!(f, "版本继承成环: {}", chain.join(" -> "))
            }
            Self::InvalidCoordinate { raw, reason } => {
                write!(f, "Maven 坐标不合法（{reason}）: {raw}")
            }
            Self::InvalidAssetHash { hash } => {
                write!(f, "资源哈希不合法（短于两个字符）: {hash}")
            }
            Self::InvalidInstallPath { field, raw, reason } => {
                write!(f, "安装落点不合法（{field}：{reason}）: {raw:?}")
            }
            Self::Io { path, source } => write!(f, "IO 失败 {}: {source}", path.display()),
            Self::DraftBusy => write!(f, "已有草稿持有写权（单写者约束）"),
            Self::CustomIsolationWithoutDir { instance } => {
                if instance.is_empty() {
                    write!(f, "隔离档位为 custom，但没有指定自定义运行目录")
                } else {
                    write!(
                        f,
                        "实例 {instance} 的隔离档位为 custom，但没有指定自定义运行目录"
                    )
                }
            }
        }
    }
}

impl std::error::Error for GameError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Json { source, .. } => Some(source),
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl GameError {
    /// JSON 解析 / 序列化失败。
    pub const CODE_JSON: &'static str = "game.json";
    /// 版本 JSON 缺少 `id`。
    pub const CODE_MISSING_VERSION_ID: &'static str = "game.missing_version_id";
    /// 父版本不存在。
    pub const CODE_MISSING_PARENT: &'static str = "game.missing_parent";
    /// 继承成环。
    pub const CODE_CIRCULAR_INHERITANCE: &'static str = "game.circular_inheritance";
    /// Maven 坐标不合法。
    pub const CODE_INVALID_COORDINATE: &'static str = "game.invalid_coordinate";
    /// 资源哈希不合法。
    pub const CODE_INVALID_ASSET_HASH: &'static str = "game.invalid_asset_hash";
    /// 安装落点不合法。
    pub const CODE_INVALID_INSTALL_PATH: &'static str = "game.invalid_install_path";
    /// 文件系统错误。
    pub const CODE_IO: &'static str = "game.io";
    /// 模板里的 `{path}` 清洗后为空（模板不含占位符）。
    ///
    /// `GameError` 的 `Io` 只会从启动链进模板（`GameIo`），所以缺参码落在 `launch.*` 域：
    /// 用户看到这条时的动作是「重开实例 / 换目录」，与 `launch.path_missing` 相同。
    pub const CODE_PATH_MISSING: &'static str =
        crate::launch::error::LaunchError::CODE_PATH_MISSING;
    /// 已有草稿持有写权。
    pub const CODE_DRAFT_BUSY: &'static str = "game.draft_busy";
    /// `custom` 隔离档位缺目录。
    pub const CODE_CUSTOM_ISOLATION_WITHOUT_DIR: &'static str = "game.custom_isolation_without_dir";

    /// 稳定机读码（`Display` 的中文照旧不动）。
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Json { .. } => Self::CODE_JSON,
            Self::MissingVersionId => Self::CODE_MISSING_VERSION_ID,
            Self::MissingParent { .. } => Self::CODE_MISSING_PARENT,
            Self::CircularInheritance { .. } => Self::CODE_CIRCULAR_INHERITANCE,
            Self::InvalidCoordinate { .. } => Self::CODE_INVALID_COORDINATE,
            Self::InvalidAssetHash { .. } => Self::CODE_INVALID_ASSET_HASH,
            Self::InvalidInstallPath { .. } => Self::CODE_INVALID_INSTALL_PATH,
            Self::Io { .. } => Self::CODE_IO,
            Self::DraftBusy => Self::CODE_DRAFT_BUSY,
            Self::CustomIsolationWithoutDir { .. } => Self::CODE_CUSTOM_ISOLATION_WITHOUT_DIR,
        }
    }

    /// **实际使用的码**：`Io` 的 `{path}` 清洗后为空时换成 [`Self::CODE_PATH_MISSING`]。
    #[must_use]
    pub fn effective_code(&self) -> &'static str {
        match self {
            Self::Io { path, .. } if path_is_missing(path) => Self::CODE_PATH_MISSING,
            _ => self.code(),
        }
    }

    /// 语言中立参数：版本 id、字段名、原始坐标 / 哈希 / 落点、路径、`kind` + errno。
    ///
    /// `InvalidCoordinate` / `InvalidInstallPath` 的 `{reason}` 是中文说明（`Display` 要它），
    /// 所以**不进参数位**；参数给的是 `raw` / `field` 这些机器事实。
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::Json { context, source } => {
                vec![("context", context.clone()), ("reason", source.to_string())]
            }
            Self::MissingVersionId | Self::DraftBusy => Vec::new(),
            Self::MissingParent {
                parent,
                required_by,
            } => vec![
                ("parent", parent.clone()),
                ("required_by", required_by.clone()),
            ],
            Self::CircularInheritance { chain } => {
                vec![("chain", chain.join(" -> "))]
            }
            Self::InvalidCoordinate { raw, .. } => vec![("raw", raw.clone())],
            Self::InvalidAssetHash { hash } => vec![("hash", hash.clone())],
            Self::InvalidInstallPath { field, raw, .. } => {
                vec![("field", (*field).to_string()), ("raw", raw.clone())]
            }
            Self::Io { path, source } => {
                let mut args = Vec::new();
                let cleaned = clean_user_data_arg_value(&path.display().to_string());
                if !cleaned.is_empty() {
                    args.push(("path", cleaned));
                }
                args.push(("reason", io_reason(source)));
                args
            }
            Self::CustomIsolationWithoutDir { instance } => {
                vec![("instance", instance.clone())]
            }
        }
    }

    /// 包装 serde_json 错误并带上文档上下文。
    pub fn json(context: impl Into<String>, source: serde_json::Error) -> Self {
        Self::Json {
            context: context.into(),
            source,
        }
    }

    /// 包装 IO 错误并带上路径。
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

/// 路径清洗后是否为空（剥 Cc / Cf / Zl / Zp）。
fn path_is_missing(path: &Path) -> bool {
    clean_user_data_arg_value(&path.display().to_string()).is_empty()
}

#[cfg(test)]
#[path = "error/tests.rs"]
mod tests;
