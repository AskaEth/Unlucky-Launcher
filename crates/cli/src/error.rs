//! 错误形状与退出码。
//!
//! 约定（10-cli-design.md §3）：**0 成功 / 1 用户错误 / 2 内部错误**。
//! 用户错误 = 用法错、目标不存在、环境不支持、依赖模块未接线；
//! 内部错误 = 不该发生的事（序列化失配等），脚本见到 2 应该当 bug 报。
//!
//! 例外：数据根被**另一个**启动器实例占用时退出码是
//! [`unlucky_core::platform::error::EXIT_DATA_ROOT_LOCKED`]（75，BSD `EX_TEMPFAIL`）——
//! 它是「稍后重试」而不是用户错误，脚本要能和 1 分开。映射在 [`CliError::platform`]。

use std::fmt;

use serde_json::{json, Value};

use unlucky_core::platform::error::PlatformError;

/// 退出码：成功。
pub const EXIT_OK: i32 = 0;
/// 退出码：用户错误。
pub const EXIT_USER: i32 = 1;
/// 退出码：内部错误。
pub const EXIT_INTERNAL: i32 = 2;

/// 错误大类（决定退出码）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// 用户侧问题：改参数/改环境可解决。
    User,
    /// 内部问题：不该发生，应报 bug。
    Internal,
}

impl ErrorKind {
    /// 稳定名（`--json` 输出用）。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Internal => "internal",
        }
    }

    /// 对应的进程退出码。
    #[must_use]
    pub const fn exit_code(self) -> i32 {
        match self {
            Self::User => EXIT_USER,
            Self::Internal => EXIT_INTERNAL,
        }
    }
}

/// 一条 CLI 错误。
///
/// `code` 是给脚本的稳定机读标识（`usage` / `not_found` / `unsupported_os` …），
/// `message` 是给人看的中文说明，`hint` 是「下一步该做什么」。
#[derive(Debug, Clone)]
pub struct CliError {
    kind: ErrorKind,
    code: &'static str,
    message: String,
    hint: Option<String>,
    /// 覆盖 [`ErrorKind`] 的退出码（M662：数据根被占用的 75）。
    ///
    /// `kind` 只有两档（用户 1 / 内部 2），而「另一个实例占着数据根」是**可重试的临时失败**，
    /// 脚本要能和用户错误分开（[`unlucky_core::platform::error::EXIT_DATA_ROOT_LOCKED`]）。
    /// 只有带结构化退出码的错误才填这一格；`None` = 按 `kind` 走。
    exit_code: Option<i32>,
    /// `--json` 信封里 `error.detail` 的结构化载荷（可选）。
    ///
    /// 为什么要有它：`code` 只分到「哪条命令的哪一类失败」（`update_apply_failed`），
    /// 而脚本真正要分流的是**底层原因**（`digest_mismatch` / `network` / `invalid_manifest`）。
    /// 那些原因以前只出现在人读 `message` 里（`应用更新失败（digest_mismatch）：…`），
    /// 脚本不解析散文就分不出来。`detail` 把它们挪进机器可读字段。
    ///
    /// **装箱**：`serde_json::Value` 有 32 字节，直接塞进 `CliError` 会把它顶到 144 字节，
    /// 于是所有 `Result<_, CliError>` 都触发 `clippy::result_large_err`（阈值 128）。
    /// `Option<Box<_>>` 只占 8 字节，错误对象保持轻量。
    detail: Option<Box<Value>>,
}

/// 把模板里的程序名占位符渲染掉（M82 r3）。
///
/// 渲染放在**构造时**，而不是打印时：错误有两条出口（人类可读 stderr、`--json` 信封），
/// 只在打印处渲染会漏掉 JSON 那条（r2 就是这么漏的，`%prog%` 直接出现在了 JSON 里）。
fn render(text: impl Into<String>) -> String {
    crate::cli::program::fill(&text.into())
}

impl CliError {
    /// 用法错误（参数不对）。
    #[must_use]
    pub fn usage(message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::User,
            code: "usage",
            message: render(message),
            hint: None,
            exit_code: None,
            detail: None,
        }
    }

    /// 用户错误，带稳定 code。
    #[must_use]
    pub fn user(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::User,
            code,
            message: render(message),
            hint: None,
            exit_code: None,
            detail: None,
        }
    }

    /// 内部错误，带稳定 code。
    #[must_use]
    pub fn internal(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::Internal,
            code,
            message: render(message),
            hint: None,
            exit_code: None,
            detail: None,
        }
    }

    /// IO 失败（读配置/读写会话文件）：按用户错误处理，路径进消息。
    #[must_use]
    pub fn io(op: &str, path: &std::path::Path, error: &std::io::Error) -> Self {
        Self::user("io", format!("{op}失败：{}（{error}）", path.display()))
    }

    /// core 的 [`PlatformError`] → CLI 错误（M662：数据根锁的接线出口）。
    ///
    /// **保留 `PlatformError::exit_code()` 给出的结构化退出码**：另一实例占着数据根时是
    /// [`unlucky_core::platform::error::EXIT_DATA_ROOT_LOCKED`]（75），脚本据此判「稍后重试」
    /// 而不是「用户错误」。文案直接取 core 的 `Display`——GUI 与 CLI 说同一句话，两份口径
    /// 不可能漂。
    ///
    /// 本进程重复获取（`reentrant`）是接线 bug：走**内部错误**（退出码 2），不许套上
    /// 「请关闭另一个实例」那句（用户去关一个不存在的实例永远关不掉）。
    #[must_use]
    pub fn platform(error: PlatformError) -> Self {
        let exit_code = error.exit_code();
        let cli = match &error {
            PlatformError::DataRootLocked {
                reentrant: true, ..
            } => Self::internal("data_root_lock_reentrant", error.to_string()),
            PlatformError::DataRootLocked {
                reentrant: false, ..
            } => Self::user("data_root_locked", error.to_string()),
            _ => Self::user("platform", error.to_string()),
        };
        match exit_code {
            Some(code) => cli.with_exit_code(code),
            None => cli,
        }
    }

    /// 覆盖进程退出码（结构化失败用；见 [`Self::exit_code`]）。
    #[must_use]
    pub fn with_exit_code(mut self, code: i32) -> Self {
        self.exit_code = Some(code);
        self
    }

    /// 补一句提示。
    #[must_use]
    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(render(hint));
        self
    }

    /// 补一段**机器可读**的细节（`--json` 里落在 `error.detail`）。
    ///
    /// 约定：`detail` 里只放脚本要分流的结构化字段（底层分类 id、可重试位、目标路径…），
    /// 人话仍在 `message` / `hint` 里——两条出口各管一件事，别把散文塞进 `detail`。
    #[must_use]
    pub fn with_detail(mut self, detail: Value) -> Self {
        self.detail = Some(Box::new(detail));
        self
    }

    /// 机器可读细节（没有则为 `None`）。
    #[must_use]
    pub fn detail(&self) -> Option<&Value> {
        self.detail.as_deref()
    }

    /// 错误大类。
    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// 稳定错误码。
    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.code
    }

    /// 人类可读说明。
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// 下一步提示。
    #[must_use]
    pub fn hint(&self) -> Option<&str> {
        self.hint.as_deref()
    }

    /// 进程退出码。
    ///
    /// 结构化失败（数据根被另一实例占用 = 75）优先于 [`ErrorKind`] 的 1/2 两档。
    #[must_use]
    pub const fn exit_code(&self) -> i32 {
        match self.exit_code {
            Some(code) => code,
            None => self.kind.exit_code(),
        }
    }

    /// `--json` 里的错误对象。
    #[must_use]
    pub fn to_json(&self) -> Value {
        let mut error = json!({
            "code": self.code,
            "kind": self.kind.as_str(),
            "message": self.message,
        });
        if let Some(hint) = &self.hint {
            error["hint"] = Value::String(hint.clone());
        }
        if let Some(detail) = &self.detail {
            error["detail"] = (**detail).clone();
        }
        json!({ "ok": false, "error": error })
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.message)
    }
}

impl std::error::Error for CliError {}
