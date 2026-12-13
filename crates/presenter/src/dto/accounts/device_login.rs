//! 微软登录（设备码 / 授权码浏览器）的可见状态。

use serde::{Deserialize, Serialize};

use super::failure::{BrowserLoginNote, LoginFailure};
use super::redact::redact;

/// 微软登录阶段（UI 据此切换面板；两条流共用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceLoginPhase {
    /// 没有登录在进行
    Idle,
    /// 正在向微软申请设备码（短暂）
    Requesting,
    /// 已拿到用户码，等待用户在浏览器完成
    Waiting,
    /// 成功（账户已入库）
    Succeeded,
    /// 失败（原因在 `message`，已脱敏）
    Failed,
}

impl DeviceLoginPhase {
    /// 面板是否要显示（非 Idle 都显示）。
    pub fn visible(self) -> bool {
        !matches!(self, Self::Idle)
    }

    /// 是否还在跑（Requesting / Waiting）。
    pub fn busy(self) -> bool {
        matches!(self, Self::Requesting | Self::Waiting)
    }
}

/// 设备码登录的可见状态。
///
/// `user_code` / `verification_uri` 来自 `core::auth::microsoft::DeviceCodePrompt`（给用户看的，不是凭据）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceLoginView {
    /// 阶段
    pub phase: DeviceLoginPhase,
    /// 用户码（`ABCD-EFGH`）
    pub user_code: String,
    /// 验证地址（`https://www.microsoft.com/link`）
    pub verification_uri: String,
    /// 二维码内容（= 带码的链接）
    pub qr_link: String,
    /// 有效期（秒；0 = 未知）
    pub expires_in: u64,
    /// 状态/错误文案（**失败时是原始诊断，只进日志，不上屏**）
    pub message: String,
    /// 失败原因码（`None` = 不是失败态 / 未分类）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<LoginFailure>,
    /// 浏览器登录没走成、已回退设备码的说明码（M178；`None` = 没这回事）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser_note: Option<BrowserLoginNote>,
    /// 成功后入库的账户展示名
    pub account_name: String,
}

impl Default for DeviceLoginView {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceLoginView {
    /// 空闲态。
    pub fn new() -> Self {
        Self {
            phase: DeviceLoginPhase::Idle,
            user_code: String::new(),
            verification_uri: String::new(),
            qr_link: String::new(),
            expires_in: 0,
            message: String::new(),
            failure: None,
            browser_note: None,
            account_name: String::new(),
        }
    }

    /// 已拿到用户码（`present` 回调时刻）。
    pub fn waiting(
        user_code: &str,
        verification_uri: &str,
        expires_in: u64,
        qr_hint: &str,
    ) -> Self {
        let qr_link = if qr_hint.is_empty() {
            format!("{verification_uri}?code={user_code}")
        } else {
            qr_hint.to_string()
        };
        Self {
            phase: DeviceLoginPhase::Waiting,
            user_code: user_code.to_string(),
            verification_uri: verification_uri.to_string(),
            qr_link,
            expires_in,
            message: format!(
                "在浏览器打开 {verification_uri} 并输入用户码 {user_code}（{} 秒内有效）",
                expires_in
            ),
            failure: None,
            browser_note: None,
            account_name: String::new(),
        }
    }

    /// 授权码流：本地回调已就绪、浏览器已拉起（`present` 回调时刻）。
    ///
    /// 面板不展示用户码，改展示**可复制的授权链接**；`warning` 是「浏览器没拉起来」这类非致命提示。
    pub fn browser_waiting(
        authorization_url: &str,
        expires_in: u64,
        warning: Option<&str>,
    ) -> Self {
        let mut message = format!(
            "已在系统浏览器打开微软登录页，请完成授权（{} 秒内有效）；没弹出就把下面的链接粘到浏览器里",
            expires_in.max(1)
        );
        if let Some(warning) = warning {
            message.push_str(&format!("（{}）", redact(warning)));
        }
        Self {
            phase: DeviceLoginPhase::Waiting,
            user_code: String::new(),
            verification_uri: authorization_url.to_string(),
            qr_link: authorization_url.to_string(),
            expires_in,
            message,
            failure: None,
            browser_note: None,
            account_name: String::new(),
        }
    }

    /// 附一条回退说明码（M178）。与 `message`（原文只进日志）分开：页面只拿码去查 i18n。
    #[must_use]
    pub fn with_browser_note(mut self, note: BrowserLoginNote) -> Self {
        self.browser_note = Some(note);
        self
    }

    /// 失败态（文案在入口就脱敏：错误原文里可能带着服务端回显的 token）。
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
    pub fn succeeded(account_name: impl Into<String>) -> Self {
        let account_name = account_name.into();
        Self {
            phase: DeviceLoginPhase::Succeeded,
            message: format!("已登录：{account_name}"),
            failure: None,
            account_name,
            ..Self::new()
        }
    }
}
