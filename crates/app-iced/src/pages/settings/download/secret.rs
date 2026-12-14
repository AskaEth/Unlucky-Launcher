//! CurseForge API Key 的**页面侧保管**（M735）：类型 / 落盘 / 清除。
//!
//! ## 为什么写盘不走 `AppCommand::SetSetting`
//!
//! `AppCommand` 是可序列化的 DTO（`dto/events.rs`）：明文一旦进去，就等于进了「命令通道」——
//! 事件日志、调试转储、mock 后端的事件回放都能看到它。所以这一行与助手页的 `ai.api_key`
//! （`pages/settings/ai/store.rs`）、MCP 令牌（`pages/settings/mcp/token.rs`）走同一条路：
//! 直接过 `core::setting` 的 `SettingStore`（schema 校验 + 原子写照旧），只是不经那条可序列化的路。
//!
//! ## 为什么值不进快照
//!
//! presenter 那一行只交**有没有值**（`SettingRowView::flag`）。值一旦进 `SettingRowView`，
//! 就等于进了 `CoreEvent::SettingsChanged` → JSONL / 日志。界面上的掩码来自输入框的 `secure`
//! 与占位圆点，不来自任何回传的值——「随时揭示已存的 Key」这条路在数据形状上就不存在。
//!
//! ## 清除 = 写空串
//!
//! schema 对 `Text` 键不接受 `null`（`ValueKind::check`），而「空串 / 空白 = 没配」正是
//! `core::addon::curseforge::auth::resolve_key` 的既有判据（`ApiKey::new`）。所以清除写 `""`，
//! CurseForge 源随后如实报「缺 Key」，而不是报失败。
//!
//! ## 抓得住 / 抓不住
//!
//! - **抓得住**：写盘绕过 schema（`store.set` 被换成手拼 JSON）、明文进了 `AppCommand`（app 层用例
//!   看命令账本）、`Debug` 打出明文（[`Secret`] 手写掩码）。
//! - **抓不住**：有人拿 [`Secret::expose`] 去拼日志（那要人读 diff）。

use std::path::Path;

use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::keys::online::CURSEFORGE_API_KEY;
use unlucky_core::setting::store::{SaveOutcome, SettingStore};

use crate::pages::settings::ai::keys::SettingFailure;
use crate::pages::settings::ai::store::skip_code;

/// 本行的 schema 键（与 presenter / CLI 用的是同一个常量，不另写一份字符串）。
pub(crate) const KEY: &str = CURSEFORGE_API_KEY;

/// 掩码占位（已配置时输入框为空，占位就是这一串圆点）。
pub(crate) const MASK: &str = "••••••••••••";

/// 用户刚输入、还没落盘的 Key：`Debug` 掩码，只有 [`Secret::expose`] 拿到明文。
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct Secret(String);

impl Secret {
    /// 从输入框的整段文本构造。
    pub(crate) fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// 明文：**只给落盘用**。不要拿它拼任何日志 / 诊断 / 错误文本。
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.0.is_empty() {
            f.write_str("Secret(空)")
        } else {
            f.write_str("Secret(***)")
        }
    }
}

/// 把 Key 写进 `<数据根>/config/launcher.json`（现读现写，与 `ull config set` 同一个文件）。
///
/// `value` 会 `trim`（`resolve_key` 那一侧也是这么认的）；空串 = **清除**（理由见模块头）。
///
/// # Errors
/// schema 拒绝（超长 / 类型）或写盘失败时返回 [`SettingFailure`]：core 的 `SettingError`
/// 原样装成「码 / 原文 / args」，界面按语言现求，英文界面不漏中文。
///
/// `Skipped`（只读 / 不可信文件 / 没有脏键）也算失败——「什么都没写」在界面上不许是「已保存」。
pub(crate) fn write(path: &Path, value: &str) -> Result<(), SettingFailure> {
    let mut store = SettingStore::load(path, launcher_schema());
    store
        .set(KEY, value.trim().to_string().into())
        .map_err(|error| SettingFailure::from(&error))?;
    match store.save() {
        Ok(SaveOutcome::Saved(_)) => Ok(()),
        Ok(SaveOutcome::Skipped(reason)) => Err(SettingFailure::skipped(skip_code(reason))),
        Err(error) => Err(SettingFailure::from(&error)),
    }
}
