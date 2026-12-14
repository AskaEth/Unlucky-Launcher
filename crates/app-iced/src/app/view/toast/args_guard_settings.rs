//! M685：设置 / 自更新失败的 args 夹具（9 条码）。
//!
//! 判据仍在 [`super::args_guard_extra`]（夹具逐码覆盖 / 诊断参数语言中立 / 英文渲染干净）；
//! 这里只有数据。`{key}` / `{value}` 是配置键与用户输入（ASCII 夹具），`{path}` 在用户数据白名单里。

use unlucky_presenter::dto::{
    SETTING_BOOL_REQUIRED_CODE, SETTING_FLOAT_REQUIRED_CODE, SETTING_INT_REQUIRED_CODE,
    SETTING_REGION_CACHE_CLEAR_FAILED_CODE, SETTING_SAVE_FAILED_CODE, SETTING_WRITE_FAILED_CODE,
    UPDATE_AUTO_CHECK_NOT_SAVED_CODE, UPDATE_AUTO_CHECK_WRITE_REFUSED_CODE,
    UPDATE_CONFIG_WRITE_FAILED_CODE,
};

pub(super) const SETTINGS_FIXTURES: &[(&str, &[(&str, &str)])] = &[
    (
        SETTING_WRITE_FAILED_CODE,
        &[
            ("key", "ai.model"),
            ("error", "permission denied (os error 5)"),
        ],
    ),
    (
        SETTING_SAVE_FAILED_CODE,
        &[("error", "disk full (os error 112)")],
    ),
    (
        SETTING_BOOL_REQUIRED_CODE,
        &[("key", "download.gh_proxy"), ("value", "maybe")],
    ),
    (
        SETTING_INT_REQUIRED_CODE,
        &[("key", "download.concurrency"), ("value", "many")],
    ),
    (
        SETTING_FLOAT_REQUIRED_CODE,
        &[("key", "ui.scale"), ("value", "big")],
    ),
    (
        SETTING_REGION_CACHE_CLEAR_FAILED_CODE,
        &[("error", "permission denied (os error 5)")],
    ),
    (
        UPDATE_AUTO_CHECK_WRITE_REFUSED_CODE,
        &[("error", "permission denied (os error 5)")],
    ),
    (UPDATE_AUTO_CHECK_NOT_SAVED_CODE, &[]),
    (
        UPDATE_CONFIG_WRITE_FAILED_CODE,
        &[
            ("path", "D:/ULL/.ULL/config/launcher.json"),
            ("error", "permission denied (os error 5)"),
        ],
    ),
];
