//! 账户相关的全局键（M697）：第三方皮肤站的皮肤抓取开关。
//!
//! 为什么进主配置：设置页的开关要落盘，`ull config get account.skin_fetch` 与 AI 的
//! JSON Schema 读的是同一份 `launcher.json`；域内文件（账户库）对它们不可见。
//!
//! 出厂 `true` = M697 之前的行为（启动后首个 tick 抓一次第三方轨皮肤）。关掉只停**抓取**：
//! 已抓到的皮肤仍从内存缓存画出来，账户列表本身照常刷新（`presenter` 的
//! `accounts/refresh.rs` 是唯一的读音点）。

use crate::setting::spec::{AiPolicy, SettingSpec};

/// `account.skin_fetch`：第三方皮肤站皮肤抓取开关。
pub const KEY_SKIN_FETCH: &str = "account.skin_fetch";

/// 账户键的完整登记项（主表一行 `.with_all(account::specs())`）。
#[must_use]
pub fn specs() -> Vec<SettingSpec> {
    vec![SettingSpec::bool(
        KEY_SKIN_FETCH,
        true,
        AiPolicy::audited(),
        "Fetch third-party skin-site skins at startup and on account refresh (off = no new avatar requests; in-flight ones may still finish).",
    )]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setting::keys::launcher_schema;
    use crate::setting::spec::ValueKind;

    /// 键名 / 类型 / 出厂值，以及它确实挂进主 schema。
    ///
    /// 变异证明：把默认值改成 `false` ⇒ 红；把键名改掉而 `keys.rs` 没跟 ⇒ `launcher_schema()`
    /// 里找不到这一键 ⇒ 红。
    #[test]
    fn the_account_key_is_registered_as_a_bool_defaulting_to_true() {
        let spec = &specs()[0];
        assert_eq!(spec.key, KEY_SKIN_FETCH);
        assert_eq!(spec.kind, ValueKind::Bool);
        assert_eq!(spec.default, serde_json::json!(true));
        assert!(
            launcher_schema().spec(KEY_SKIN_FETCH).is_some(),
            "account::specs() is not wired into launcher_schema()"
        );
    }
}
