//! M690：启动参数校验失败的**稳定码**（`host/launch_args.rs`）。
//!
//! 码与 core 的 [`LaunchOverridesError::code`] 同源（直接取常量），所以「core 加了一条校验」
//! 与「UI 接线表」在结构上不会各记一套字符串。
//!
//! 改前 `apply` 返回 `String`，`host/dispatch.rs` 用 `self.toast(ToastKind::Error, reason)` 把中文
//! 原文直接塞进 `text_only` Toast——`{code}` 一个都没有，英文界面整句中文。现在失败走
//! `Reason`（码 + 参数 + 旧中文句兜底），句子在 `catalog/toast_m690.rs`。
//!
//! | 码 | 参数 | 原中文句 |
//! |---|---|---|
//! | [`LAUNCH_ARGS_MEMORY_NOT_INTEGER_CODE`] | `{text}` | ``内存需要是整数（MiB），收到 `{text}` `` |
//! | [`LAUNCH_ARGS_MEMORY_OUT_OF_RANGE_CODE`] | `{min}` `{max}` `{value}` | `内存超出范围（{min}~{max} MiB），收到 {value}` |
//! | [`LAUNCH_ARGS_BACKEND_UNKNOWN_CODE`] | `{text}` `{options}` | ``无法识别的图形后端 `{text}`（只接受 {options}）`` |

use unlucky_core::game::launch_overrides::LaunchOverridesError;

use crate::dto::Reason;

/// 内存不是整数（参数 `{text}`）。
pub const LAUNCH_ARGS_MEMORY_NOT_INTEGER_CODE: &str = LaunchOverridesError::CODE_MEMORY_NOT_INTEGER;
/// 内存越界（参数 `{min}` / `{max}` / `{value}`）。
pub const LAUNCH_ARGS_MEMORY_OUT_OF_RANGE_CODE: &str =
    LaunchOverridesError::CODE_MEMORY_OUT_OF_RANGE;
/// 图形后端不在词表里（参数 `{text}` / `{options}`）。
pub const LAUNCH_ARGS_BACKEND_UNKNOWN_CODE: &str = LaunchOverridesError::CODE_BACKEND_UNKNOWN;
/// 写回实例设置文档失败（参数 `{error}`）。
pub const LAUNCH_ARGS_CONFIG_WRITE_FAILED_CODE: &str = "launch_args.config.write_failed";
/// 写启动参数前准备实例档案失败（参数 `{error}`；外部实例首次写入时懒创建档案）。
pub const LAUNCH_ARGS_INSTANCE_FAILED_CODE: &str = "launch_args.instance.failed";

/// 全部 M690 启动参数码（app-iced 的守卫按它做夹具集合对照）。
pub const LAUNCH_ARGS_REASON_CODES: &[&str] = &[
    LAUNCH_ARGS_MEMORY_NOT_INTEGER_CODE,
    LAUNCH_ARGS_MEMORY_OUT_OF_RANGE_CODE,
    LAUNCH_ARGS_BACKEND_UNKNOWN_CODE,
    LAUNCH_ARGS_CONFIG_WRITE_FAILED_CODE,
    LAUNCH_ARGS_INSTANCE_FAILED_CODE,
];

/// 稳定码 + 参数 → [`Reason`]；`prose` 落**码本身**（M679 `host_reasons::keyed` 同一口径：
/// 认不出时能 grep，也不把中文写进 presenter 源码）。
#[must_use]
pub fn keyed(code: &'static str, args: Vec<(&'static str, String)>) -> Reason {
    Reason::keyed(
        code,
        code,
        args.into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    )
}

/// core 的 [`LaunchOverridesError`] → 三段（`prose` = 旧中文句，认不出码时画它）。
impl From<&LaunchOverridesError> for Reason {
    fn from(error: &LaunchOverridesError) -> Self {
        Reason::keyed(
            error.code(),
            error.to_string(),
            error
                .args()
                .iter()
                .map(|(name, value)| ((*name).to_string(), value.clone()))
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_is_ascii_and_unique() {
        for code in LAUNCH_ARGS_REASON_CODES {
            assert!(
                code.is_ascii() && code.starts_with("launch_args."),
                "{code}"
            );
        }
        let mut sorted = LAUNCH_ARGS_REASON_CODES.to_vec();
        let count = sorted.len();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), count, "码表里有重复项");
        assert_eq!(count, 5, "新增 / 删除码时必须同步更新这张表、接线表与夹具");
    }
}
