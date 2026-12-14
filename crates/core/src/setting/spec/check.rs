//! `ValueKind` 的校验（M685 从 `spec.rs` 整块搬出，守 400 行硬线）。
//!
//! ## 一次失败有两种说法
//!
//! [`ValueProblem::prose`] 是**改前的中文原句**：`SettingError::Display` 与 `SettingError::args()`
//! 都继续用它（CLI 的 stderr 与 AI / MCP / 通用设置页画的是中文），一个字都不能动。
//! `neutral` 是同一件事的**语言中立**说法（英文词表，不带 OS 语言），**只给
//! `SettingError::machine()` 用**——它服务的是「把一条错误嵌进设置页 Toast 的 `{error}`」。
//! 其余变体（`ReadOnly` / `Unreadable` 等）`machine()` 退回 `Display`，不做中立化。

use serde_json::Value;

use super::ValueKind;

/// 一次校验失败：中文原句（`Display` / `args()` 用）+ 语言中立的原因（只给 `machine()` 用）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueProblem {
    /// 改前的中文原句（逐字保留）。
    pub prose: String,
    /// 语言中立的原因（**只给 `machine()` 用**；`args()` 仍交 `prose`）。
    pub neutral: String,
}

impl ValueProblem {
    fn new(prose: String, neutral: String) -> Self {
        Self { prose, neutral }
    }
}

impl ValueKind {
    /// 校验；`None` = 合法。返回两种说法，见模块头。
    #[must_use]
    pub fn problem(&self, value: &Value) -> Option<ValueProblem> {
        match self {
            Self::Bool => {
                if value.is_boolean() {
                    None
                } else {
                    Some(ValueProblem::new(
                        format!("期望布尔，实际是 {value}"),
                        format!("expected boolean, got {value}"),
                    ))
                }
            }
            Self::Int { min, max } => {
                let Some(number) = value.as_i64() else {
                    return Some(ValueProblem::new(
                        format!("期望整数，实际是 {value}"),
                        format!("expected integer, got {value}"),
                    ));
                };
                if number < *min || number > *max {
                    return Some(ValueProblem::new(
                        format!("{number} 超出范围 [{min}, {max}]"),
                        format!("{number} out of range [{min}, {max}]"),
                    ));
                }
                None
            }
            Self::Float { min, max } => {
                let Some(number) = value.as_f64() else {
                    return Some(ValueProblem::new(
                        format!("期望数字，实际是 {value}"),
                        format!("expected number, got {value}"),
                    ));
                };
                if number < *min || number > *max {
                    return Some(ValueProblem::new(
                        format!("{number} 超出范围 [{min}, {max}]"),
                        format!("{number} out of range [{min}, {max}]"),
                    ));
                }
                None
            }
            Self::Text { max_len } => {
                let Some(text) = value.as_str() else {
                    return Some(ValueProblem::new(
                        format!("期望文本，实际是 {value}"),
                        format!("expected string, got {value}"),
                    ));
                };
                let len = text.chars().count();
                if len > *max_len {
                    return Some(ValueProblem::new(
                        format!("文本 {len} 字符，超过上限 {max_len}"),
                        format!("text is {len} chars, limit {max_len}"),
                    ));
                }
                None
            }
            Self::Enum(allowed) => {
                let Some(text) = value.as_str() else {
                    return Some(ValueProblem::new(
                        format!("期望枚举字面量，实际是 {value}"),
                        format!("expected enum literal, got {value}"),
                    ));
                };
                if allowed.contains(&text) {
                    None
                } else {
                    Some(ValueProblem::new(
                        format!("{text:?} 不在 {allowed:?} 之中"),
                        format!("{text:?} is not one of {allowed:?}"),
                    ))
                }
            }
            Self::Path => match value.as_str() {
                Some(text) if !text.trim().is_empty() => None,
                _ => Some(ValueProblem::new(
                    format!("期望非空路径字符串，实际是 {value}"),
                    format!("expected non-empty path string, got {value}"),
                )),
            },
            Self::TextList => {
                let Some(items) = value.as_array() else {
                    return Some(ValueProblem::new(
                        format!("期望字符串数组，实际是 {value}"),
                        format!("expected string array, got {value}"),
                    ));
                };
                if items.iter().all(Value::is_string) {
                    None
                } else {
                    Some(ValueProblem::new(
                        "数组里含非字符串元素".to_owned(),
                        "array contains a non-string element".to_owned(),
                    ))
                }
            }
            Self::EnumList(allowed) => {
                let Some(items) = value.as_array() else {
                    return Some(ValueProblem::new(
                        format!("期望枚举字面量数组，实际是 {value}"),
                        format!("expected enum literal array, got {value}"),
                    ));
                };
                for item in items {
                    let Some(text) = item.as_str() else {
                        return Some(ValueProblem::new(
                            format!("数组里含非字符串元素: {item}"),
                            format!("array contains a non-string element: {item}"),
                        ));
                    };
                    if !allowed.contains(&text) {
                        return Some(ValueProblem::new(
                            format!("{text:?} 不在 {allowed:?} 之中"),
                            format!("{text:?} is not one of {allowed:?}"),
                        ));
                    }
                }
                None
            }
            Self::Any => None,
        }
    }

    /// 校验；返回**中文原句**（`Display` 与既有调用方的口径不变）。
    ///
    /// # Errors
    /// 值不合法时返回改前那句中文原因。
    pub fn check(&self, value: &Value) -> Result<(), String> {
        self.problem(value)
            .map_or(Ok(()), |problem| Err(problem.prose))
    }
}
