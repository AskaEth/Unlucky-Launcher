//! K6a：启动失败链 core 稳定码 + 身份五分支的 **args 夹具**。
//!
//! 从 `args_guard_launch.rs` 再拆一份：那边是 M681 的 15 条老码，这里只放 K6a 的 28 条
//! （装配 6 + 启动 5 + natives 3 + 游戏 6 + 身份 5 + M712 缺参码 1 + M713 字段级缺参码 2）。判据仍在 [`super::args_guard_extra`]。
//!
//! 夹具值口径与既有表一致：诊断参数（`reason` / `error` / `op` / `context`）写语言中立的机器文本；
//! `path` / `instance` 是用户数据，这里用 ASCII 值即可。

use unlucky_core::game::GameError;
use unlucky_core::launch::error::{AssemblyError, LaunchError};
use unlucky_core::launch::natives::NativesError;
use unlucky_presenter::dto::{
    LAUNCH_IDENTITY_AUTHLIB_IDENTITY_CONVERT_CODE, LAUNCH_IDENTITY_MS_IDENTITY_CONVERT_CODE,
    LAUNCH_IDENTITY_MS_TOKEN_REFRESH_CODE, LAUNCH_IDENTITY_MS_UNAVAILABLE_CODE,
    LAUNCH_IDENTITY_OFFLINE_PARSE_CODE,
};

/// 每个码的**真实参数名 + 夹具值**（顺序同 `catalog/launch_failure.rs`）。
pub(crate) const LAUNCH_CORE_FIXTURES: &[(&str, &[(&str, &str)])] = &[
    (AssemblyError::CODE_MISSING_MAIN_CLASS, &[]),
    (AssemblyError::CODE_EMPTY_CLASSPATH, &[]),
    (AssemblyError::CODE_EMPTY_JAVA_PATH, &[]),
    (
        AssemblyError::CODE_MISSING_COMPONENTS,
        &[
            ("count", "2"),
            ("components", "org.lwjgl:lwjgl:3.3.1; com.example:lib:1.0"),
        ],
    ),
    (
        AssemblyError::CODE_MALFORMED_ARGUMENT,
        &[("entry", "-Dfoo="), ("reason", "the value is empty")],
    ),
    (AssemblyError::CODE_NATIVES_EXTRACTION, &[]),
    (
        LaunchError::CODE_IO,
        &[
            ("op", "create_session"),
            ("path", "D:/ULL/.minecraft/logs/sessions"),
            ("reason", "permission denied (os error 5)"),
        ],
    ),
    (
        LaunchError::CODE_SPAWN,
        &[
            ("program", "C:/Java/bin/java.exe"),
            (
                "reason",
                "The system cannot find the file specified. (os error 2)",
            ),
        ],
    ),
    (
        LaunchError::CODE_SESSION,
        &[
            ("path", "D:/ULL/.minecraft/logs/sessions/s.log"),
            ("reason", "trailing characters at line 1 column 2"),
        ],
    ),
    (
        LaunchError::CODE_KILL,
        &[("pid", "1234"), ("reason", "access denied (os error 5)")],
    ),
    (
        LaunchError::CODE_WATCHDOG,
        &[
            ("pid", "1234"),
            ("reason", "startup_timeout"),
            ("waited_ms", "120000"),
            ("limit_ms", "60000"),
            ("log_path", "D:/ULL/.minecraft/logs/sessions/s.log"),
        ],
    ),
    (NativesError::CODE_NO_DIR, &[]),
    (
        NativesError::CODE_IO,
        &[
            ("op", "extract"),
            ("path", "D:/ULL/.minecraft/versions/1.20.1/natives"),
            ("reason", "permission denied (os error 5)"),
        ],
    ),
    (
        NativesError::CODE_ZIP,
        &[
            ("path", "D:/ULL/.minecraft/libraries/natives.jar"),
            ("reason", "invalid Zip archive: bad"),
        ],
    ),
    (
        GameError::CODE_JSON,
        &[
            ("context", "version_manifest"),
            ("reason", "expected value at line 1 column 1"),
        ],
    ),
    (GameError::CODE_MISSING_VERSION_ID, &[]),
    (
        GameError::CODE_MISSING_PARENT,
        &[("parent", "1.20"), ("required_by", "1.20.1")],
    ),
    (
        GameError::CODE_CIRCULAR_INHERITANCE,
        &[("chain", "a -> b -> a")],
    ),
    (
        GameError::CODE_IO,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1"),
            ("reason", "disk full (os error 112)"),
        ],
    ),
    (
        GameError::CODE_CUSTOM_ISOLATION_WITHOUT_DIR,
        &[("instance", "my-world")],
    ),
    (LAUNCH_IDENTITY_OFFLINE_PARSE_CODE, &[("code", "malformed")]),
    (
        LAUNCH_IDENTITY_MS_UNAVAILABLE_CODE,
        &[("code", "unsupported")],
    ),
    (
        LAUNCH_IDENTITY_MS_TOKEN_REFRESH_CODE,
        &[("code", "network")],
    ),
    (
        LAUNCH_IDENTITY_MS_IDENTITY_CONVERT_CODE,
        &[("code", "malformed")],
    ),
    (
        LAUNCH_IDENTITY_AUTHLIB_IDENTITY_CONVERT_CODE,
        &[("code", "credential_expired")],
    ),
    // M712：缺参码没有参数（模板不含占位符）。
    (LaunchError::CODE_PATH_MISSING, &[]),
    // M713：字段级缺参码的模板不含对应占位符，但 `args()` 仍会交其余中立参数。
    (
        LaunchError::CODE_PROGRAM_MISSING,
        &[(
            "reason",
            "The system cannot find the file specified. (os error 2)",
        )],
    ),
    (
        LaunchError::CODE_LOG_MISSING,
        &[
            ("pid", "1234"),
            ("reason", "startup_timeout"),
            ("waited_ms", "120000"),
            ("limit_ms", "60000"),
        ],
    ),
];
