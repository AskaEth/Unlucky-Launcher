//! M684：版本安装（`dto::install_reasons` 的 27 条码）的 **args 夹具**。
//!
//! 从 `args_guard_content.rs` 的同一条纪律拆出（那边只装内容安装的 22 条）：这里只有数据，
//! 判据仍在 [`super::args_guard_extra`]（夹具逐码覆盖 / 诊断参数语言中立 / 英文渲染干净）。
//!
//! 夹具值口径与既有表一致：计数 / 版本 id / 路径 / 处理器坐标等写语言中立的机器文本。
//! `{error}` / `{message}` / `{hint}` 在生产里是 core / io 的原话（可能是中文），夹具写英文——
//! 守卫抓的是「夹具与模板」，不是运行时字符串。

use unlucky_presenter::dto::{
    INSTALL_CANCELLED_CODE, INSTALL_ERROR_CODE, INSTALL_ERROR_HINT_CODE, INSTALL_FINISHED_CODE,
    INSTALL_INCOMPLETE_CODE, INSTALL_JAVA_MISSING_CODE, INSTALL_LIBRARIES_FAILED_CODE,
    INSTALL_LOG_HINT_CODE, INSTALL_METADATA_MISSING_CODE, INSTALL_METER_LOCK_CODE,
    INSTALL_NO_VERSION_CODE, INSTALL_PLAN_INCOMPLETE_CODE, INSTALL_PROCESSORS_DONE_CODE,
    INSTALL_PROCESSORS_ERROR_CODE, INSTALL_PROCESSORS_ERROR_HINT_CODE,
    INSTALL_PROCESSORS_LIBRARIES_CODE, INSTALL_PROCESSORS_PLANNING_CODE,
    INSTALL_PROCESSORS_RUNNING_CODE, INSTALL_PROCESSORS_STEP_CODE,
    INSTALL_PROCESSORS_STEP_SKIPPED_CODE, INSTALL_REGISTER_FAILED_CODE,
    INSTALL_STAGE_DOWNLOADING_CODE, INSTALL_STAGE_LOADER_DOWNLOADING_CODE,
    INSTALL_STAGE_PLANNING_CODE, INSTALL_STAGE_REGISTERING_CODE, INSTALL_UNKNOWN_LOADER_CODE,
    INSTALL_UNSUPPORTED_LOADER_CODE,
};

/// 每个码的**真实参数名 + 夹具值**（顺序同 `catalog/toast.rs` 链尾的声明顺序）。
pub(super) const INSTALL_FIXTURES: &[(&str, &[(&str, &str)])] = &[
    (INSTALL_CANCELLED_CODE, &[]),
    (INSTALL_NO_VERSION_CODE, &[]),
    (INSTALL_UNSUPPORTED_LOADER_CODE, &[("loader", "OptiFine")]),
    (INSTALL_METER_LOCK_CODE, &[]),
    (INSTALL_STAGE_PLANNING_CODE, &[]),
    (INSTALL_STAGE_REGISTERING_CODE, &[]),
    (
        INSTALL_FINISHED_CODE,
        &[("name", "survival"), ("loader", "Fabric 0.16.5")],
    ),
    (
        INSTALL_REGISTER_FAILED_CODE,
        &[("error", "profiles.json is not writable (os error 13)")],
    ),
    (INSTALL_ERROR_CODE, &[("error", "network unreachable")]),
    (
        INSTALL_ERROR_HINT_CODE,
        &[
            ("error", "network unreachable"),
            ("hint", "check the mirror settings"),
        ],
    ),
    (
        INSTALL_INCOMPLETE_CODE,
        &[
            ("failed", "2"),
            ("total", "10"),
            ("details", "a.jar: timeout, b.jar: 404"),
        ],
    ),
    (
        INSTALL_LOG_HINT_CODE,
        &[("path", "C:/ULL/logs/install.log")],
    ),
    (
        INSTALL_PLAN_INCOMPLETE_CODE,
        &[
            ("version", "1.20.1"),
            ("warnings", "asset index is missing"),
        ],
    ),
    (INSTALL_STAGE_DOWNLOADING_CODE, &[("count", "30")]),
    (INSTALL_UNKNOWN_LOADER_CODE, &[("loader", "OptiFine")]),
    (INSTALL_STAGE_LOADER_DOWNLOADING_CODE, &[("count", "29")]),
    (INSTALL_PROCESSORS_PLANNING_CODE, &[]),
    (INSTALL_PROCESSORS_LIBRARIES_CODE, &[("count", "36")]),
    (
        INSTALL_PROCESSORS_RUNNING_CODE,
        &[("total", "12"), ("java", "Java 21 · managed")],
    ),
    (
        INSTALL_PROCESSORS_DONE_CODE,
        &[("executed", "10"), ("skipped", "2")],
    ),
    (
        INSTALL_PROCESSORS_STEP_CODE,
        &[
            ("index", "3"),
            ("total", "9"),
            ("label", "net.minecraftforge:installertools:1.3.0"),
            ("ms", "1234"),
        ],
    ),
    (
        INSTALL_PROCESSORS_STEP_SKIPPED_CODE,
        &[
            ("index", "3"),
            ("total", "9"),
            ("label", "net.minecraftforge:installertools:1.3.0"),
        ],
    ),
    (
        INSTALL_PROCESSORS_ERROR_CODE,
        &[
            ("message", "process exited with code 1"),
            ("kind", "processor_failed"),
        ],
    ),
    (
        INSTALL_PROCESSORS_ERROR_HINT_CODE,
        &[
            ("message", "process exited with code 1"),
            ("kind", "processor_failed"),
            ("hint", "check the Java version"),
        ],
    ),
    (
        INSTALL_JAVA_MISSING_CODE,
        &[("required", "Java 21+"), ("managed", "C:/ULL/java")],
    ),
    (
        INSTALL_LIBRARIES_FAILED_CODE,
        &[
            ("failed", "2"),
            ("total", "36"),
            ("details", "a.jar: timeout, b.jar: 404"),
        ],
    ),
    (
        INSTALL_METADATA_MISSING_CODE,
        &[("loader", "Forge"), ("version", "1.20.1-forge-47.2.0")],
    ),
];
