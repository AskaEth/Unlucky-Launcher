//! M685：设置页写盘 / 类型转换与自更新开关的稳定码 → 目录 `Key`。
//!
//! 码定义在 `unlucky_presenter::dto::settings_reasons`（字符串常量）；这里只负责「这个码用哪条
//! 译文」。段位与 `content::TABLE` / `install::TABLE` 同形，由父模块 [`super::table`] 串成一条序列。

use unlucky_i18n::Key;
use unlucky_presenter::dto::{
    SETTING_BOOL_REQUIRED_CODE, SETTING_FLOAT_REQUIRED_CODE, SETTING_INT_REQUIRED_CODE,
    SETTING_REGION_CACHE_CLEAR_FAILED_CODE, SETTING_SAVE_FAILED_CODE, SETTING_WRITE_FAILED_CODE,
    UPDATE_AUTO_CHECK_NOT_SAVED_CODE, UPDATE_AUTO_CHECK_WRITE_REFUSED_CODE,
    UPDATE_CONFIG_WRITE_FAILED_CODE,
};

/// 设置 / 自更新失败（M685）的接线表。
pub(super) const TABLE: &[(&str, Key)] = &[
    (SETTING_WRITE_FAILED_CODE, Key::SettingWriteFailed),
    (SETTING_SAVE_FAILED_CODE, Key::SettingSaveFailed),
    (SETTING_BOOL_REQUIRED_CODE, Key::SettingValueBoolRequired),
    (SETTING_INT_REQUIRED_CODE, Key::SettingValueIntRequired),
    (SETTING_FLOAT_REQUIRED_CODE, Key::SettingValueFloatRequired),
    (
        SETTING_REGION_CACHE_CLEAR_FAILED_CODE,
        Key::SettingRegionCacheClearFailed,
    ),
    (
        UPDATE_AUTO_CHECK_WRITE_REFUSED_CODE,
        Key::UpdateAutoCheckWriteRefused,
    ),
    (
        UPDATE_AUTO_CHECK_NOT_SAVED_CODE,
        Key::UpdateAutoCheckNotSaved,
    ),
    (
        UPDATE_CONFIG_WRITE_FAILED_CODE,
        Key::UpdateConfigWriteFailed,
    ),
];
