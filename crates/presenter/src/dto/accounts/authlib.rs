//! 第三方轨（authlib-injector）的登录请求与可见状态。

use serde::{Deserialize, Serialize};

use super::device_login::DeviceLoginPhase;
use super::failure::LoginFailure;
use super::redact::{redact, REDACTED};

/// 第三方轨（authlib-injector）登录请求。
///
/// **凭据红线**：`password` 只是「这一次输入的请求值」，host 取走即弃——不入账户库、不进日志、
/// 不进任何回程 DTO。所以本类型只有一个方向（UI → host），回程只有 [`AuthlibLoginView`]。
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthlibRequest {
    /// 认证服务器地址（用户原样输入；host 侧 `normalize_api_root` 规范化）
    pub server: String,
    /// 登录名（邮箱或用户名）
    pub login: String,
    /// 密码（只在本调用栈里出现）
    pub password: String,
}

/// **手写 `Debug`**：任何 `{:?}`（日志/panic 消息/测试失败输出）都不得带出明文密码。
impl std::fmt::Debug for AuthlibRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthlibRequest")
            .field("server", &redact(&self.server))
            .field("login", &redact(&self.login))
            .field("password", &REDACTED)
            .finish()
    }
}

impl AuthlibRequest {
    /// 构造。
    pub fn new(
        server: impl Into<String>,
        login: impl Into<String>,
        password: impl Into<String>,
    ) -> Self {
        Self {
            server: server.into(),
            login: login.into(),
            password: password.into(),
        }
    }

    /// 可打印形态（日志/诊断/错误路径用）：**密码恒被抹掉**。
    #[must_use]
    pub fn redacted(&self) -> String {
        format!(
            "server={} login={} password={REDACTED}",
            redact(&self.server),
            redact(&self.login)
        )
    }
}

/// 第三方轨登录的可见状态（阶段复用 [`DeviceLoginPhase`]：「申请 → 等待 → 成/败」）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthlibLoginView {
    /// 阶段
    pub phase: DeviceLoginPhase,
    /// 认证服务器地址（规范化后的 API 根）
    pub server: String,
    /// 服务发现里的服务器名（校验通过后才有；空 = 没校验）
    pub server_name: String,
    /// 状态/错误文案（**失败时是原始诊断，只进日志，不上屏**）
    pub message: String,
    /// 失败原因码（`None` = 不是失败态 / 未分类）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<LoginFailure>,
    /// 成功后入库的账户展示名
    pub account_name: String,
}

impl Default for AuthlibLoginView {
    fn default() -> Self {
        Self::new()
    }
}

impl AuthlibLoginView {
    /// 空闲态。
    pub fn new() -> Self {
        Self {
            phase: DeviceLoginPhase::Idle,
            server: String::new(),
            server_name: String::new(),
            message: String::new(),
            failure: None,
            account_name: String::new(),
        }
    }

    /// 进行中（校验服务器地址 / 换 token）。
    pub fn running(server: &str, message: &str) -> Self {
        Self {
            phase: DeviceLoginPhase::Requesting,
            server: server.to_string(),
            server_name: String::new(),
            message: redact(message),
            failure: None,
            account_name: String::new(),
        }
    }

    /// 地址校验通过（服务发现拿到了服务器名）。
    pub fn reachable(server: &str, server_name: &str) -> Self {
        Self {
            phase: DeviceLoginPhase::Waiting,
            server: server.to_string(),
            server_name: redact(server_name),
            message: format!("服务器可用：{}", server_name.trim()),
            failure: None,
            account_name: String::new(),
        }
    }

    /// 失败态（文案在入口就脱敏）。
    pub fn failed(message: impl Into<String>) -> Self {
        Self::failed_as(LoginFailure::Other, message)
    }

    /// 带**原因码**的失败态（页面据码出 i18n；原文只进日志）。
    pub fn failed_as(failure: LoginFailure, message: impl Into<String>) -> Self {
        Self {
            phase: DeviceLoginPhase::Failed,
            message: redact(&message.into()),
            failure: Some(failure),
            ..Self::new()
        }
    }

    /// 成功态。
    pub fn succeeded(server_name: &str, account_name: impl Into<String>) -> Self {
        let account_name = account_name.into();
        Self {
            phase: DeviceLoginPhase::Succeeded,
            server_name: server_name.to_string(),
            message: format!("已登录：{account_name}"),
            account_name,
            ..Self::new()
        }
    }
}
