//! 实例启动参数校验失败的**三段**（M690，加法 API）：稳定码 / 参数 / 原文。
//!
//! `patched` / `parse_memory` 改前给 `Result<_, String>`，中文句子直接经 presenter 的
//! `self.toast(ToastKind::Error, reason)` 上了屏（本批最明显的未键化点）。句子与
//! [`std::fmt::Display`] 逐字保留（CLI 的 `ull instances launch-args` 仍打中文原文），
//! 另给 UI 侧一条「码 + 参数」通道。
//!
//! | 码 | 参数 | 原中文句 |
//! |---|---|---|
//! | [`LaunchOverridesError::CODE_MEMORY_NOT_INTEGER`] | `{text}` | ``内存需要是整数（MiB），收到 `{text}` `` |
//! | [`LaunchOverridesError::CODE_MEMORY_OUT_OF_RANGE`] | `{min}` `{max}` `{value}` | `内存超出范围（{min}~{max} MiB），收到 {value}` |
//! | [`LaunchOverridesError::CODE_BACKEND_UNKNOWN`] | `{text}` `{options}` | ``无法识别的图形后端 `{text}`（只接受 {options}）`` |

use std::fmt;

/// 一次启动参数校验失败：码 / 参数 / 原文（三样都现成，不做二次格式化）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchOverridesError {
    code: &'static str,
    args: Vec<(&'static str, String)>,
    text: String,
}

impl LaunchOverridesError {
    /// 内存不是整数（参数 `{text}`）。
    pub const CODE_MEMORY_NOT_INTEGER: &'static str = "launch_args.memory.not_integer";
    /// 内存越界（参数 `{min}` / `{max}` / `{value}`）。
    pub const CODE_MEMORY_OUT_OF_RANGE: &'static str = "launch_args.memory.out_of_range";
    /// 图形后端不在词表里（参数 `{text}` / `{options}`）。
    pub const CODE_BACKEND_UNKNOWN: &'static str = "launch_args.backend.unknown";

    /// 稳定码（UI 侧接线表按它找模板）。
    #[must_use]
    pub fn code(&self) -> &'static str {
        self.code
    }

    /// 模板参数（名字与 i18n 目录里的占位符逐字相同）。
    #[must_use]
    pub fn args(&self) -> &[(&'static str, String)] {
        &self.args
    }

    /// 内部构造点：码与参数由调用处给定，原文由同一个调用处拼出来（保证三者同源）。
    pub(super) fn new(code: &'static str, args: Vec<(&'static str, String)>, text: String) -> Self {
        Self { code, args, text }
    }
}

impl fmt::Display for LaunchOverridesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for LaunchOverridesError {}

/// 老调用方（CLI 的 `CliError::usage`）仍把错误当 `String` 用；`?` 与 `map_err` 两条路都靠它。
impl From<LaunchOverridesError> for String {
    fn from(error: LaunchOverridesError) -> Self {
        error.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_carries_its_code_and_ascii_args() {
        let not_integer = LaunchOverridesError::new(
            LaunchOverridesError::CODE_MEMORY_NOT_INTEGER,
            vec![("text", "4g".to_string())],
            "内存需要是整数（MiB），收到 `4g`".to_string(),
        );
        assert_eq!(not_integer.code(), "launch_args.memory.not_integer");
        assert_eq!(not_integer.args()[0], ("text", "4g".to_string()));

        let out_of_range = LaunchOverridesError::new(
            LaunchOverridesError::CODE_MEMORY_OUT_OF_RANGE,
            vec![
                ("min", "256".to_string()),
                ("max", "65536".to_string()),
                ("value", "999999".to_string()),
            ],
            "内存超出范围（256~65536 MiB），收到 999999".to_string(),
        );
        assert_eq!(out_of_range.code(), "launch_args.memory.out_of_range");
        assert_eq!(String::from(out_of_range.clone()), out_of_range.to_string());
        assert_eq!(out_of_range.args().len(), 3);
    }
}
