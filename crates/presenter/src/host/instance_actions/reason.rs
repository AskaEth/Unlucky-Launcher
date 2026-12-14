//! M730：实例闸门 / 清单 / 复制的 `{reason}` 生产与**缺参兜底**。
//!
//! 值来源只有三种：`io::Error`（走 `io_reason`）、`GameError`（`Io` / `Json` 两格）与
//! `PlatformError`（`write_atomic` 只产生 `Io`）。三者都先清洗再判空：
//!
//! - 用户数据路径：剥 Cc / Cf / Zl / Zp；清洗后为空 ⇒ `instance.path_missing`。
//! - 语言中立原因：清洗后为空 ⇒ `instance.reason_missing`。
//!
//! 最终码与 `Reason.code` 同源；`prose` 由调用方给**原码**，保持 M709 的「认不出码时画原码」口径。

use unlucky_core::addon::import::keys::clean_path_arg;
use unlucky_core::game::GameError;
use unlucky_core::platform::error::PlatformError;
use unlucky_core::setting::error::io_reason;

use crate::dto::{Reason, INSTANCE_PATH_MISSING_CODE, INSTANCE_REASON_MISSING_CODE};

/// 用户数据路径：允许 CJK，剥掉不可见格式字符；清洗后为空返回 `None`。
///
/// 复用 core 的公开清洗函数，避免 presenter 再抄一份 Cf/Zl/Zp 区间。
pub(super) fn path(value: &str) -> Option<String> {
    clean_path_arg(value)
}

/// `io::Error` → 语言中立原因（`kind (os error N)`）。
pub(super) fn io(error: &std::io::Error) -> Option<String> {
    neutral(io_reason(error))
}

/// `GameError` 只取实际会到这儿的 `Io` / `Json`；其余变体返回 `None` 走缺参兜底。
pub(super) fn game(error: &GameError) -> Option<String> {
    match error {
        GameError::Io { source, .. } => io(source),
        GameError::Json { source, .. } => neutral(source.to_string()),
        _ => None,
    }
}

/// `PlatformError` 只把内层 `io::Error` 中立化；其余变体返回 `None`。
pub(super) fn platform(error: &PlatformError) -> Option<String> {
    match error {
        PlatformError::Io { source, .. } => io(source),
        _ => None,
    }
}

fn neutral(value: String) -> Option<String> {
    let cleaned = clean_path_arg(&value)?;
    cleaned.is_ascii().then_some(cleaned)
}

/// `{path}` + `{reason}` 模板：路径空 ⇒ `instance.path_missing`；原因空 ⇒ `instance.reason_missing`。
pub(super) fn path_args(
    code: &'static str,
    path: Option<String>,
    reason: Option<String>,
) -> (&'static str, Vec<(&'static str, String)>) {
    match (path, reason) {
        (None, _) => (INSTANCE_PATH_MISSING_CODE, Vec::new()),
        (Some(path), Some(reason)) => (code, vec![("path", path), ("reason", reason)]),
        (Some(_), None) => (INSTANCE_REASON_MISSING_CODE, Vec::new()),
    }
}

/// 只有 `{reason}` 的模板。
pub(super) fn reason_args(
    code: &'static str,
    reason: Option<String>,
) -> (&'static str, Vec<(&'static str, String)>) {
    match reason {
        Some(reason) => (code, vec![("reason", reason)]),
        None => (INSTANCE_REASON_MISSING_CODE, Vec::new()),
    }
}

/// 保留 `{error}` 的两条（serde_json 英文机器串）：仍做同样的空值兜底。
pub(super) fn path_error_args(
    code: &'static str,
    path: Option<String>,
    error: Option<String>,
) -> (&'static str, Vec<(&'static str, String)>) {
    match (path, error) {
        (None, _) => (INSTANCE_PATH_MISSING_CODE, Vec::new()),
        (Some(path), Some(error)) => (code, vec![("path", path), ("error", error)]),
        (Some(_), None) => (INSTANCE_REASON_MISSING_CODE, Vec::new()),
    }
}

/// 最终码 + **原码** prose + 参数 → [`Reason`]。
pub(super) fn keyed(
    final_code: &'static str,
    prose: &'static str,
    args: Vec<(&'static str, String)>,
) -> Reason {
    Reason::keyed(
        final_code,
        prose,
        args.into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 只含不可见字符的路径先清洗再判空 ⇒ 路径缺参码，且不输出 `path`。
    #[test]
    fn an_invisible_path_falls_back_to_the_missing_path_code() {
        let (code, args) = path_args("instance.gate.dir_missing", path("\u{202e}\u{200b}"), None);
        assert_eq!(code, INSTANCE_PATH_MISSING_CODE);
        assert!(args.is_empty());
    }

    /// 含 U+202E 的真实路径只剥字符、不整条丢弃。
    #[test]
    fn a_zero_width_path_is_cleaned_not_dropped() {
        let (code, args) = path_args(
            "instance.gate.dir_missing",
            path("D:/a\u{200b}b"),
            Some("entity not found (os error 2)".to_string()),
        );
        assert_eq!(code, "instance.gate.dir_missing");
        assert_eq!(args[0], ("path", "D:/ab".to_string()));
        assert_eq!(args[1].0, "reason");
    }

    /// 原因为空 ⇒ 原因缺参码；`{reason}` 不会漏到屏幕上。
    #[test]
    fn an_empty_reason_falls_back_to_the_missing_reason_code() {
        let (code, args) = path_args("instance.duplicate.mkdir_failed", path("D:/saves"), None);
        assert_eq!(code, INSTANCE_REASON_MISSING_CODE);
        assert!(args.is_empty());

        let (code, args) = reason_args("instance.gate.profiles_unreadable.copy", None);
        assert_eq!(code, INSTANCE_REASON_MISSING_CODE);
        assert!(args.is_empty());
    }

    /// 非 ASCII 原因（理论上不该出现）不能进模板 ⇒ 返回 `None`，由调用方换缺参码。
    #[test]
    fn a_cjk_reason_is_rejected() {
        assert_eq!(neutral("网络不可用".to_string()), None);
    }

    /// 原因里的不可见格式字符先剥掉，不整条丢弃。
    #[test]
    fn a_zero_width_reason_is_cleaned() {
        assert_eq!(
            neutral("os\u{200b} error".to_string()).as_deref(),
            Some("os error")
        );
    }

    /// `GameError::Json` 的 serde 文本是英文机器串，直接进 `{reason}`。
    #[test]
    fn a_json_game_error_keeps_its_english_machine_text() {
        let error = GameError::json(
            "profiles",
            serde_json::from_str::<serde_json::Value>("{").expect_err("坏 JSON"),
        );
        let reason = game(&error).expect("serde_json 有英文原文");
        assert!(!reason.is_empty());
        assert!(reason.is_ascii(), "{reason}");
    }
}
