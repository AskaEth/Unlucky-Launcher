//! 账户页 DTO：三条轨道的统一抽象 + 微软登录（设备码 / 授权码浏览器）的可见状态。
//!
//! **凭据红线**：本模块（以及整个 `crate::dto`）只有 [`AccountView`] 这种公开字段视图。
//! `core::auth` 的 `Credentials` / `MicrosoftSession` / token 永远不进 app 层——
//! host 侧在拿到账户快照的那一刻就丢掉凭据，只留「能显示什么」。
//!
//! | 文件 | 职责 |
//! |---|---|
//! | 本文件 | 账户视图与皮肤原图（全部是可上屏字段） |
//! | [`device_login`] | 微软登录（设备码 / 授权码浏览器）的**可见状态** |
//! | [`authlib`] | 第三方轨（authlib-injector）的登录请求与**可见状态** |
//! | [`redact`] | 形状脱敏：JWT / 不透明串 / `token=...` 一律抹掉（第二道脱敏器） |
//! | `tests` | 契约 round-trip + 凭据红线的入口断言 |

mod authlib;
mod device_login;
mod failure;
mod kind;
mod name;
mod redact;
#[cfg(test)]
#[path = "accounts/tests.rs"]
mod tests;

pub use authlib::{AuthlibLoginView, AuthlibRequest};
pub use device_login::{DeviceLoginPhase, DeviceLoginView};
pub use failure::{AccountNotice, AccountNoticeCode, BrowserLoginNote, LoginFailure};
pub use kind::AccountKind;
pub use name::valid_offline_name;
pub use redact::{looks_like_jwt, redact, REDACTED};

use serde::{Deserialize, Serialize};

/// 账户列表行（**只含可公开字段**）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountView {
    /// 稳定 id（`account:...`）
    pub id: String,
    /// 展示名
    pub name: String,
    /// 轨道
    pub kind: AccountKind,
    /// 档案 UUID（公开）
    pub profile_id: String,
    /// 登录名（微软轨才有）
    pub login_name: String,
    /// 创建时间展示串（`2026-10-31 20:12`）。
    ///
    /// core 的 `AccountMeta` 只有 `created_at_ms`（无 last-used），所以列表贴「添加于 {created}」，不伪造「最近使用」。
    pub created: String,
    /// 是否是当前启动使用的账户
    pub active: bool,
    /// 第三方轨的认证服务器 API 根（其余轨为空串）
    #[serde(default)]
    pub server_url: String,
    /// 皮肤原图（第三方轨才可能有；`None` = 没有/没取到，UI 退回首字母块）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<SkinImage>,
}

impl AccountView {
    /// 首字母块上的字：展示名第一个非空字符（大写化），空名字回落 `?`。
    #[must_use]
    pub fn monogram(&self) -> String {
        self.name
            .chars()
            .find(|c| !c.is_whitespace())
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".to_string())
    }

    /// 首字母块取色索引（0..6）：由 `profile_id` 稳定推导，同一个人每次同色。
    #[must_use]
    pub fn monogram_tone(&self) -> u8 {
        let mut hash: u32 = 2_166_136_261;
        for byte in self.profile_id.as_bytes() {
            hash ^= u32::from(*byte);
            hash = hash.wrapping_mul(16_777_619);
        }
        u8::try_from(hash % 6).unwrap_or(0)
    }
}

/// 一张皮肤原图。**停在「原图」这层是刻意的**：presenter 不引图片解码依赖，裁剪/缩放归 UI 层；
/// 离线轨永远没有它——没有皮肤就不给假皮肤。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkinImage {
    /// PNG 字节（Minecraft 皮肤：64×64 或旧版 64×32）
    pub png: Vec<u8>,
    /// 来源 URL（**只进取证日志，不上屏**）
    pub source: String,
}

impl SkinImage {
    /// 是否有可用字节（0 字节等同没有皮肤）。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.png.is_empty()
    }
}
