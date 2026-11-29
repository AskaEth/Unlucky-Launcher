//! 「代理地址用不了」的**结构化**结论：稳定码 + 目录参数（M480）。
//!
//! ## 为什么要它
//!
//! M480 之前这一族只有一条通道：`ProxySetting::problem() -> Option<String>`，里面是**拼好的中文句子**
//! （`crates/core/src/download/proxy.rs` 的 `代理地址用不了（{shown}）：{why}`）。CLI 打 stderr 用它没
//! 问题（`ull` 不本地化），但 GUI 的设置页也照画 ⇒ 英文界面上那一行是整句中文——用户亲自截图指出的
//! **最后一处残留中文**。
//!
//! 正解不是「UI 侧把中文串拆开/映射」（那会把中文变成隐式契约：core 改一个字，UI 的映射表就静默失效），
//! 而是 core 交出**码 + args**，句子在中英目录里（`crates/i18n/src/catalog/settings/download.rs`）。
//! 新 API 是**加法**：[`ProxyProblem`] 与 [`super::ProxySetting::problem_detail`] 都是新面孔，
//! `problem()` 一个字节都没动（prose 通道留着，CLI 与老调用方靠它）。
//!
//! ## 一个码 = 一句**完整**的原因（不是三类）
//!
//! M480 任务书说的是「三个拼句点（`proxy.rs` 的 `:232` / `:241` / `:292`）各一个码」。落法是**七个**
//! validate 分支各一个码 + reqwest 残余一个码——因为 `:232` 那个模板的 `{why}` 里装的正是 validate
//! 现拼的中文原因：只给它一个 `unusable` 码，`{why}` 就只能以中文散文的身份过边界（CJK 漏进英文界面，
//! 而这正是要治的病）。
//!
//! 于是**每个码自己就是一句能读的原因**，模板里没有「再嵌一句」的层级：
//!
//! | 码 | 什么时候 | 参数 |
//! |---|---|---|
//! | [`ProxyProblem::CODE_ADDRESS_EMPTY`] | 地址是空白 | `{raw}` |
//! | [`ProxyProblem::CODE_SCHEME_UNSUPPORTED`] | scheme 不是 http/https（`socks5://` 等） | `{raw}` |
//! | [`ProxyProblem::CODE_IPV6_UNCLOSED`] | `[::1` 少了 `]` | `{raw}` |
//! | [`ProxyProblem::CODE_HOST_MISSING`] | `http://:7890` / `http://` | `{raw}` |
//! | [`ProxyProblem::CODE_PORT_EMPTY`] | `http://127.0.0.1:` | `{raw}` |
//! | [`ProxyProblem::CODE_PORT_ZERO`] | 端口写成 0 | `{raw}` |
//! | [`ProxyProblem::CODE_PORT_NOT_NUMBER`] | 端口越界/不是数字（`99999`） | `{raw}` |
//! | [`ProxyProblem::CODE_REJECTED`] | validate 放行、reqwest 不认（userinfo 里有非法字符） | `{raw}` |
//!
//! ## 参数只有 `{raw}`，这是**故意的**
//!
//! `{raw}` = 用户写的那串地址（**脱敏后**，见 `redact_proxy_url`）——它本身就把端口、scheme、userinfo
//! 都摊在句子里，所以「端口是哪个」不需要第二个参数。第二个参数要走 presenter 的
//! `SettingRowView::ARG_NAMES` 那张共享白名单，而它不在 M480 的 scope 里（见报告「没验的部分」）：
//! 硬塞一个白名单外的名字会让 presenter 侧那条用例红。所以这一版**只用 `raw`**，
//! 「端口 N 越界」里的那个 N 在句子中以地址的形式出现，语义不缺。
//!
//! ## 码是**契约**
//!
//! 改一个字符串 = 改一条契约：UI 侧的接线表（`app-iced/src/pages/settings/download/keys.rs`）按这些
//! 码找模板，认不出 ⇒ 那一格**画空**（契约 (a)，`§L10N-E`）。与 `dto::SettingRowView::CODE_*` 同一族：
//! 它们是**字符串**而不是 `unlucky_i18n::Key`，因为 `i18n` 零依赖、`Key` 过不了事件边界。

use super::redact_proxy_url;

/// 一句「这个 manual 代理用不了」的**结构化**结论（M480 加法 API）。
///
/// `why` 是 prose 通道的那半句中文（`problem()` / `DownloadError::message` 用），**目录不读它**：
/// GUI 侧读的是 [`Self::code`] + [`Self::args`]。两者由同一个构造点写下，于是「prose 说的」与
/// 「英文界面说的」是同一件事的两种说法，而不是两处各说一句话。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProxyProblem {
    /// 稳定码（见本模块头那张表）
    code: &'static str,
    /// 目录模板参数（今天只有 `raw` = 脱敏后的地址）
    args: Vec<(&'static str, String)>,
    /// 中文原因（prose 通道；`{shown}` 之后那半句）
    why: String,
}

impl ProxyProblem {
    /// 地址是空白（`manual` 档要填 `http://host:port`）。
    pub const CODE_ADDRESS_EMPTY: &'static str = "download.proxy.problem.address_empty";
    /// scheme 不是 http / https（本构建不支持 `socks5://` 之类）。
    pub const CODE_SCHEME_UNSUPPORTED: &'static str = "download.proxy.problem.scheme_unsupported";
    /// IPv6 字面量的方括号没闭合（`http://[::1:8080`）。
    pub const CODE_IPV6_UNCLOSED: &'static str = "download.proxy.problem.ipv6_unclosed";
    /// 缺少主机名（`http://:7890` / `http://`）。
    pub const CODE_HOST_MISSING: &'static str = "download.proxy.problem.host_missing";
    /// 端口是空的（`http://127.0.0.1:`）。
    pub const CODE_PORT_EMPTY: &'static str = "download.proxy.problem.port_empty";
    /// 端口写成 0。
    pub const CODE_PORT_ZERO: &'static str = "download.proxy.problem.port_zero";
    /// 端口不是 1–65535 之间的数字（`99999` / `8o80`）。
    pub const CODE_PORT_NOT_NUMBER: &'static str = "download.proxy.problem.port_not_number";
    /// `validate` 放行、reqwest 不认（userinfo 里有非法字符这类）。
    pub const CODE_REJECTED: &'static str = "download.proxy.problem.rejected";

    /// 建一条：`url` 会被 [`super::redact_proxy_url`] 脱敏后进 `{raw}`，`why` 只进 prose 通道。
    pub(super) fn new(code: &'static str, url: &str, why: String) -> Self {
        Self {
            code,
            args: vec![("raw", redact_proxy_url(url))],
            why,
        }
    }

    /// 稳定码（UI 侧接线表按它找模板）。
    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.code
    }

    /// 目录参数：`(占位符名, 上屏文本)`。名字与中英模板里的 `{名字}` 逐字相同，
    /// presenter **原样透传**（不改名、不拼句子）。
    pub fn args(&self) -> impl Iterator<Item = (&'static str, &str)> + '_ {
        self.args
            .iter()
            .map(|(name, value)| (*name, value.as_str()))
    }

    /// 一个参数；不认识的名字给 `None`。
    #[must_use]
    pub fn arg(&self, name: &str) -> Option<&str> {
        self.args
            .iter()
            .find(|(held, _)| *held == name)
            .map(|(_, value)| value.as_str())
    }

    /// prose 通道那一整句（中文）：`代理地址用不了（{shown}）：{why}`。
    ///
    /// 这一句与 M480 之前 `problem()` 的返回值**逐字节相同**（`proxy/tests.rs` 有一条逐字断言的用例
    /// 钉着它）——CLI 中文友好，那条通道不随本轮改口径。
    #[must_use]
    pub fn prose(&self) -> String {
        format!(
            "代理地址用不了（{}）：{}",
            self.arg("raw").unwrap_or_default(),
            self.why
        )
    }
}
