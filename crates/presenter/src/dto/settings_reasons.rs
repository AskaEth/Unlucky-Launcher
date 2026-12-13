//! M685：设置页写盘 / 类型转换与自更新开关失败的**稳定码**（`host/settings.rs` / `host/update_state.rs`）。
//!
//! ## 为什么码住在 dto
//!
//! 与 [`crate::dto::host_reasons`] / [`crate::dto::install_reasons`] 同一条理由：`unlucky_i18n::Key`
//! 过不了进程边界（i18n 零依赖、`Key` 不 `Serialize`），presenter 只能给**字符串码**；UI 侧接线表
//! （`app/view/toast/keys.rs`）把码映到目录 `Key`。
//!
//! ## 句子去哪了
//!
//! 中文句子逐字搬到 `crates/i18n/src/catalog/toast.rs` 的链尾；presenter 不再拼句子。`prose` 落
//! **码本身**（与 [`crate::dto::host_reasons::keyed`] 同一口径：认不出时能 grep，不画空白）。
//!
//! ## 句子 → 码 → 参数（中文模板逐字等于改前原句）
//!
//! | 码 | 参数 | 原中文句 |
//! |---|---|---|
//! | [`SETTING_WRITE_FAILED_CODE`] | `{key}` `{error}` | `设置 {key} 失败：{error}` |
//! | [`SETTING_SAVE_FAILED_CODE`] | `{error}` | `保存设置失败：{error}` |
//! | [`SETTING_BOOL_REQUIRED_CODE`] | `{key}` `{value}` | `{key} 需要布尔值：{value}` |
//! | [`SETTING_INT_REQUIRED_CODE`] | `{key}` `{value}` | `{key} 需要整数：{value}` |
//! | [`SETTING_FLOAT_REQUIRED_CODE`] | `{key}` `{value}` | `{key} 需要有限数字：{value}` |
//! | [`SETTING_REGION_CACHE_CLEAR_FAILED_CODE`] | `{error}` | `清地区缓存失败：{error}` |
//! | [`UPDATE_AUTO_CHECK_WRITE_REFUSED_CODE`] | `{error}` | `写 update.auto_check 被拒：{error}` |
//! | [`UPDATE_AUTO_CHECK_NOT_SAVED_CODE`] | — | `update.auto_check 没有落盘（配置只读或文件不可信）` |
//! | [`UPDATE_CONFIG_WRITE_FAILED_CODE`] | `{path}` `{error}` | `写 {path} 失败：{error}` |
//!
//! ## `{error}` 走 `machine()`，**可中立的部分才中立**
//!
//! 这几条壳句里的 `{error}` 来自 `SettingError` / `io::Error`。前者的 `Display` 是中文、后者的
//! `Display` **随操作系统界面语言**（M484 实测：中文 Windows 上 `拒绝访问。 (os error 5)`），直接塞
//! 进去英文界面就会中英混排。所以生产者走 `SettingError::machine()` / `SettingError::io_reason`：
//! `Io` → `kind` + errno、`Json` → serde 英文、`InvalidValue(Some)` → `neutral_reason`。
//!
//! `ReadOnly` / `Unreadable` 等其余变体**不做中立化**，`machine()` 退回 `Display` 旧中文——英文界面
//! 会留一句中文，这是 C 系列（core 剩余 reason 键化）的**已知缺口**。`args()` / `Display` 两条通道
//! 一个字没动（AI / MCP / 通用设置页与 CLI 照旧打中文）。
//!
//! ## 码是契约
//!
//! 改一个字符串 = 改一条契约。UI 侧认不出 ⇒ 退回画 `prose` / 码本身，不会静默变空白。

use crate::dto::Reason;

/// `store.set` 被拒（参数 `{key}` `{error}`）。
pub const SETTING_WRITE_FAILED_CODE: &str = "settings.write.failed";
/// `store.save` 没写盘（参数 `{error}`）。
pub const SETTING_SAVE_FAILED_CODE: &str = "settings.save.failed";
/// 布尔键的输入不是布尔字面量（参数 `{key}` `{value}`）。
pub const SETTING_BOOL_REQUIRED_CODE: &str = "settings.value.bool_required";
/// 整数键的输入不是一个整数（参数 `{key}` `{value}`）。
pub const SETTING_INT_REQUIRED_CODE: &str = "settings.value.int_required";
/// 浮点键的输入不是有限数字（参数 `{key}` `{value}`）。
pub const SETTING_FLOAT_REQUIRED_CODE: &str = "settings.value.float_required";
/// 删 `region.json` 失败（参数 `{error}`）。
pub const SETTING_REGION_CACHE_CLEAR_FAILED_CODE: &str = "settings.region_cache.clear_failed";
/// 写 `update.auto_check` 被 schema / 只读文件拒绝（参数 `{error}`）。
pub const UPDATE_AUTO_CHECK_WRITE_REFUSED_CODE: &str = "update.auto_check.write_refused";
/// `update.auto_check` 没有落盘（无参数；配置只读或文件不可信）。
pub const UPDATE_AUTO_CHECK_NOT_SAVED_CODE: &str = "update.auto_check.not_saved";
/// 写主配置文件失败（参数 `{path}` `{error}`）。
pub const UPDATE_CONFIG_WRITE_FAILED_CODE: &str = "update.config.write_failed";

/// 全部 M685 稳定码（app-iced 的守卫按它做夹具集合对照）。
///
/// 顺序与 `catalog/toast.rs` 链尾的声明顺序一致；新增一条码必须同时登记进这里、接线表与夹具。
pub const SETTINGS_REASON_CODES: &[&str] = &[
    SETTING_WRITE_FAILED_CODE,
    SETTING_SAVE_FAILED_CODE,
    SETTING_BOOL_REQUIRED_CODE,
    SETTING_INT_REQUIRED_CODE,
    SETTING_FLOAT_REQUIRED_CODE,
    SETTING_REGION_CACHE_CLEAR_FAILED_CODE,
    UPDATE_AUTO_CHECK_WRITE_REFUSED_CODE,
    UPDATE_AUTO_CHECK_NOT_SAVED_CODE,
    UPDATE_CONFIG_WRITE_FAILED_CODE,
];

/// 稳定码 + 参数 → [`Reason`]（`prose` 落码本身）。
pub fn keyed(code: &'static str, args: Vec<(&'static str, String)>) -> Reason {
    Reason::keyed(
        code,
        code,
        args.into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    )
}

/// 无参数的那种（同一构造点的快捷方式）。
pub fn plain(code: &'static str) -> Reason {
    keyed(code, Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_is_ascii_and_starts_with_a_domain_prefix() {
        for code in SETTINGS_REASON_CODES {
            assert!(
                code.is_ascii() && (code.starts_with("settings.") || code.starts_with("update.")),
                "码必须是 ASCII 且带 settings./update. 前缀：{code}"
            );
        }
        let mut seen: Vec<&str> = SETTINGS_REASON_CODES.to_vec();
        let before = seen.len();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(before, seen.len(), "码表里有重复项");
    }

    #[test]
    fn keyed_puts_the_code_into_prose_and_plain_has_no_args() {
        let reason = keyed(
            SETTING_WRITE_FAILED_CODE,
            vec![("key", "ai.model".to_string())],
        );
        assert_eq!(reason.code.as_deref(), Some(SETTING_WRITE_FAILED_CODE));
        assert_eq!(reason.prose, SETTING_WRITE_FAILED_CODE);
        assert_eq!(
            reason.args,
            vec![("key".to_string(), "ai.model".to_string())]
        );

        let plain = plain(UPDATE_AUTO_CHECK_NOT_SAVED_CODE);
        assert!(plain.args.is_empty());
        assert_eq!(plain.prose, UPDATE_AUTO_CHECK_NOT_SAVED_CODE);
    }
}
