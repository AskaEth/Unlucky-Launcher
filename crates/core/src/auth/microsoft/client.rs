//! [`MicrosoftAuth`] 的客户端实现：构造、device-code / 授权码登录、刷新与本地新鲜度判定。
//!
//! 从 `microsoft/mod.rs` 拆出只为守 400 行硬线；方法仍是 `MicrosoftAuth` 的固有方法，
//! 外部路径 `auth::microsoft::MicrosoftAuth::*` 不变。

use reqwest::Client;

use super::{
    authcode, chain, flow, now_ms, resolve_client_id, AuthCodePolicy, AuthCodePrompt,
    DeviceCodePrompt, MicrosoftAuth, MicrosoftEndpoints, MicrosoftSession, PollPolicy,
    RefreshDecision, RefreshReason, MISSING_CLIENT_ID_MESSAGE,
};
use crate::auth::error::{AuthError, AuthResult};
use crate::auth::journal::{AuthFailureEvent, AuthJournal};
use crate::download::config::EngineConfig;
use crate::download::http::build_client;

impl MicrosoftAuth {
    /// 按显式 client id 构造（HTTP 基座复用 `core::download` 的客户端构造）。
    ///
    /// # Errors
    ///
    /// HTTP 客户端建不起来时返回 [`AuthError::Network`]。
    pub fn new(client_id: impl Into<String>) -> AuthResult<Self> {
        let client = build_client(&EngineConfig::default())
            .map_err(|error| AuthError::network("http-client", error.to_string()))?;
        Ok(Self {
            client,
            client_id: client_id.into(),
            endpoints: MicrosoftEndpoints::consumers(),
            poll: PollPolicy::default(),
            authcode: AuthCodePolicy::default(),
            browser_first: false,
            journal: None,
        })
    }

    /// 从环境/构建期取 client id（CLI 与 GUI 的默认入口）。
    ///
    /// 与 [`Self::new`] 的唯一差别：这条**生产入口**默认挂上便携数据根的失败日志
    /// （`.ULL/logs/auth.jsonl`，见 [`AuthJournal::portable_default`]），
    /// 交互式命令失败时 403 的状态码/正文摘要不会再随终端滚走。
    ///
    /// # Errors
    ///
    /// 两处都没配时返回 [`AuthError::Unsupported`]，文案是
    /// [`MISSING_CLIENT_ID_MESSAGE`]（「未配置」+ 怎么配）。这条路径**零网络**：
    /// id 判定在网络之前，判断失败就地早退，连 HTTP 客户端都不建。
    pub fn from_env() -> AuthResult<Self> {
        let Some((client_id, _source)) = resolve_client_id() else {
            return Err(AuthError::Unsupported(
                MISSING_CLIENT_ID_MESSAGE.to_string(),
            ));
        };
        let mut auth = Self::new(client_id)?;
        auth.journal = AuthJournal::portable_default();
        Ok(auth)
    }

    /// 换失败日志落点（`None` = 不落盘；CI/单测用）。
    #[must_use]
    pub fn with_journal(mut self, journal: Option<AuthJournal>) -> Self {
        self.journal = journal;
        self
    }

    /// 关掉失败日志。
    #[must_use]
    pub fn without_journal(mut self) -> Self {
        self.journal = None;
        self
    }

    /// 失败日志落点（测试断言/宿主展示用）。
    #[must_use]
    pub fn journal(&self) -> Option<&AuthJournal> {
        self.journal.as_ref()
    }

    /// 换 HTTP 客户端（测试注入 / 复用宿主连接池）。
    #[must_use]
    pub fn with_client(mut self, client: Client) -> Self {
        self.client = client;
        self
    }

    /// 换端点表（测试整表指向 mock 服务器）。
    #[must_use]
    pub fn with_endpoints(mut self, endpoints: MicrosoftEndpoints) -> Self {
        self.endpoints = endpoints;
        self
    }

    /// 换轮询策略（测试用小间隔）。
    #[must_use]
    pub fn with_poll_policy(mut self, poll: PollPolicy) -> Self {
        self.poll = poll;
        self
    }

    /// 换授权码流参数（回调超时 / 固定端口 / 绑定重试 / 固定 state；测试与 CLI 用）。
    #[must_use]
    pub fn with_authcode_policy(mut self, policy: AuthCodePolicy) -> Self {
        self.authcode = policy;
        self
    }

    /// 「浏览器优先」（M178）：授权码流只是**可选加速路**，默认不走。
    ///
    /// 只有宿主确认用户显式要求时才置位（GUI 的「用浏览器登录」按钮）。置位后仍然先做
    /// 回环注册预检（[`preflight`](super::preflight)）：没登记就**不绑端口、不弹浏览器**，直接设备码。
    #[must_use]
    pub fn with_browser_first(mut self, enabled: bool) -> Self {
        self.browser_first = enabled;
        self
    }

    /// 是否允许尝试浏览器（授权码）流。
    #[must_use]
    pub fn browser_first(&self) -> bool {
        self.browser_first
    }

    /// 当前端点表。
    #[must_use]
    pub fn endpoints(&self) -> &MicrosoftEndpoints {
        &self.endpoints
    }

    /// device-code 登录全流程。
    ///
    /// `present` 在拿到用户码后**立刻**被调用（CLI 打到 stderr、GUI 弹框/二维码），
    /// 然后才开始轮询——用户有整整 `expires_in` 的时间去另一台设备上输码。
    ///
    /// 失败时除返回错误外，还会往失败日志（若配了）追加一条结构化记录。
    ///
    /// # Errors
    ///
    /// 网络/超时/取消/被拒/无拥有权/无档案，见 [`AuthError`]。
    pub async fn device_code_login<F>(&self, mut present: F) -> AuthResult<MicrosoftSession>
    where
        F: FnMut(&DeviceCodePrompt),
    {
        let result = self.login_and_chain(&mut present).await;
        if let Err(error) = &result {
            self.record_failure("device_code_login", error);
        }
        result
    }

    /// 登录主体（`device_code_login` 的失败日志由外层统一记）。
    async fn login_and_chain(
        &self,
        present: &mut impl FnMut(&DeviceCodePrompt),
    ) -> AuthResult<MicrosoftSession> {
        let grant =
            flow::request_device_code(&self.client, &self.endpoints, &self.client_id).await?;
        present(&grant.prompt);
        let tokens = flow::poll_device_token(
            &self.client,
            &self.endpoints,
            &self.client_id,
            &grant,
            self.poll,
        )
        .await?;
        chain::complete_chain(&self.client, &self.endpoints, tokens, now_ms()).await
    }

    /// 授权码流登录（浏览器 + 本地回调，`research/08` §3 方案 A，GUI 的默认入口）。
    ///
    /// `present` 在端口绑定之后、等待回调之前被调用：宿主在这一刻拉起系统默认浏览器
    /// （core 不做 UI，也不假设有 GUI——CLI 可以只把 URL 打到 stderr）。
    /// 失败时与 [`Self::device_code_login`] 一样往失败日志追加一条结构化记录（M38）。
    ///
    /// # Errors
    ///
    /// 端口绑不上/网络失败、等回调超时、用户在授权页取消、OAuth 拒绝，以及整链的
    /// [`AuthError`]（含白名单未批时 `login_with_xbox` 的 403 诊断）。
    pub async fn authcode_login<F>(&self, present: F) -> AuthResult<MicrosoftSession>
    where
        F: FnOnce(&AuthCodePrompt),
    {
        let result = authcode::login(
            &self.client,
            &self.endpoints,
            &self.client_id,
            self.authcode.clone(),
            present,
        )
        .await;
        if let Err(error) = &result {
            self.record_failure("authcode_login", error);
        }
        result
    }

    /// 刷新：Live refresh → 整链重跑（**原样覆盖 refresh_token**）。
    ///
    /// # Errors
    ///
    /// 凭据被撤销时返回 [`AuthError::CredentialExpired`]（唯一该重新交互的信号）。
    pub async fn refresh(&self, session: &MicrosoftSession) -> AuthResult<MicrosoftSession> {
        let result = self.refresh_and_chain(session).await;
        if let Err(error) = &result {
            self.record_failure("refresh", error);
        }
        result
    }

    /// 刷新主体（失败日志由外层统一记）。
    async fn refresh_and_chain(&self, session: &MicrosoftSession) -> AuthResult<MicrosoftSession> {
        let tokens = flow::refresh_tokens(
            &self.client,
            &self.endpoints,
            &self.client_id,
            &session.refresh_token,
        )
        .await?;
        let refreshed =
            chain::complete_chain(&self.client, &self.endpoints, tokens, now_ms()).await?;
        if !session.same_profile(&refreshed) {
            // 防「刷出来是另一个账号」（承 HMCL WrongAccountException）。
            return Err(AuthError::Malformed(format!(
                "刷新后档案变了（{} → {}）",
                session.profile_id, refreshed.profile_id
            )));
        }
        Ok(refreshed)
    }

    /// 尽力而为地记一条失败事件（写日志失败绝不影响登录本身的结论）。
    pub(super) fn record_failure(&self, scope: &str, error: &AuthError) {
        if let Some(journal) = &self.journal {
            let _ = journal.record(&AuthFailureEvent::of(scope, error));
        }
    }

    /// 网络侧校验：`GET /minecraft/profile` 是否还认这个 token。
    ///
    /// 404 的二义在这里**不吞**：档案被删是真实错误，不该被当成「token 失效」静默刷新
    /// （`analyse/04` §11 观察项 3 那个隐式约定，我们写明）。
    ///
    /// # Errors
    ///
    /// 网络失败、无拥有权、无档案等。
    pub async fn validate(&self, session: &MicrosoftSession) -> AuthResult<bool> {
        if session.is_expired(now_ms()) {
            return Ok(false);
        }
        match chain::fetch_profile(&self.client, &self.endpoints, &session.access_token).await {
            Ok(_) => Ok(true),
            // 「档案被删 / 没买游戏」是真实错误，穿透上抛（别静默当成 token 失效去刷新）。
            Err(error @ AuthError::Denied { .. }) => {
                let fatal = matches!(
                    &error,
                    AuthError::Denied { code, .. } if code == "no_profile" || code == "no_license"
                );
                if fatal {
                    Err(error)
                } else {
                    Ok(false)
                }
            }
            // 链上非 2xx：拦截页（HTML/纯文本）说明网络有问题，别伪装成「token 失效」；
            // 服务端的 JSON 拒绝 / 空体仍按「token 不被接受」处理（与 M31 语义一致）。
            Err(error @ AuthError::Response(_)) => {
                let interception = matches!(
                    &error,
                    AuthError::Response(detail) if detail.is_interception()
                );
                if interception {
                    Err(error)
                } else {
                    Ok(false)
                }
            }
            Err(other) => Err(other),
        }
    }

    /// 需要就刷新（本地判定，不打网络），返回 `(会话, 是否刷新过)`。
    ///
    /// 这是 GUI/CLI 的「静默续期」入口：`Reuse` 时零网络，`Refresh` 时整链重跑。
    ///
    /// # Errors
    ///
    /// 刷新失败时原样上抛（含 [`AuthError::CredentialExpired`]）。
    pub async fn ensure_fresh(
        &self,
        session: &MicrosoftSession,
    ) -> AuthResult<(MicrosoftSession, Option<RefreshReason>)> {
        match session.refresh_decision(now_ms()) {
            RefreshDecision::Reuse => Ok((session.clone(), None)),
            RefreshDecision::Refresh(reason) => {
                let refreshed = self.refresh(session).await?;
                Ok((refreshed, Some(reason)))
            }
        }
    }
}
