//! M685：设置写入 / 类型转换失败的三条码 + `Save` 失败的码与参数（presenter 侧）。
//!
//! 这里守的是**构造点**（码是什么、参数名是什么、诊断值语言中立）；「中文渲染是否逐字等于改前
//! 那句」在 app-iced 的 `view/toast/settings_render.rs`（那个 crate 才有 i18n）。

use std::path::PathBuf;

use unlucky_core::setting::error::SettingError;

use super::*;
use crate::dto::{
    SETTING_BOOL_REQUIRED_CODE, SETTING_FLOAT_REQUIRED_CODE, SETTING_INT_REQUIRED_CODE,
    SETTING_REGION_CACHE_CLEAR_FAILED_CODE, SETTING_SAVE_FAILED_CODE, SETTING_WRITE_FAILED_CODE,
};

// errno 是平台相关的：Windows 的 5 是 ERROR_ACCESS_DENIED；Unix 的 5 是 EIO，权限拒绝是 13。
#[cfg(windows)]
const PERMISSION_DENIED_ERRNO: i32 = 5;
#[cfg(unix)]
const PERMISSION_DENIED_ERRNO: i32 = 13;

/// `args` 的 `(名字, 值)` 序列与给定期望逐字相等；**期望值本身无 CJK**时实际值也不许有。
///
/// `ReadOnly` / `Unreadable` 这类变体的 `machine()` 退回旧中文 `Display`（P2-1 的已知缺口），
/// 它们的那条用例把中文写进期望值，于是这里只负责逐字相等，不再重复判红。
fn assert_args(reason: &Reason, code: &str, expected: &[(&str, &str)]) {
    assert_eq!(reason.code.as_deref(), Some(code), "码不对");
    let got: Vec<(&str, &str)> = reason
        .args
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    assert_eq!(got, expected, "{code} 的参数名 / 值变了");
    let is_cjk = |text: &str| {
        text.chars()
            .any(|ch| matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF))
    };
    for ((name, value), (_, wanted)) in got.iter().zip(expected) {
        if *name == "error" && !is_cjk(wanted) {
            assert!(!is_cjk(value), "{code} 的 {{error}} 里还有 CJK：{value}");
        }
    }
}

#[test]
fn type_conversion_failures_carry_key_and_value() {
    for (key, value, code) in [
        ("agent.mcp.enabled", "maybe", SETTING_BOOL_REQUIRED_CODE),
        ("download.concurrency", "many", SETTING_INT_REQUIRED_CODE),
        ("ui.scale", "big", SETTING_FLOAT_REQUIRED_CODE),
    ] {
        let reason = parse_value(key, value).expect_err("这几档都不是合法输入");
        assert_args(&reason, code, &[("key", key), ("value", value)]);
    }
}

#[test]
fn set_rejection_carries_the_key_and_a_language_neutral_error() {
    let error = SettingError::InvalidValue {
        key: "download.concurrency".to_string(),
        reason: "999 超出范围 [1, 256]".to_string(),
        neutral_reason: Some("999 out of range [1, 256]".to_string()),
    };
    let reason = write_failed("download.concurrency", &error);
    assert_args(
        &reason,
        SETTING_WRITE_FAILED_CODE,
        &[
            ("key", "download.concurrency"),
            ("error", "999 out of range [1, 256]"),
        ],
    );
    assert_eq!(
        reason.prose, SETTING_WRITE_FAILED_CODE,
        "prose 落码本身（认不出时能 grep）"
    );
}

#[test]
fn io_errors_in_the_wrapper_are_rendered_as_kind_plus_errno() {
    let error = SettingError::Io {
        path: PathBuf::from("/tmp/launcher.json"),
        source: std::io::Error::from_raw_os_error(PERMISSION_DENIED_ERRNO),
    };
    let reason = write_failed("ai.model", &error);
    let expected = format!("permission denied (os error {PERMISSION_DENIED_ERRNO})");
    assert_args(
        &reason,
        SETTING_WRITE_FAILED_CODE,
        &[("key", "ai.model"), ("error", expected.as_str())],
    );
}

#[test]
fn save_failure_falls_back_to_display_for_non_neutral_variants() {
    let error = SettingError::ReadOnly {
        path: PathBuf::from("/tmp/launcher.json"),
    };
    let reason = save_failed(&error);
    // P2-1：ReadOnly 不做英文中立化，退回旧中文 Display（不是 `码 name=value` 机器串）。
    assert_eq!(error.machine(), error.to_string());
    assert_args(
        &reason,
        SETTING_SAVE_FAILED_CODE,
        &[("error", "文件只读，拒绝保存: /tmp/launcher.json")],
    );
}

#[test]
fn region_cache_failure_uses_the_shared_io_reason() {
    let error = std::io::Error::from_raw_os_error(PERMISSION_DENIED_ERRNO);
    let reason = region_cache_failed(&error);
    let expected = format!("permission denied (os error {PERMISSION_DENIED_ERRNO})");
    assert_args(
        &reason,
        SETTING_REGION_CACHE_CLEAR_FAILED_CODE,
        &[("error", expected.as_str())],
    );
}
