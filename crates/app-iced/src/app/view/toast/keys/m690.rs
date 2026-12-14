//! M690：打开目录 / 启动参数校验 / 存档失败的稳定码 → 目录 `Key`。
//!
//! 码定义在 presenter 的 `dto::host_reasons`（`OPEN_DIR_*`）/ `dto::launch_args_reasons` /
//! `dto::saves_reasons`；这里只负责「这个码用哪条译文」。段位与 `versions::TABLE` /
//! `startup_net::TABLE` 同形，由父模块 [`super::table`] 串成一条序列。
//!
//! `toast::OPEN_FOLDER_FAILED_CODE`（旧外层句）仍留在父模块的 [`super::TABLE`]：它是**退役码**
//! （M690 起没有生产者），条目保留只为老事件 / 老的已序列化 Toast 还能画出来。

use unlucky_i18n::Key;
use unlucky_presenter::dto::{
    LAUNCH_ARGS_BACKEND_UNKNOWN_CODE, LAUNCH_ARGS_CONFIG_WRITE_FAILED_CODE,
    LAUNCH_ARGS_INSTANCE_FAILED_CODE, LAUNCH_ARGS_MEMORY_NOT_INTEGER_CODE,
    LAUNCH_ARGS_MEMORY_OUT_OF_RANGE_CODE, OPEN_DIR_LAUNCH_FAILED_CODE, OPEN_DIR_MISSING_CODE,
    OPEN_DIR_NOT_A_DIRECTORY_CODE, SAVES_FS_FAILURE_CODE, SAVES_INSTANCE_UNAVAILABLE_CODE,
};

/// 打开目录 / 启动参数 / 存档失败的接线表（M690）。
pub(super) const TABLE: &[(&str, Key)] = &[
    (OPEN_DIR_MISSING_CODE, Key::ToastOpenDirMissing),
    (
        OPEN_DIR_NOT_A_DIRECTORY_CODE,
        Key::ToastOpenDirNotADirectory,
    ),
    (OPEN_DIR_LAUNCH_FAILED_CODE, Key::ToastOpenDirLaunchFailed),
    (
        LAUNCH_ARGS_MEMORY_NOT_INTEGER_CODE,
        Key::ToastLaunchArgsMemoryNotInteger,
    ),
    (
        LAUNCH_ARGS_MEMORY_OUT_OF_RANGE_CODE,
        Key::ToastLaunchArgsMemoryOutOfRange,
    ),
    (
        LAUNCH_ARGS_BACKEND_UNKNOWN_CODE,
        Key::ToastLaunchArgsBackendUnknown,
    ),
    (
        LAUNCH_ARGS_CONFIG_WRITE_FAILED_CODE,
        Key::ToastLaunchArgsConfigWriteFailed,
    ),
    (
        LAUNCH_ARGS_INSTANCE_FAILED_CODE,
        Key::ToastLaunchArgsInstanceFailed,
    ),
    (
        SAVES_INSTANCE_UNAVAILABLE_CODE,
        Key::ToastSavesInstanceUnavailable,
    ),
    (SAVES_FS_FAILURE_CODE, Key::ToastSavesFsFailure),
];
