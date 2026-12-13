//! M692 + M712：整合包导入告警 / 致命失败（`dto::pack::import_reasons` 的 19 条码）的 **args 夹具**。
//!
//! 判据仍在 [`super::args_guard_extra`]（夹具逐码覆盖 / 诊断参数语言中立 / 英文渲染干净），
//! 这里只有数据。`{path}` / `{target}` 是用户机器上的路径（白名单），`{detail}` 是宿主侧诊断位，
//! 夹具值必须是语言中立串；core 的十类致命失败模板没有参数。
//!
//! `{reason}` / `{error}` 这类诊断参数**不出现**在这批模板里：core 的中文原话只留在 `prose`
//! （认不出码时的回退），不进参数通道。

use unlucky_presenter::dto::{
    IMPORT_BASELINE_PACK_MISMATCH_CODE, IMPORT_BASELINE_UNREADABLE_CODE, IMPORT_FATAL_FETCH_CODE,
    IMPORT_FATAL_INSTANCE_CODE, IMPORT_FATAL_INTEGRITY_CODE, IMPORT_FATAL_LOADER_CODE,
    IMPORT_FATAL_PACK_IO_CODE, IMPORT_FATAL_PACK_LIMITS_CODE, IMPORT_FATAL_PACK_METADATA_CODE,
    IMPORT_FATAL_PACK_SYMLINK_CODE, IMPORT_FATAL_PACK_TRAVERSAL_CODE,
    IMPORT_FATAL_PACK_UNSUPPORTED_CODE, IMPORT_HOST_CREATE_FAILED_CODE,
    IMPORT_HOST_INSTANCE_GONE_CODE, IMPORT_HOST_OCCUPIED_CODE, IMPORT_HOST_UNREADABLE_CODE,
    IMPORT_INSTANCE_BINDING_FAILED_CODE, IMPORT_INSTANCE_BOUND_CODE, IMPORT_PATH_MISSING_CODE,
};

/// 每个码的**真实参数名 + 夹具值**（顺序同 `catalog/pack_import.rs` 的声明顺序）。
pub(super) const PACK_IMPORT_FIXTURES: &[(&str, &[(&str, &str)])] = &[
    (
        IMPORT_BASELINE_UNREADABLE_CODE,
        &[("path", "C:/ULL/instances/Better MC/.ull/pack-baseline.json")],
    ),
    // M712：缺参码没有参数（模板不含占位符）。
    (IMPORT_PATH_MISSING_CODE, &[]),
    (IMPORT_BASELINE_PACK_MISMATCH_CODE, &[]),
    (
        IMPORT_INSTANCE_BOUND_CODE,
        &[("target", "C:/ULL/instances/Better MC")],
    ),
    (
        IMPORT_INSTANCE_BINDING_FAILED_CODE,
        &[("target", "C:/ULL/instances/Better MC")],
    ),
    (IMPORT_FATAL_PACK_UNSUPPORTED_CODE, &[]),
    (IMPORT_FATAL_PACK_METADATA_CODE, &[]),
    (IMPORT_FATAL_PACK_TRAVERSAL_CODE, &[]),
    (IMPORT_FATAL_PACK_SYMLINK_CODE, &[]),
    (IMPORT_FATAL_PACK_LIMITS_CODE, &[]),
    (IMPORT_FATAL_PACK_IO_CODE, &[]),
    (IMPORT_FATAL_INTEGRITY_CODE, &[]),
    (IMPORT_FATAL_FETCH_CODE, &[]),
    (IMPORT_FATAL_LOADER_CODE, &[]),
    (IMPORT_FATAL_INSTANCE_CODE, &[]),
    (
        IMPORT_HOST_OCCUPIED_CODE,
        &[("detail", "C:/ULL/instances/Better MC")],
    ),
    (
        IMPORT_HOST_UNREADABLE_CODE,
        &[("detail", "permission denied (os error 5)")],
    ),
    (
        IMPORT_HOST_CREATE_FAILED_CODE,
        &[(
            "detail",
            "the system cannot find the path specified (os error 3)",
        )],
    ),
    (
        IMPORT_HOST_INSTANCE_GONE_CODE,
        &[("detail", "instance not found: survival")],
    ),
];
