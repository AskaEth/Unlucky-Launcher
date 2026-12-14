//! M683：内容安装摘要（`dto::content_reasons` 的 21 条码）的 **args 夹具**。
//!
//! 从 `args_guard.rs` 拆出（那边已 386 行，21 条夹具塞不进去）。判据仍在
//! [`super::args_guard_extra`]（夹具逐码覆盖 / 诊断参数语言中立 / 英文渲染干净），这里只有数据。
//!
//! 夹具值口径与既有表一致：计数 / 项目键 / 路径等写语言中立的机器文本。`{message}` 在生产里
//! 是 core 的中文原话（与 M681 的 `{error}` 同一类），夹具写英文——守卫抓的是「夹具与模板」，
//! 不是运行时字符串（见 `args_guard.rs` 的「抓不住什么」）。

use unlucky_presenter::dto::{
    CONTENT_INSTALL_ALREADY_INSTALLED_CODE, CONTENT_INSTALL_CURSEFORGE_UNSUPPORTED_CODE,
    CONTENT_INSTALL_DEPENDENCY_LINE_CODE, CONTENT_INSTALL_DESCRIBE_CODE,
    CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE, CONTENT_INSTALL_DOWNLOAD_PLAN_CODE,
    CONTENT_INSTALL_FILE_CODE, CONTENT_INSTALL_INCOMPATIBLE_CODE, CONTENT_INSTALL_INSTALLED_CODE,
    CONTENT_INSTALL_INSTALLED_WITH_DEPS_CODE, CONTENT_INSTALL_KIND_UNSUPPORTED_CODE,
    CONTENT_INSTALL_MKDIR_FAILED_CODE, CONTENT_INSTALL_NOTHING_CODE,
    CONTENT_INSTALL_NOTHING_TO_DOWNLOAD_CODE, CONTENT_INSTALL_RETRY_ONLY_CODE,
    CONTENT_INSTALL_SKIPPED_CODE, CONTENT_INSTALL_SKIPPED_PRESENT_CODE,
    CONTENT_INSTALL_TRUNCATED_CODE, CONTENT_INSTALL_UNREACHABLE_CODE,
    CONTENT_INSTALL_UNRESOLVED_ITEM_CODE, CONTENT_INSTALL_UNRESOLVED_NOTE_CODE,
    CONTENT_INSTALL_VERSION_MISSING_CODE,
};

/// 每个码的**真实参数名 + 夹具值**（顺序同 `catalog/toast.rs` 链尾的声明顺序）。
pub(super) const CONTENT_FIXTURES: &[(&str, &[(&str, &str)])] = &[
    (CONTENT_INSTALL_INCOMPATIBLE_CODE, &[("count", "1")]),
    (CONTENT_INSTALL_UNREACHABLE_CODE, &[("count", "2")]),
    (CONTENT_INSTALL_ALREADY_INSTALLED_CODE, &[("count", "1")]),
    (CONTENT_INSTALL_SKIPPED_PRESENT_CODE, &[("count", "3")]),
    (
        CONTENT_INSTALL_TRUNCATED_CODE,
        &[("items", "P7dR8mSH, 1eAoo2KR")],
    ),
    (
        CONTENT_INSTALL_RETRY_ONLY_CODE,
        &[("count", "1"), ("items", "P7dR8mSH")],
    ),
    (
        CONTENT_INSTALL_DESCRIBE_CODE,
        &[("project", "P7dR8mSH"), ("message", "no matching version")],
    ),
    (
        CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE,
        &[
            ("project", "P7dR8mSH"),
            ("message", "no matching version"),
            ("required_by", "AANobbMI"),
        ],
    ),
    (
        CONTENT_INSTALL_VERSION_MISSING_CODE,
        &[("parent", "AANobbMI")],
    ),
    (
        CONTENT_INSTALL_UNRESOLVED_ITEM_CODE,
        &[("what", "ver-embedded"), ("parent", "AANobbMI")],
    ),
    (CONTENT_INSTALL_UNRESOLVED_NOTE_CODE, &[("count", "1")]),
    (CONTENT_INSTALL_NOTHING_CODE, &[]),
    (
        CONTENT_INSTALL_DEPENDENCY_LINE_CODE,
        &[("file", "fabric-api.jar"), ("required_by", "AANobbMI")],
    ),
    (CONTENT_INSTALL_INSTALLED_CODE, &[("count", "2")]),
    (
        CONTENT_INSTALL_INSTALLED_WITH_DEPS_CODE,
        &[("count", "2"), ("dependencies", "1")],
    ),
    (
        CONTENT_INSTALL_SKIPPED_CODE,
        &[("count", "1"), ("names", "yacl.jar")],
    ),
    (CONTENT_INSTALL_KIND_UNSUPPORTED_CODE, &[]),
    (
        CONTENT_INSTALL_MKDIR_FAILED_CODE,
        &[
            ("path", "D:/ULL/instances/x/mods"),
            ("error", "permission denied (os error 5)"),
        ],
    ),
    (CONTENT_INSTALL_CURSEFORGE_UNSUPPORTED_CODE, &[]),
    (CONTENT_INSTALL_NOTHING_TO_DOWNLOAD_CODE, &[]),
    (
        CONTENT_INSTALL_DOWNLOAD_PLAN_CODE,
        &[("count", "3"), ("dependencies", "1")],
    ),
    (CONTENT_INSTALL_FILE_CODE, &[("file", "sodium.jar")]),
];
