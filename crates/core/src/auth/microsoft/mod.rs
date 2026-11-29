//! 微软轨：device-code 与授权码（浏览器）两条登录流 + 会话/刷新语义
//! （`PlanDoc/07-accounts.md` §1、`analyse/04` §4–§5、`research/08` §3）。
//!
//! - [`client_id`]：Azure 公共客户端 id 的**配置状态**（来源 / 配没配 / 启动日志那一行，零网络）；
//! - [`session`]：`MicrosoftSession`（凭据载荷）与**刷新判定**（纯函数，可脱离网络单测）；
//! - [`endpoints`] + [`flow`]：端点表与 device-code 发起 / 轮询 / refresh（OAuth 层）；
//! - [`authcode`] + [`callback`] + [`preflight`] + [`login`]：授权码流（授权 URL + 本地回调 +
//!   回环注册预检 + 回退设备码的编排）；
//! - [`chain`]：XBL → XSTS → login_with_xbox → entitlements → profile（Xbox/MC 层）。
//!
//! 两条流只差「怎么拿到 MS access_token」：拿到之后都进同一个 `chain::complete_chain`，
//! 落盘/刷新也共用 [`MicrosoftSession`]，所以 GUI 账户页的两颗按钮不会长出两套凭据语义。
//! # 默认走哪条（M178）
//!
//! **设备码是默认**，授权码是可选加速路：授权码流要求应用注册里登记回环重定向 URI
//! （`http://localhost/auth`，端口由微软忽略），而本项目的注册当初只为 device-code 而建。
//! 没登记时授权端点当场拒掉且**不**把浏览器送回本地回调，用户只看到
//! `invalid_request ... 'redirect_uri' is not valid` 那张 AAD 原始错误页。所以：
//!
//! | 入口 | 走什么 |
//! |---|---|
//! | [`MicrosoftAuth::device_code_login`] | 设备码，**一个监听口都不开** |
//! | [`MicrosoftAuth::browser_then_device_login`] | 先预检回环注册：没登记就直接设备码；登记了走授权码，失败回退设备码 |
//! | [`MicrosoftAuth::authcode_login`] | 强制授权码（测试/排障用，不做预检） |
//!
//! # client id 从哪来
//!
//! 两条流都必须带一个**已在 Azure 注册的公共客户端 id**（租户必须是 `consumers`）。
//! 授权码流额外要求注册里登记过回环重定向 URI（`http://localhost/auth`，端口不参与匹配；
//! 见 [`login`] 引的微软官方原文）。id 与 HMCL 同款模型：二进制里不硬编码，
//! 改由 `ULL_MSA_CLIENT_ID`（运行期）或构建期 `option_env!` 提供。没有配时
//! [`MicrosoftAuth::from_env`] 返回 [`AuthError::Unsupported`](crate::auth::error::AuthError::Unsupported)，文案是
//! [`client_id::MISSING_CLIENT_ID_MESSAGE`]（「未配置」+ 怎么配，见 [`client_id`]）——
//! 这比编一个假 id 让用户看到 `invalid_client` 诚实。
//!
//! 措辞纪律（M117）：id 缺失是**没配置**不是「本期未支持」，判定与启动日志都在 [`client_id`]。

pub mod authcode;
pub mod callback;
pub mod chain;
pub mod client_id;
pub mod endpoints;
pub mod flow;
pub mod login;
pub mod preflight;

pub mod session;

pub use authcode::{AuthCodePolicy, AuthCodePrompt, RedirectUri};
pub use callback::CallbackServer;
// 回环重定向 URI 的注册预检（M178）：`RedirectRegistration` 是宿主排障时唯一要看的结论。
pub use preflight::{RedirectRegistration, PROBE_PORT};
// client id 的判定与启动日志行留一层 re-export：调用方（CLI / GUI / 启动日志）只认
// `auth::microsoft::*` 这一条路径，不必知道它是单独一块（M117）。
pub use client_id::{
    client_id_status, resolve_client_id, ClientIdSource, ClientIdStatus, CLIENT_ID_BUILD,
    CLIENT_ID_ENV, MISSING_CLIENT_ID_MESSAGE,
};
pub use endpoints::MicrosoftEndpoints;
pub use flow::{DeviceCodePrompt, PollPolicy};
pub use login::{BrowserFallback, BrowserFallbackReason, LoginOutcome};
pub use session::{MicrosoftSession, RefreshDecision, RefreshReason, USER_TYPE_MSA};

mod client;

use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::Client;

use crate::auth::journal::AuthJournal;

/// 微软账户登录/刷新。
#[derive(Debug, Clone)]
pub struct MicrosoftAuth {
    client: Client,
    client_id: String,
    endpoints: MicrosoftEndpoints,
    poll: PollPolicy,
    authcode: AuthCodePolicy,
    browser_first: bool,
    journal: Option<AuthJournal>,
}

/// 当前 Unix 毫秒。
#[must_use]
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::{now_ms, MicrosoftAuth};

    #[test]
    fn explicit_client_id_builds() {
        let auth = MicrosoftAuth::new("0000-test-client").expect("构造");
        assert!(auth
            .endpoints()
            .profile
            .contains("api.minecraftservices.com"));
        // 默认**不是**浏览器优先（M178：设备码才是默认路）。
        assert!(!auth.browser_first());
    }

    #[test]
    fn now_ms_is_sane() {
        // 2020-01-01 之后、2100 之前（防止本地时钟/单位抄错）。
        let now = now_ms();
        assert!(now > 1_577_836_800_000 && now < 4_102_444_800_000);
    }
}
