//! 令牌的**生成 / 落盘 / 一次性保管**（M483）。
//!
//! ## 为什么这三件事都在页面侧，而不是 presenter
//!
//! MCP 的令牌是 `Authorization: Bearer <token>` 的凭据（`crates/agent/src/mcp/serve.rs`），
//! 所以它有一条比普通设置键更硬的规矩：**明文只允许活在设置页的内存里**。
//!
//! - presenter 只读它的**字符数**（`host/settings/mcp.rs` 的 `key_chars`；「只发字符数」这条先例原在
//!   已删的 `ai.rs`，现在只剩这一家）。值一旦进 `SettingRowView`，就等于进了
//!   `CoreEvent::SettingsChanged` → JSONL / 日志
//!   ——那正是「不提供随时揭示」的理由（详见 presenter 那段文件头）。
//! - 写盘**不走** `AppCommand::SetSetting`：那是可序列化的 DTO（`dto/events.rs` 的
//!   `derive(Serialize, Deserialize)`），明文进它等于进了「命令通道」（事件日志、调试转储、mock
//!   后端的事件回放）。所以这里直接过 `core::setting` 的 `SettingStore`：schema 校验 + 原子写照旧，
//!   只是不经那条可序列化的路。与 `pages/settings/ai/store.rs` 的 `ai.api_key` 完全同一条处置。
//!
//! ## 随机源
//!
//! `getrandom`（OS 的 CSPRNG：Windows 走 `ProcessPrng`、Linux 走 `getrandom(2)`），32 字节 → 64 位
//! 小写十六进制。**不自己搓熵**：`RandomState` / 时间戳 / 进程号这类「够随机」的拼装没有强度论证，
//! 而这条令牌守的是一个真实 HTTP 端点。依赖版本与 feature 的口径在根 `Cargo.toml`（那里写明为什么
//! 钉 `Cargo.lock` 里已有的 0.3.4、为什么不是 `rand`）。
//!
//! ## 「只这一次」
//!
//! [`Secret`] 是**页面内存里那份一次性明文**：`Debug` 掩码（`State` → `Groups` → `App` 一路都
//! `derive(Debug)`，不掩码就会被某次 `{:?}` 打进日志/断言输出），只有 [`Secret::expose`] 拿得到值。
//! 它的寿命由 `mcp::State::clear_one_time` 决定：用户切走本组就丢（钩子在
//! `app/update/appearance.rs`），回来只看到掩码。
//!
//! ## 失败的那两种（M485：交结构体，不交字符串）
//!
//! [`generate`] 的熵失败与 [`write()`] 的写盘失败都交 [`SettingFailure`]：前者是「不是码的一整句话」，
//! 后者是 core 的码 + 原文 + args。面板（`mcp/once.rs`）按语言现求，与助手页的保存回执同一条通道。

use std::path::Path;

use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::store::{SaveOutcome, SettingStore};

use crate::pages::settings::ai::keys::SettingFailure;
use crate::pages::settings::ai::store::skip_code;

/// 令牌的 schema 键。
///
/// core 那边是 `SettingSpec::text("agent.mcp.token", "", 256, AiPolicy::locked(), …)`：
/// `locked` 只说「AI 写不了」，设置页写得进去；上限 256 字符，本文件产出的 64 位放得下。
pub(crate) const KEY: &str = "agent.mcp.token";

/// 令牌的字节数（32 字节 = 256 位熵，十六进制后 64 个字符）。
const BYTES: usize = 32;

/// 用户刚拿到的那一份令牌明文：`Debug` 掩码，只有 [`Secret::expose`] 能拿到明文。
///
/// 与 `pages/settings/ai/state.rs` 的 `Secret` 同形（那一个守的是 API 密钥草稿）：不 derive `Debug`，
/// 手写一个只印 `***` 的实现。
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct Secret(String);

impl Secret {
    /// 从已有的字符串构造（粘贴进来的令牌也走这条路）。
    pub(crate) fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// 明文：**只给上屏与落盘用**。不要拿它拼任何日志 / 诊断 / 错误文本。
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

/// 生成一份新令牌：OS 熵 32 字节 → 小写十六进制。
///
/// # Errors
/// `getrandom` 拿不到 OS 熵时返回一整句话（那一档在真机上几乎只会出现在内核/沙箱异常时）：
/// 它不是稳定码，走 [`SettingFailure::prose`] 原样上屏。
pub(crate) fn generate() -> Result<Secret, SettingFailure> {
    let mut bytes = [0u8; BYTES];
    getrandom::fill(&mut bytes)
        .map_err(|error| SettingFailure::prose(format!("取系统熵失败：{error}")))?;
    let mut token = String::with_capacity(BYTES * 2);
    for byte in bytes {
        token.push_str(&format!("{byte:02x}"));
    }
    Ok(Secret::new(token))
}

/// 把令牌写进 `<数据根>/config/launcher.json`（现读现写，与 `ull config set` 同一个文件）。
///
/// # Errors
/// schema 拒绝（超长 / 只读文件）或写盘失败时返回 [`SettingFailure`]（M485）：core 的那条
/// `SettingError` 原样装成「码 / 原文 / args」三段，面板再用
/// [`crate::pages::settings::ai::keys::reason`] 按语言现求。
/// 以前这里交的是 `core` 的 `Display`（中文整句），界面只能退到一句**固定**的失败文案——真原因
/// （哪个文件、为什么）全丢了，英文界面上那句固定文案还是英文、中文界面上又对不上真实原因。
///
/// `Skipped` 那一档交的是 M479 的三条码（`ai::store::skip_code`）：它说的是「保存被**跳过**了」，
/// 与 `Err` 那条「这次写被拒了」是两个来源（`store.set` 先于 `store.save` 失败，所以真机上先命中
/// `Err`），两条都在同一张接线表里，界面上不会出现两种说法。
pub(crate) fn write(path: &Path, token: &Secret) -> Result<(), SettingFailure> {
    let mut store = SettingStore::load(path, launcher_schema());
    store
        .set(KEY, token.expose().to_string().into())
        .map_err(|error| SettingFailure::from(&error))?;
    // 与 `pages/settings/ai/store.rs::commit` 同一条收尾：**只有 `Saved` 算成功**。
    // `Skipped`（只读 / 不可信文件 / 没有脏键）旧代码用 `.is_ok()` 当成功，于是「什么都没写」在界面上
    // 是「已保存」，重启回旧值。
    match store.save() {
        Ok(SaveOutcome::Saved(_)) => Ok(()),
        Ok(SaveOutcome::Skipped(reason)) => Err(SettingFailure::skipped(skip_code(reason))),
        Err(error) => Err(SettingFailure::from(&error)),
    }
}

/// 取证种子（D30）：`ULL_MCP_TOKEN_FAILED=1` 让「写盘失败」那块面板在首帧就画出来（M484）。
///
/// 为什么需要它：截图通道**只画一帧**（`--screenshot` 出图即退），点不了「生成新令牌」按钮，而这块
/// 面板的全部意义恰好是「写盘失败那一刻长什么样」。
///
/// **这条种子不编句子，它真发起一次写**：路径走产品那条（`SettingsBridge::open()`，截图通道要带
/// `ULL_SCREENSHOT_REAL_HOST=1`），把 `<数据根>/config/launcher.json` 先 `chmod -w`，于是 core 真的
/// 报一条 `SettingError::Io`（权限拒绝），交出来的 [`SettingFailure`] 就是产品那条通道的产物。
/// 文件可写时种子什么都不给（面板不出现）——跑错了要一眼能看出来，而不是画一句假话。
///
/// 令牌是固定的 64 位十六进制：这是**取证**用的假令牌，不进任何真实数据根。
pub(crate) fn evidence_failure() -> Option<&'static SettingFailure> {
    const EVIDENCE_TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    static SEED: std::sync::LazyLock<Option<SettingFailure>> = std::sync::LazyLock::new(|| {
        if !super::once::screenshot_channel() {
            return None;
        }
        if !std::env::var("ULL_MCP_TOKEN_FAILED").is_ok_and(|value| !value.trim().is_empty()) {
            return None;
        }
        let path = crate::pages::settings::ai::seed::shot_config_path()?;
        write(&path, &Secret::new(EVIDENCE_TOKEN)).err()
    });
    SEED.as_ref()
}

#[cfg(test)]
#[path = "token_tests.rs"]
mod tests;
