//! M685：自更新开关三条码的构造点（`update_state.rs` 私有）。
//!
//! 中文逐字渲染在 app-iced 的 `view/toast/settings_render.rs`；这里只钉码、参数名与诊断值语言中立。

use std::path::PathBuf;

use unlucky_core::setting::error::SettingError;

use super::*;
use crate::dto::{
    UPDATE_AUTO_CHECK_NOT_SAVED_CODE, UPDATE_AUTO_CHECK_WRITE_REFUSED_CODE,
    UPDATE_CONFIG_WRITE_FAILED_CODE,
};

// errno 是平台相关的：Windows 的 112 是 ERROR_DISK_FULL；Unix 的 28 是 ENOSPC。
#[cfg(windows)]
const STORAGE_FULL_ERRNO: i32 = 112;
#[cfg(unix)]
const STORAGE_FULL_ERRNO: i32 = 28;

fn args_of(reason: &Reason) -> Vec<(&str, &str)> {
    reason
        .args
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect()
}

#[test]
fn refusal_falls_back_to_display_for_non_neutral_variants() {
    let error = SettingError::ReadOnly {
        path: PathBuf::from("/tmp/launcher.json"),
    };
    let reason = auto_check_refused(&error);
    assert_eq!(
        reason.code.as_deref(),
        Some(UPDATE_AUTO_CHECK_WRITE_REFUSED_CODE)
    );
    // P2-1：ReadOnly 不做英文中立化，退回旧中文 Display（不是 `码 name=value` 机器串）。
    assert_eq!(
        args_of(&reason),
        vec![("error", "文件只读，拒绝保存: /tmp/launcher.json")]
    );
}

#[test]
fn the_skipped_save_has_no_arguments() {
    let reason = auto_check_not_saved();
    assert_eq!(
        reason.code.as_deref(),
        Some(UPDATE_AUTO_CHECK_NOT_SAVED_CODE)
    );
    assert!(reason.args.is_empty());
    assert_eq!(reason.prose, UPDATE_AUTO_CHECK_NOT_SAVED_CODE);
}

#[test]
fn config_write_failure_carries_path_and_error() {
    let error = SettingError::Io {
        path: PathBuf::from("/tmp/launcher.json"),
        source: std::io::Error::from_raw_os_error(STORAGE_FULL_ERRNO),
    };
    let reason = config_write_failed(
        std::path::Path::new("D:/ULL/.ULL/config/launcher.json"),
        &error,
    );
    assert_eq!(
        reason.code.as_deref(),
        Some(UPDATE_CONFIG_WRITE_FAILED_CODE)
    );
    let expected = format!("no storage space (os error {STORAGE_FULL_ERRNO})");
    assert_eq!(
        args_of(&reason),
        vec![
            ("path", "D:/ULL/.ULL/config/launcher.json"),
            ("error", expected.as_str()),
        ]
    );
}
