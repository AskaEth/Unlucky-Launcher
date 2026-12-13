//! `update_state` 失败码的构造点（M685 从 `update_state.rs` 搬出，守 400 行硬线）。

use crate::dto::{
    settings_reason, settings_reason_plain, Reason, UPDATE_AUTO_CHECK_NOT_SAVED_CODE,
    UPDATE_AUTO_CHECK_WRITE_REFUSED_CODE, UPDATE_CONFIG_WRITE_FAILED_CODE,
};

/// `update.auto_check` 被 schema / 只读文件拒绝：`{error}` 走 `machine()`（可中立的部分中立化，
/// `ReadOnly` 等其余变体退回 Display 中文）。
pub(super) fn auto_check_refused(error: &unlucky_core::setting::error::SettingError) -> Reason {
    settings_reason(
        UPDATE_AUTO_CHECK_WRITE_REFUSED_CODE,
        vec![("error", error.machine())],
    )
}

/// 保存被跳过、文件没落盘（无参数）。
pub(super) fn auto_check_not_saved() -> Reason {
    settings_reason_plain(UPDATE_AUTO_CHECK_NOT_SAVED_CODE)
}

/// 写主配置文件失败：`{path}` + `{error}`（同 `machine()` 口径，非中立变体退回 Display）。
pub(super) fn config_write_failed(
    path: &std::path::Path,
    error: &unlucky_core::setting::error::SettingError,
) -> Reason {
    settings_reason(
        UPDATE_CONFIG_WRITE_FAILED_CODE,
        vec![
            ("path", path.display().to_string()),
            ("error", error.machine()),
        ],
    )
}
