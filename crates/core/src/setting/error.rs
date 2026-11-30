//! setting 层错误类型与结果别名。
//!
//! ## M484：错误也能是「码 + args」（`Display` 一个字都没动）
//!
//! 这一族的 [`fmt::Display`] 全是中文（`IO 失败 @ …` / `文件只读，拒绝保存: …`），CLI 打 stderr 靠它、
//! 老调用方也靠它——所以那条通道**不许改口径**。问题出在它同时被 GUI 拿去上屏：设置页写盘失败时
//! （助手页的密钥行、MCP 的令牌行）那句中文整句进了 `SettingsAiRefused` 的 `{reason}`，英文界面上就是
//! 一行中文。
//!
//! 治法与 M480 的 [`crate::download::proxy::ProxyProblem`] **同一个形状**：core 交出
//! [`SettingError::code`] + [`SettingError::args`]（加法 API），句子在中英目录里
//! （`crates/i18n/src/catalog/settings/ai.rs` 的 `SettingsError*`），UI 按语言现求。
//!
//! | 码 | 什么时候 | 参数 |
//! |---|---|---|
//! | [`SettingError::CODE_IO`] | 读写文件失败，且 `kind` 认不得（兜底） | `{path}` `{reason}` |
//! | [`SettingError::IO_CODES`] 的六条 | 读写文件失败，`kind` 认得（M486，见下一节） | `{path}` |
//! | [`SettingError::CODE_JSON`] | 解析 / 序列化失败 | `{path}` `{reason}` |
//! | [`SettingError::CODE_READ_ONLY`] | 只读档（`$schema` 认不出 / 更新版本写过） | `{path}` |
//! | [`SettingError::CODE_UNREADABLE`] | 不可读档（不可信文件） | `{path}` `{compat}` |
//! | [`SettingError::CODE_UNKNOWN_KEY`] | schema 里没有这个键 | `{key}` |
//! | [`SettingError::CODE_INVALID_VALUE`] | 值不合法（类型 / 范围 / 枚举） | `{key}` `{reason}` |
//! | [`SettingError::CODE_DEPRECATED_KEY`] | 键已废弃 | `{key}` `{replaced_by}` |
//! | [`SettingError::CODE_CHAIN_BROKEN`] | 迁移链断链 | `{reason}` |
//! | [`SettingError::CODE_MIGRATION`] | 单步迁移失败 | `{from}` `{to}` `{reason}` |
//! | [`SettingError::CODE_PLATFORM`] | platform 层透传 | `{reason}` |
//!
//! ## M486：`Io` 按 [`io::ErrorKind`] 分化，两种语言各说自己的话
//!
//! M484 把 `Io` 的 `{reason}` 从 OS 原文换成了与系统语言无关的 `kind` + errno（下一节讲为什么），
//! 英文界面因此干净了，**代价是中文界面那一格变成英文**：`permission denied (os error 5)`。
//! 「两种语言都说自己的话」只有一个办法：`Io` 不再只交**一个**码，而是按 `kind` 分化——每种语言
//! 各写一句（`crates/i18n/src/catalog/settings/ai.rs` 的 `SettingsErrorIo*`）。
//!
//! **哪些 kind 值得单独一句**（判据 + 本机实测，`io::Error::from_raw_os_error` / 真实 `fs::rename`）：
//!
//! | 码 | 认领的 kind | Windows 上的来路 | 为什么值得单独一句 |
//! |---|---|---|---|
//! | `…io.permission_denied` | `PermissionDenied` | `5 ERROR_ACCESS_DENIED`（只读属性 / ACL / 安全软件 / 目标是目录） | 最常见的一档；能做的事（换目录、去只读、提权）与其它档不重叠 |
//! | `…io.not_found` | `NotFound` | `2` / `3`（父目录不存在、盘符没了、中间一段是文件） | 建议是「找回那个文件夹」，不是「要权限」 |
//! | `…io.disk_full` | `StorageFull` | `112 ERROR_DISK_FULL` / `39 ERROR_HANDLE_DISK_FULL` | 唯一一档用户当场能自己解决的（清空间） |
//! | `…io.read_only_volume` | `ReadOnlyFilesystem` | `19 ERROR_WRITE_PROTECT`（写保护卷 / 只读挂载 / 只读解锁的 BitLocker） | 改属性没用，得换盘或解锁——建议与「没权限」正相反 |
//! | `…io.is_a_directory` | `IsADirectory` | Unix 上 `rename` 撞目录（`EISDIR`）；Windows 实测落成 `PermissionDenied` | 建议是「把那个文件夹挪开」，一秒钟的事，值得直说 |
//! | `…io.invalid_filename` | `InvalidFilename` | `123 ERROR_INVALID_NAME` / 路径过长 | 建议是「改名字 / 换浅一点的目录」，与权限无关 |
//!
//! **进兜底（不单独一句）的**：`Uncategorized` / `NotADirectory` / `DirectoryNotEmpty` /
//! `AlreadyExists` / `QuotaExceeded` / `Interrupted` …——理由分两类：
//!
//! ① **Windows 上「文件被别的程序占用」根本认不出**：`32 ERROR_SHARING_VIOLATION` 与
//!     `33 ERROR_LOCK_VIOLATION`（另一个启动器实例、杀毒软件正扫这个文件，现实里很常见）映射成
//!    `Uncategorized` ⇒ 想给它单独一句也做不到。**这就是 `{reason}` 必须留作兜底的理由**：
//!    认不出 `kind` 时至少还能把 errno 说出来。
//! ② 其余几种在**这条写盘路径上**要么被上面几档吃掉（实测：路径中间一段是文件 → Windows 给
//!    `NotFound(3)`），要么给不出比现有几档更有用的建议 ⇒ 归通用码，句子不假装懂细节。
//!
//! **`{reason}` 只留在通用码里**：`…io.permission_denied` 那六条的 `args()` 只有 `{path}`——
//! 它们的句子自己就说清了是什么事，再塞一串 `permission denied (os error 5)` 等于中文界面上又多一句
//! 英文。代价写实：`kind` 认得时用户看不到 errno（要报 bug 得看 `Display` 那条通道，CLI 会打）。
//!
//! ## `{reason}` 里 `Io` 那一格为什么**不是** `io::Error` 的原文（M484 实测）
//!
//! `std::io::Error` 的 `Display` **随操作系统的界面语言**：同一份代码在中文 Windows 上给
//! `拒绝访问。 (os error 5)`，英文 Windows 上给 `Access is denied. (os error 5)`。也就是说
//! 「英文界面上一个字中文都没有」这条判据，拿 OS 原文是**做不到**的（用户把启动器设成英文、系统仍是
//! 中文——这在中文用户里恰恰是常态，取证时就是这么撞上的）。
//!
//! 所以通用码 [`SettingError::CODE_IO`] 的 `{reason}` 走一条**与系统语言无关**的说法：
//! `io::ErrorKind` 的 `Display`（Rust 的固定英文词表）+ 原始错误码，例如
//! `permission denied (os error 5)`。`Display` 那一条通道**照旧**打 OS 原文（CLI 是中文界面，
//! 那句「拒绝访问」正是用户要的）——两条通道各说各的语言，不是同一句话的两种翻译。
//!
//! ## 码是契约
//!
//! 改一个字符串 = 改一条契约：UI 侧的接线表（`app-iced/src/pages/settings/ai/keys.rs`）按这些码找
//! 模板。认不出 ⇒ **画 core 原文**（错误场景画空白比画中文更糟，这条与设置行「认不出画空」不同）。
//! 与 `dto::SettingRowView::CODE_*` 同族：它们是**字符串**而不是 `unlucky_i18n::Key`，因为 `i18n`
//! 零依赖、`Key` 过不了事件边界。

use std::fmt;
use std::io;
use std::path::PathBuf;

use crate::platform::error::PlatformError;

use super::schema::{SchemaCompat, SchemaVersion};

/// setting 层的结果别名。
pub type SettingResult<T> = Result<T, SettingError>;

/// 配置读写与迁移可能出的问题。
#[derive(Debug)]
pub enum SettingError {
    /// 文件系统操作失败。
    Io {
        /// 出错路径。
        path: PathBuf,
        /// 底层错误。
        source: io::Error,
    },
    /// JSON 解析/序列化失败。
    Json {
        /// 出错路径。
        path: PathBuf,
        /// 底层错误。
        source: serde_json::Error,
    },
    /// 文件是只读档（`READ_ONLY`），拒绝保存。
    ReadOnly {
        /// 文件路径。
        path: PathBuf,
    },
    /// 文件不可读档（`UNREADABLE`），全程不写。
    Unreadable {
        /// 文件路径。
        path: PathBuf,
        /// 判定依据。
        compat: SchemaCompat,
    },
    /// schema 里没有这个键（AI 白名单外的键也走这里）。
    UnknownKey {
        /// 键。
        key: String,
    },
    /// 值不合法（类型/范围/枚举）。
    InvalidValue {
        /// 键。
        key: String,
        /// 原因。
        reason: String,
    },
    /// 键已废弃，写必须走替代键。
    DeprecatedKey {
        /// 用户/调用方给的旧键。
        key: String,
        /// 替代键。
        replaced_by: &'static str,
    },
    /// 迁移链断链/缺环/顺序错。
    ChainBroken {
        /// 原因。
        reason: String,
    },
    /// 单步迁移失败。
    Migration {
        /// 起始版本。
        from: SchemaVersion,
        /// 目标版本。
        to: SchemaVersion,
        /// 原因。
        reason: String,
    },
    /// platform 层错误透传。
    Platform(PlatformError),
}

impl SettingError {
    /// 读写文件失败，且 `kind` 认不得（`{path}` `{reason}`）。`Io` 一族的**兜底码**。
    pub const CODE_IO: &'static str = "setting.error.io";
    /// 没有权限写这个文件（`{path}`）。认领 [`io::ErrorKind::PermissionDenied`]。
    pub const CODE_IO_PERMISSION_DENIED: &'static str = "setting.error.io.permission_denied";
    /// 文件或它所在的文件夹不存在（`{path}`）。认领 [`io::ErrorKind::NotFound`]。
    pub const CODE_IO_NOT_FOUND: &'static str = "setting.error.io.not_found";
    /// 磁盘满了（`{path}`）。认领 [`io::ErrorKind::StorageFull`]。
    pub const CODE_IO_DISK_FULL: &'static str = "setting.error.io.disk_full";
    /// 目标是只读的卷 / 只读挂载（`{path}`）。认领 [`io::ErrorKind::ReadOnlyFilesystem`]。
    pub const CODE_IO_READ_ONLY_VOLUME: &'static str = "setting.error.io.read_only_volume";
    /// 那个路径上已经有个文件夹（`{path}`）。认领 [`io::ErrorKind::IsADirectory`]。
    pub const CODE_IO_IS_A_DIRECTORY: &'static str = "setting.error.io.is_a_directory";
    /// 系统不认这个文件名 / 路径太长（`{path}`）。认领 [`io::ErrorKind::InvalidFilename`]。
    pub const CODE_IO_INVALID_FILENAME: &'static str = "setting.error.io.invalid_filename";
    /// JSON 解析 / 序列化失败（`{path}` `{reason}`）。
    pub const CODE_JSON: &'static str = "setting.error.json";
    /// 文件只读，拒绝保存（`{path}`）。
    pub const CODE_READ_ONLY: &'static str = "setting.error.read_only";
    /// 文件不可读档，全程不写（`{path}` `{compat}`）。
    pub const CODE_UNREADABLE: &'static str = "setting.error.unreadable";
    /// schema 里没有这个键（`{key}`）。
    pub const CODE_UNKNOWN_KEY: &'static str = "setting.error.unknown_key";
    /// 值不合法（`{key}` `{reason}`）。
    pub const CODE_INVALID_VALUE: &'static str = "setting.error.invalid_value";
    /// 键已废弃，写必须走替代键（`{key}` `{replaced_by}`）。
    pub const CODE_DEPRECATED_KEY: &'static str = "setting.error.deprecated_key";
    /// 迁移链断链 / 缺环 / 顺序错（`{reason}`）。
    pub const CODE_CHAIN_BROKEN: &'static str = "setting.error.chain_broken";
    /// 单步迁移失败（`{from}` `{to}` `{reason}`）。
    pub const CODE_MIGRATION: &'static str = "setting.error.migration";
    /// platform 层错误透传（`{reason}`）。
    pub const CODE_PLATFORM: &'static str = "setting.error.platform";

    /// `Io` 一族按 [`io::ErrorKind`] 分化出来的码：`(码, 它认领的 kind)`（M486）。
    ///
    /// 通用码 [`Self::CODE_IO`] **不在表里**：它不认领任何 `kind`，是「表里没有的都归我」的兜底。
    /// 这张表是唯一真相——[`Self::code`] 查的就是它，所以「表里登记了却没生效」在结构上不可能；
    /// 反过来「加了一条 kind 却忘了加目录」由 UI 侧的接线用例守着（它按本表遍历）。
    pub const IO_CODES: &'static [(&'static str, io::ErrorKind)] = &[
        (
            Self::CODE_IO_PERMISSION_DENIED,
            io::ErrorKind::PermissionDenied,
        ),
        (Self::CODE_IO_NOT_FOUND, io::ErrorKind::NotFound),
        (Self::CODE_IO_DISK_FULL, io::ErrorKind::StorageFull),
        (
            Self::CODE_IO_READ_ONLY_VOLUME,
            io::ErrorKind::ReadOnlyFilesystem,
        ),
        (Self::CODE_IO_IS_A_DIRECTORY, io::ErrorKind::IsADirectory),
        (
            Self::CODE_IO_INVALID_FILENAME,
            io::ErrorKind::InvalidFilename,
        ),
    ];

    /// 全部码（`Io` 一族在最前，其余按变体声明顺序）。给「码表有没有漏一条」这类守卫用：UI 侧的
    /// 接线表与目录侧的清单都按它遍历。
    pub const ALL_CODES: &'static [&'static str] = &[
        Self::CODE_IO,
        Self::CODE_IO_PERMISSION_DENIED,
        Self::CODE_IO_NOT_FOUND,
        Self::CODE_IO_DISK_FULL,
        Self::CODE_IO_READ_ONLY_VOLUME,
        Self::CODE_IO_IS_A_DIRECTORY,
        Self::CODE_IO_INVALID_FILENAME,
        Self::CODE_JSON,
        Self::CODE_READ_ONLY,
        Self::CODE_UNREADABLE,
        Self::CODE_UNKNOWN_KEY,
        Self::CODE_INVALID_VALUE,
        Self::CODE_DEPRECATED_KEY,
        Self::CODE_CHAIN_BROKEN,
        Self::CODE_MIGRATION,
        Self::CODE_PLATFORM,
    ];

    /// 稳定码（M484 加法 API；UI 侧接线表按它找模板）。
    ///
    /// `Io` 那一支按 `kind` 分化（M486，见 [`Self::IO_CODES`]）；认不得的 `kind` 落兜底 [`Self::CODE_IO`]。
    /// 不再是 `const fn`：判 `kind` 要读 `io::Error` 的内部字段，那是运行期的事。
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Io { source, .. } => io_code(source.kind()),
            Self::Json { .. } => Self::CODE_JSON,
            Self::ReadOnly { .. } => Self::CODE_READ_ONLY,
            Self::Unreadable { .. } => Self::CODE_UNREADABLE,
            Self::UnknownKey { .. } => Self::CODE_UNKNOWN_KEY,
            Self::InvalidValue { .. } => Self::CODE_INVALID_VALUE,
            Self::DeprecatedKey { .. } => Self::CODE_DEPRECATED_KEY,
            Self::ChainBroken { .. } => Self::CODE_CHAIN_BROKEN,
            Self::Migration { .. } => Self::CODE_MIGRATION,
            Self::Platform(_) => Self::CODE_PLATFORM,
        }
    }

    /// 这个码属不属于 `Io` 一族（通用兜底码 + [`Self::IO_CODES`] 的六条）。
    ///
    /// 给「这条失败是写盘失败，但具体哪一档不重要」的调用方用（例如 `store.rs` 的跨平台用例：
    /// 两平台失败在**不同**地方、给出**不同**的 `kind`，那里断的是族属，精确值由 core 的纯函数
    /// 单测逐档钉死）。
    #[must_use]
    pub fn is_io_code(code: &str) -> bool {
        code == Self::CODE_IO || Self::IO_CODES.iter().any(|(own, _)| *own == code)
    }

    /// 目录参数：`(占位符名, 上屏文本)`。名字与中英模板里的 `{名字}` 逐字相同，调用方**原样透传**
    /// （不改名、不拼句子、不在这里做任何本地化）。
    ///
    /// 每次调用现算（路径 / 底层错误 / 迁移版本都要格式化），不是缓存的表：一条错误只上屏一次。
    ///
    /// `Io` 那一支的 `{reason}` 只给**兜底码**：认得的 `kind` 有自己的句子，多塞一句英文没意义（M486）。
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::Io { path, source } => {
                let path = path.display().to_string();
                if io_code(source.kind()) == Self::CODE_IO {
                    vec![("path", path), ("reason", io_reason(source))]
                } else {
                    vec![("path", path)]
                }
            }
            Self::Json { path, source } => vec![
                ("path", path.display().to_string()),
                ("reason", source.to_string()),
            ],
            Self::ReadOnly { path } => vec![("path", path.display().to_string())],
            Self::Unreadable { path, compat } => vec![
                ("path", path.display().to_string()),
                ("compat", compat.as_str().to_string()),
            ],
            Self::UnknownKey { key } => vec![("key", key.clone())],
            Self::InvalidValue { key, reason } => {
                vec![("key", key.clone()), ("reason", reason.clone())]
            }
            Self::DeprecatedKey { key, replaced_by } => {
                vec![
                    ("key", key.clone()),
                    ("replaced_by", (*replaced_by).to_string()),
                ]
            }
            Self::ChainBroken { reason } => vec![("reason", reason.clone())],
            Self::Migration { from, to, reason } => vec![
                ("from", from.to_string()),
                ("to", to.to_string()),
                ("reason", reason.clone()),
            ],
            Self::Platform(err) => vec![("reason", err.to_string())],
        }
    }
}

impl fmt::Display for SettingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "IO 失败 @ {}: {source}", path.display()),
            Self::Json { path, source } => write!(f, "JSON 失败 @ {}: {source}", path.display()),
            Self::ReadOnly { path } => write!(f, "文件只读，拒绝保存: {}", path.display()),
            Self::Unreadable { path, compat } => write!(
                f,
                "文件不可读（{}），全程不写: {}",
                compat.as_str(),
                path.display()
            ),
            Self::UnknownKey { key } => write!(f, "schema 未定义该键: {key}"),
            Self::InvalidValue { key, reason } => write!(f, "值不合法 [{key}]: {reason}"),
            Self::DeprecatedKey { key, replaced_by } => {
                write!(f, "键 {key} 已废弃，请改用 {replaced_by}")
            }
            Self::ChainBroken { reason } => write!(f, "迁移链不完整: {reason}"),
            Self::Migration { from, to, reason } => {
                write!(f, "迁移 {from} → {to} 失败: {reason}")
            }
            Self::Platform(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for SettingError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Json { source, .. } => Some(source),
            Self::Platform(err) => Some(err),
            _ => None,
        }
    }
}

impl From<PlatformError> for SettingError {
    fn from(err: PlatformError) -> Self {
        Self::Platform(err)
    }
}

#[cfg(test)]
#[path = "error/tests.rs"]
mod tests;

/// 某个 `kind` 该用哪个码：表里认领了就用那条，认不得落在通用的 [`SettingError::CODE_IO`]。
fn io_code(kind: io::ErrorKind) -> &'static str {
    SettingError::IO_CODES
        .iter()
        .find(|(_, claimed)| *claimed == kind)
        .map_or(SettingError::CODE_IO, |(code, _)| *code)
}

/// 兜底码 `{reason}` 的那一格：**与系统语言无关**的 `kind` + 原始错误码（理由见模块头 M484 那一节）。
///
/// 不用 `source.to_string()`：那是操作系统的界面语言（中文 Windows 上就是 `拒绝访问。 (os error 5)`），
/// 而这一格要进英文界面。`raw_os_error()` 在「由 `io::Error::new` 构造、没有 OS 错误码」时是 `None`，
/// 那就只给 `kind`。
fn io_reason(source: &io::Error) -> String {
    match source.raw_os_error() {
        Some(code) => format!("{} (os error {code})", source.kind()),
        None => source.kind().to_string(),
    }
}
