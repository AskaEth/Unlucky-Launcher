//! 「为什么失败」的**三段形状**：稳定码 / 原文 / 模板参数（M675 把 M485 的 `SettingFailure`
//! 提升成跨边界的 DTO）。
//!
//! ## 形状从哪来
//!
//! M485 在 `app-iced/src/pages/settings/ai/keys.rs` 里先立了这个形状（`code` / `prose` / `args`
//! 三样各归各位，**零编解码**：core 的 [`SettingError`] 交出什么就装什么）。M675 把它搬到这里，
//! 让任何失败都能按同一形状过进程边界，而不必先散成一句拼好的中文。
//!
//! ## `code` 认不出时画 `prose`
//!
//! 这是本类型的**唯一画法契约**（与设置行那条「认不出画空」不同，别照抄）：
//!
//! 1. `code` 在 UI 侧的接线表里 ⇒ 按当前语言用 `args` 现求目录句子；
//! 2. `code` 不在表里（新码还没接线 / core 加了第 N+1 条码）⇒ **画 `prose`**（core 的 `Display`
//!    原话）。错误场景画空白比画中文更糟，所以这里绝不吞成空串；
//! 3. `prose` 也是空串的裸码 ⇒ 退回画码本身（能 grep 的稳定串，不是空白胶囊）。
//!
//! ## 老 JSON / 老事件的兼容
//!
//! 三个字段**全都** `#[serde(default)]`：老事件 / 老 JSONL 里没有这些字段时照样反序列化成功
//! （`code == None`、`prose == ""`、`args == []`），行为等价于「这条失败没有结构化信息」。
//! 反过来，不认识的字段照 serde 默认忽略——加字段不需要同步改每一个生产者。
//!
//! ## 为什么 `args` 是 `Vec<(String, String)>`
//!
//! 与 [`crate::toast::Toast::args`] **逐字段同形**（同样的 JSON：二维数组），于是
//! `Reason` → `Toast` 是一条直接的克隆，不需要中间映射；顺序也稳定（目录渲染按数组顺序替换）。
//!
//! ## `From<&SettingError>`：边界翻译的**模板**
//!
//! M485 的构造点直接拿 core 的 `code()` / `Display` / `args()`。这里保留同一条 impl 当模板：
//! 后续批次把「core 失败 → Reason」的翻译照抄过去即可。字段里**没有** core 类型——这个 impl
//! 是本模块唯一碰 core 的地方（与 `dto::content::curseforge` 的 `cf_failure` 同族：DTO 只做
//! 一一搬运，不重新判断）。

use serde::{Deserialize, Serialize};
use unlucky_core::setting::error::SettingError;

/// 一次失败的**三段**：稳定码、原文、模板参数。
///
/// 画法契约见模块文档：`code` 认不出时画 `prose`，`prose` 也空时画码本身。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reason {
    /// 稳定码（`toast.*` / `setting.error.*` 这类字符串）。`None` = 这条失败本来就不是码。
    ///
    /// 是字符串而不是 `unlucky_i18n::Key`：`i18n` 零依赖、`Key` 不 derive `Serialize`，过不了
    /// 进程边界（与 [`crate::toast::Toast::key`] 同一条理由）。
    #[serde(default)]
    pub code: Option<String>,
    /// 原文：**码认不出时画它**（老事件 / 新码还没接线）。不是码的那些失败，整句就住在这里。
    #[serde(default)]
    pub prose: String,
    /// 目录参数（`{name}` → 值）。名字与模板里的占位符逐字相同，调用方**原样透传**
    /// （不拆句子、不映射中文）。
    #[serde(default)]
    pub args: Vec<(String, String)>,
}

impl Reason {
    /// 码 + 原文 + 参数（三样都现成时用这个）。
    ///
    /// `prose` 是**兜底原文**，不是第二份译文：它进 [`crate::toast::Toast::text`]，
    /// 只在 `code` 认不出时上屏。
    #[must_use]
    pub fn keyed(
        code: impl Into<String>,
        prose: impl Into<String>,
        args: Vec<(String, String)>,
    ) -> Self {
        Self {
            code: Some(code.into()),
            prose: prose.into(),
            args,
        }
    }

    /// **只有原文**的一条（没有码）：按那一刻的全部真相原样画。
    #[must_use]
    pub fn prose(text: impl Into<String>) -> Self {
        Self {
            code: None,
            prose: text.into(),
            args: Vec::new(),
        }
    }

    /// 只有码的一条（原文与参数都空着）：认不出时 UI 退回画码本身。
    #[must_use]
    pub fn code_only(code: impl Into<String>) -> Self {
        Self {
            code: Some(code.into()),
            prose: String::new(),
            args: Vec::new(),
        }
    }
}

impl From<&SettingError> for Reason {
    /// core 的 [`SettingError`] → 三段。**零编解码**：core 给什么就装什么（M485 的同一条模板）。
    fn from(error: &SettingError) -> Self {
        Self {
            code: Some(error.code().to_string()),
            prose: error.to_string(),
            args: error
                .args()
                .into_iter()
                .map(|(name, value)| (name.to_string(), value))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_json_without_code_or_args_still_deserializes() {
        let reason: Reason = serde_json::from_str(r#"{"prose":"core 的原文"}"#).expect("反序列化");
        assert_eq!(reason.code, None);
        assert_eq!(reason.prose, "core 的原文");
        assert!(reason.args.is_empty());

        let empty: Reason = serde_json::from_str("{}").expect("空对象也必须能反序列化");
        assert_eq!(empty, Reason::default());
    }

    #[test]
    fn round_trip_keeps_all_three_segments() {
        let reason = Reason::keyed(
            "setting.error.unknown_key",
            "schema 未定义该键: agent.mcp.nope",
            vec![("key".to_string(), "agent.mcp.nope".to_string())],
        );
        let json = serde_json::to_string(&reason).expect("序列化");
        let back: Reason = serde_json::from_str(&json).expect("反序列化");
        assert_eq!(back, reason);
    }

    #[test]
    fn setting_error_template_carries_code_prose_and_args() {
        let error = SettingError::UnknownKey {
            key: "agent.mcp.nope".to_string(),
        };
        let reason = Reason::from(&error);
        assert_eq!(reason.code.as_deref(), Some(SettingError::CODE_UNKNOWN_KEY));
        assert_eq!(reason.prose, error.to_string());
        assert_eq!(
            reason.args,
            vec![("key".to_string(), "agent.mcp.nope".to_string())]
        );
    }

    #[test]
    fn prose_only_has_no_code_and_code_only_has_no_prose() {
        let prose = Reason::prose("内存态桥没有文件路径");
        assert_eq!(prose.code, None);
        assert!(prose.args.is_empty());

        let code = Reason::code_only("toast.stop.requested");
        assert!(code.prose.is_empty());
        assert!(code.args.is_empty());
    }
}
