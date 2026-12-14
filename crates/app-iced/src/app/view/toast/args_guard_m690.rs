//! 守卫 A 的 M690 夹具：打开目录 / 启动参数校验 / 存档失败的 10 条码。
//!
//! 为什么单开一个文件：`args_guard.rs` 已 372 行，10 条夹具再加进去会越过 400 硬线。父模块的
//! [`super::args_guard`] 仍持有判据与用户数据白名单；这里只放数据。
//!
//! 参数口径：`{path}` 是用户机器上的路径（白名单），`{error}` / `{text}` / `{value}` 是诊断位；
//! 夹具值必须是语言中立串（含 CJK 即红）。存档那一格的诊断位是 `{reason}`（M709）。

use unlucky_presenter::dto::{
    LAUNCH_ARGS_BACKEND_UNKNOWN_CODE, LAUNCH_ARGS_CONFIG_WRITE_FAILED_CODE,
    LAUNCH_ARGS_INSTANCE_FAILED_CODE, LAUNCH_ARGS_MEMORY_NOT_INTEGER_CODE,
    LAUNCH_ARGS_MEMORY_OUT_OF_RANGE_CODE, OPEN_DIR_LAUNCH_FAILED_CODE, OPEN_DIR_MISSING_CODE,
    OPEN_DIR_NOT_A_DIRECTORY_CODE, SAVES_FS_FAILURE_CODE, SAVES_INSTANCE_UNAVAILABLE_CODE,
};

/// M690 每条码的**真实参数名 + 夹具值**。
pub(super) const M690_FIXTURES: &[(&str, &[(&str, &str)])] = &[
    (
        OPEN_DIR_MISSING_CODE,
        &[
            ("path", "D:/ULL/saves"),
            (
                "error",
                "The system cannot find the file specified. (os error 2)",
            ),
        ],
    ),
    (
        OPEN_DIR_NOT_A_DIRECTORY_CODE,
        &[("path", "D:/ULL/saves.zip")],
    ),
    (
        OPEN_DIR_LAUNCH_FAILED_CODE,
        &[
            ("program", "explorer"),
            ("error", "permission denied (os error 5)"),
        ],
    ),
    (LAUNCH_ARGS_MEMORY_NOT_INTEGER_CODE, &[("text", "4g")]),
    (
        LAUNCH_ARGS_MEMORY_OUT_OF_RANGE_CODE,
        &[("min", "256"), ("max", "65536"), ("value", "999999")],
    ),
    (
        LAUNCH_ARGS_BACKEND_UNKNOWN_CODE,
        &[("text", "metal"), ("options", "default / opengl / vulkan")],
    ),
    (
        LAUNCH_ARGS_CONFIG_WRITE_FAILED_CODE,
        &[("error", "disk full (os error 112)")],
    ),
    (
        LAUNCH_ARGS_INSTANCE_FAILED_CODE,
        &[("error", "the profile list is not valid JSON")],
    ),
    (SAVES_INSTANCE_UNAVAILABLE_CODE, &[("id", "gone")]),
    (
        SAVES_FS_FAILURE_CODE,
        &[
            ("path", "D:/ULL/saves"),
            ("reason", "permission denied (os error 5)"),
        ],
    ),
];
