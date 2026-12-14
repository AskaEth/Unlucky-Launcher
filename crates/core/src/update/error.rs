//! 自更新错误：一份分类 + 一句人话 + 出错路径。
//!
//! 分类只服务三件事：给日志/事件一个稳定 id、判「要不要换源」、判「用户的包有没有被动过」。
//! core 不引 `thiserror`，手写 `Display`/`Error`（与 `download::error` 同一取舍）。

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use super::neutral::{clean_user_data_arg_value, is_neutral_arg_value};
use super::version::VersionError;

/// 自更新失败分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UpdateErrorKind {
    /// 版本号解析失败（清单里写了不是 semver 的东西）。
    InvalidVersion,
    /// 清单结构不合法：缺字段、摘要格式错、同一清单里重复版本、`size` 为 0。
    InvalidManifest,
    /// 清单声明的渠道与请求的渠道不符（拿 stable 清单当 beta 用）。
    ChannelMismatch,
    /// 更新源没有这份数据：渠道清单文件、产物文件不存在。
    SourceMissing,
    /// 更新源协议不支持（例如本地目录源里出现了 `http://` 地址）。
    UnsupportedSource,
    /// 远端源取字节失败：连不上、超时、5xx、所有候选源（含镜像）全挂。
    ///
    /// 与 [`Self::Io`] 分开是因为处置不同：网络失败值得隔一会儿重试/换镜像，
    /// 本地 IO 失败（盘满、没权限）重试多少次都一样。
    Network,
    /// 本地 IO 失败：读源、写暂存、替换落盘。
    Io,
    /// 摘要不符：拿到的字节与清单声明的不是同一份。
    DigestMismatch,
    /// 长度不符：典型成因是下载被截断，也可能清单写错。
    SizeMismatch,
    /// 清单没有配套签名文件（`<清单名>.sig` 不在源里）。
    ///
    /// 与 [`Self::SignatureInvalid`] 分开：这条是**发布侧漏了签名**，不是清单被改；
    /// 处置也不同（等发布侧补，或回滚发布），所以必须是两个分类。
    SignatureMissing,
    /// 签名文件本身坏了：不是 JSON、字段名拼错、`format` 不认识、`signatures` 是空的。
    SignatureMalformed,
    /// 本构建没有钉任何清单签名公钥（正式信任表为空）。
    ///
    /// 这是「构建形态」的问题，不是清单的问题：空表一律拒装，绝不「没钥就放行」。
    KeyringEmpty,
    /// 清单的签名者不在钉住的信任表里（`key_id` 一个都没命中）。
    SignatureUnknownKey,
    /// 签名对不上清单字节（清单被改过，或签名是给另一份清单的）。
    SignatureInvalid,
    /// 归档形态的产物里没有**唯一**的启动器本体（0 个候选，或不止一个）。
    ///
    /// 发布侧问题（打包脚本漏了可执行位、或一个归档里塞了两个启动器）：换源、重试都不变好。
    LauncherMissing,
    /// 归档里取出的本体不是 `target` 那个平台的可执行文件（魔数对不上）。
    ///
    /// 也是发布侧问题：`win-x64` 挂了个 ELF、或 `linux-x64` 挂了个 PE，都是清单写错。
    LauncherNotExecutable,
    /// 归档里取出的本体大小不合规：0 字节、超过上限、或与归档头声明的不符。
    LauncherSizeMismatch,
}

impl UpdateErrorKind {
    /// 全部 17 个 kind（顺序 = 声明顺序）。
    ///
    /// 这是「全部 kind」的单一真源：presenter 的 `UPDATE_FAILURE_CODES` 由**穷尽 match**生成，
    /// 并断言与这张表逐码一致。往枚举里加变体而不接线，会先在 presenter 的非穷尽 match 上编译失败。
    pub const ALL: [Self; 17] = [
        Self::InvalidVersion,
        Self::InvalidManifest,
        Self::ChannelMismatch,
        Self::SourceMissing,
        Self::UnsupportedSource,
        Self::Network,
        Self::Io,
        Self::DigestMismatch,
        Self::SizeMismatch,
        Self::SignatureMissing,
        Self::SignatureMalformed,
        Self::KeyringEmpty,
        Self::SignatureUnknownKey,
        Self::SignatureInvalid,
        Self::LauncherMissing,
        Self::LauncherNotExecutable,
        Self::LauncherSizeMismatch,
    ];

    /// 稳定字符串 id（日志、事件流、诊断规则输入用；**不要改名**）。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidVersion => "invalid_version",
            Self::InvalidManifest => "invalid_manifest",
            Self::ChannelMismatch => "channel_mismatch",
            Self::SourceMissing => "source_missing",
            Self::UnsupportedSource => "unsupported_source",
            Self::Network => "network",
            Self::Io => "io",
            Self::DigestMismatch => "digest_mismatch",
            Self::SizeMismatch => "size_mismatch",
            Self::SignatureMissing => "signature_missing",
            Self::SignatureMalformed => "signature_malformed",
            Self::KeyringEmpty => "keyring_empty",
            Self::SignatureUnknownKey => "signature_unknown_key",
            Self::SignatureInvalid => "signature_invalid",
            Self::LauncherMissing => "launcher_missing",
            Self::LauncherNotExecutable => "launcher_not_executable",
            Self::LauncherSizeMismatch => "launcher_size_mismatch",
        }
    }

    /// 换个源 / 重下一次是否可能变好（调用方据此决定重试，别在这里写死重试次数）。
    ///
    /// 清单本身不合法、协议不支持、渠道不符这几类换多少源都一样，所以只有字节层
    /// （摘要/长度）、网络（可能是瞬时抖动）与 IO（可能是瞬时占用）算可重试。
    ///
    /// 签名五兄弟**一律不可重试**：签名不对不是抖动，重试一千次还是不对。把它们标成可重试
    /// 会让壳层反复弹「网络问题，稍后重试」，掩盖真正的原因（发布侧漏签 / 钥没钉 / 清单被改）。
    ///
    /// 归档三兄弟（`LauncherMissing` / `LauncherNotExecutable` / `LauncherSizeMismatch`）同理：
    /// 它们说的是「发布侧打错了包」，重下一次拿到的还是同一个坏归档。
    #[must_use]
    pub const fn is_retryable(self) -> bool {
        matches!(
            self,
            Self::DigestMismatch | Self::SizeMismatch | Self::Network | Self::Io
        )
    }

    /// 是否属于「清单签名」这一组（壳层据此换文案：这不是网络问题，别让用户重试）。
    #[must_use]
    pub const fn is_signature(self) -> bool {
        matches!(
            self,
            Self::SignatureMissing
                | Self::SignatureMalformed
                | Self::KeyringEmpty
                | Self::SignatureUnknownKey
                | Self::SignatureInvalid
        )
    }
}

/// 语言中立的附加参数（空错误不分配：`UpdateError` 的体积要留在
/// `InstallFailure` 的 `result_large_err` 阈值以内）。
#[derive(Debug, Clone, PartialEq, Eq)]
struct ErrorArgs(Vec<(&'static str, String)>);

/// 自更新错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateError {
    /// 分类。
    pub kind: UpdateErrorKind,
    /// 人类可读描述（进日志；用户可见文案由上层按 kind 组织，别直接贴这里）。
    pub message: String,
    /// 出错的文件或目录（能定位到就带上）。
    pub path: Option<PathBuf>,
    /// 语言中立的模板参数（白名单见 [`Self::with_arg`]）。
    args: Option<Box<ErrorArgs>>,
}

impl UpdateError {
    /// 构造错误。
    #[must_use]
    pub fn new(kind: UpdateErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            path: None,
            args: None,
        }
    }

    /// 模板里的 `{path}` 清洗后为空时的缺参码（模板不含占位符）。
    pub const CODE_PATH_MISSING: &'static str = "update.path_missing";
    /// 模板里的 `{version}` 清洗后为空时的缺参码（模板不含占位符）。
    pub const CODE_VERSION_MISSING: &'static str = "update.version_missing";
    /// 模板里的 `{url}` 清洗后为空时的缺参码（模板不含占位符）。
    pub const CODE_URL_MISSING: &'static str = "update.url_missing";
    /// 模板里的 `{key}` 清洗后为空时的缺参码（模板不含占位符）。
    pub const CODE_KEY_MISSING: &'static str = "update.key_missing";

    /// 稳定码：直接复用 [`UpdateErrorKind::as_str`]，不另立一套词表。
    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.kind.as_str()
    }

    /// **实际使用的码**：模板里的用户数据占位符清洗后为空时换成对应的缺参码。
    ///
    /// - `size_mismatch` / `launcher_missing` / `launcher_not_executable` /
    ///   `launcher_size_mismatch` 的 `{path}` → [`Self::CODE_PATH_MISSING`]；
    /// - `invalid_version` 的 `{version}` → [`Self::CODE_VERSION_MISSING`]；
    /// - `source_missing` / `unsupported_source` / `network` 的 `{url}` →
    ///   [`Self::CODE_URL_MISSING`]；
    /// - `signature_unknown_key` 的 `{key}` → [`Self::CODE_KEY_MISSING`]。
    ///
    /// `signature_invalid` 的 `{key}` 不在表内：它只在命中钉住的钥之后才取值，而那几把钥的
    /// `key_id` 是编译期 ASCII 常量。`channel` 同理（只来自
    /// [`super::channel::Channel::as_str`]）。`io` / `digest_mismatch` 的 `path` 只进日志，
    /// 丢了不影响句子。`self.code()` 的语义码不变（分类、可重试判定照旧按 kind）。
    #[must_use]
    pub fn effective_code(&self) -> &'static str {
        if self.kind_uses_path_template() && self.cleaned_path().is_none() {
            return Self::CODE_PATH_MISSING;
        }
        match self.kind {
            UpdateErrorKind::InvalidVersion if !self.has_arg("version") => {
                Self::CODE_VERSION_MISSING
            }
            UpdateErrorKind::SourceMissing
            | UpdateErrorKind::UnsupportedSource
            | UpdateErrorKind::Network
                if !self.has_arg("url") =>
            {
                Self::CODE_URL_MISSING
            }
            UpdateErrorKind::SignatureUnknownKey if !self.has_arg("key") => Self::CODE_KEY_MISSING,
            _ => self.code(),
        }
    }

    /// 这个 kind 的目录模板里有没有 `{path}`。
    fn kind_uses_path_template(&self) -> bool {
        matches!(
            self.kind,
            UpdateErrorKind::SizeMismatch
                | UpdateErrorKind::LauncherMissing
                | UpdateErrorKind::LauncherNotExecutable
                | UpdateErrorKind::LauncherSizeMismatch
        )
    }

    /// 清洗后的参数表里有没有这个键（被 `with_arg` 拒掉的值不会入表）。
    fn has_arg(&self, key: &str) -> bool {
        self.args
            .as_ref()
            .is_some_and(|args| args.0.iter().any(|(name, _)| *name == key))
    }

    /// 清洗后的路径参数（剥 Cc / Cf / Zl / Zp；清洗后为空 ⇒ `None`）。
    fn cleaned_path(&self) -> Option<String> {
        let path = self.path.as_ref()?;
        let cleaned = clean_user_data_arg_value(&path.display().to_string());
        (!cleaned.is_empty()).then_some(cleaned)
    }

    /// 语言中立的模板参数。
    ///
    /// 键只接受 `path` / `url` / `version` / `status` / `key` / `signature` / `channel`；
    /// `path` 是**用户数据**（允许 CJK，先剥 Cc / Cf / Zl / Zp 再判空，见
    /// `clean_user_data_arg_value`），其余键必须语言中立。
    /// 中文散文、`io::Error` 原文与「尝试过的签名」拼接串都不在这里，它们在
    /// [`Self::detail`]（也就是逐字未动的 `message`）里。
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, String)> {
        let mut args = Vec::new();
        if let Some(path) = self.cleaned_path() {
            args.push(("path", path));
        }
        if let Some(extra) = &self.args {
            args.extend(extra.0.iter().cloned());
        }
        args
    }

    /// 富文本细节（未知 key 列表、尝试过的签名列表等）。
    ///
    /// 今天细节仍在 `message` 里（日志/老事件照旧），这个访问器只是给 presenter 一条
    /// 不解析 `Display` 的只读通道；以后若把细节从 `message` 挪出，调用方签名不用改。
    #[must_use]
    pub fn detail(&self) -> Option<&str> {
        Some(self.message.as_str())
    }

    /// 附加一个语言中立参数（键不在白名单内、或值不是语言中立值时直接丢弃）。
    ///
    /// 「语言中立」由 `neutral::is_neutral_arg_value` 判定：非空、无控制字符、无 CJK。
    /// `path` 只走 [`Self::with_path`]（它同时负责 `Display`，且按**用户数据**放行 CJK），
    /// 这里的 `path` 键会被忽略。`key` 是签名钥 id（发布侧的内部标识，不是用户输入），
    /// 仍按语言中立过滤。`status` 目前只指「GitHub 清单请求的 HTTP 状态」，不是通用状态字段。
    #[must_use]
    pub fn with_arg(mut self, key: &'static str, value: impl Into<String>) -> Self {
        if key == "path" || !NEUTRAL_ARG_KEYS.contains(&key) {
            return self;
        }
        let value = value.into();
        if is_neutral_arg_value(&value) {
            self.args
                .get_or_insert_with(|| Box::new(ErrorArgs(Vec::new())))
                .0
                .push((key, value));
        }
        self
    }

    /// 清单不合法。
    #[must_use]
    pub fn invalid_manifest(message: impl Into<String>) -> Self {
        Self::new(UpdateErrorKind::InvalidManifest, message)
    }

    /// 标注出错路径。
    #[must_use]
    pub fn with_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.path = Some(path.into());
        self
    }

    /// 分类是否可重试。
    #[must_use]
    pub const fn is_retryable(&self) -> bool {
        self.kind.is_retryable()
    }

    /// 把底层 IO 错误包成「某个路径上的 IO 失败」。
    #[must_use]
    pub fn io_at(path: &Path, source: &io::Error) -> Self {
        Self::new(UpdateErrorKind::Io, source.to_string()).with_path(path)
    }
}

/// 白名单参数键（i18n 模板占位符；除此之外的键一律丢弃）。
///
/// `status` 目前只指「GitHub 清单请求的 HTTP 状态」，不是通用状态字段。
const NEUTRAL_ARG_KEYS: [&str; 7] = [
    "path",
    "url",
    "version",
    "status",
    "key",
    "signature",
    "channel",
];

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.path {
            Some(path) => write!(
                f,
                "[{}] {}（{}）",
                self.kind.as_str(),
                self.message,
                path.display()
            ),
            None => write!(f, "[{}] {}", self.kind.as_str(), self.message),
        }
    }
}

impl std::error::Error for UpdateError {}

impl From<VersionError> for UpdateError {
    fn from(error: VersionError) -> Self {
        let input = error.input().to_string();
        Self::new(UpdateErrorKind::InvalidVersion, error.to_string()).with_arg("version", input)
    }
}
