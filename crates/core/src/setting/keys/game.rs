//! 游戏根相关的全局键（M737）：用户手动添加的「额外游戏根」。
//!
//! 为什么进主配置：这是启动器自己的偏好（哪些目录算游戏根），设置页要读写、`ull config get`
//! 与 AI 的 JSON Schema 读的是同一份 `launcher.json`。真正的目录校验与去重在
//! [`crate::game::roots`]：本键只保存用户写下的路径原文，坏路径在发现时逐条忽略。
//!
//! 分级取 [`AiPolicy::sensitive`]（与 `core.game_home` 同族）：它决定启动器**读**哪几棵目录树，
//! 改它属于高影响配置，AI 写入要人工确认。

use crate::setting::spec::{AiPolicy, SettingSpec};

/// `game.extra_roots`：用户手动添加的额外游戏根（字符串数组；出厂空）。
pub const KEY_EXTRA_ROOTS: &str = "game.extra_roots";

/// 游戏根键的完整登记项（主表一行 `.with_all(game::specs())`）。
#[must_use]
pub fn specs() -> Vec<SettingSpec> {
    vec![SettingSpec::text_list(
        KEY_EXTRA_ROOTS,
        AiPolicy::sensitive(),
        "Extra game roots: other launchers' folders added by the user (absolute, existing directories). Read-only discovery; nothing is ever written into them.",
    )]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setting::keys::launcher_schema;
    use crate::setting::spec::ValueKind;

    /// 键名 / 类型 / 出厂值，以及它确实挂进主 schema。
    ///
    /// 变异证明：把默认值改成非空数组 ⇒ 红；键名改掉而 `keys.rs` 没跟 ⇒ 主 schema 里找不到 ⇒ 红。
    #[test]
    fn the_extra_roots_key_is_a_string_list_defaulting_to_empty() {
        let spec = &specs()[0];
        assert_eq!(spec.key, KEY_EXTRA_ROOTS);
        assert_eq!(spec.kind, ValueKind::TextList);
        assert_eq!(spec.default, serde_json::json!([]));
        assert!(
            launcher_schema().spec(KEY_EXTRA_ROOTS).is_some(),
            "game::specs() is not wired into launcher_schema()"
        );
        assert!(
            spec.ai.sensitivity.requires_confirmation(),
            "写额外根是高影响配置：AI 写入必须走人工确认"
        );
    }
}
