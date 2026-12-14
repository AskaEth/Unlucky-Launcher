//! M681：启动失败详情（`dto::launch_failure_reasons` 的 15 条码）的 **args 夹具**。
//!
//! 从 `args_guard.rs` 拆出：那边在 M679 之后只剩 30 行余量，15 条夹具塞不进去（400 行硬线）。
//! 判据本身仍在 [`super::args_guard_extra`]（夹具逐码覆盖 / 诊断参数语言中立 / 英文渲染干净），
//! 这里只有数据。
//!
//! 夹具值的选择口径与既有表一致：诊断参数（`error` / `count` / `path`）写语言中立的机器文本；
//! `name` / `key` 是用户数据（账户显示名 / 用户输入的账户 key），这里用 ASCII 值——它们的运行时
//! 值可能是中文，守卫抓的是「夹具与模板」，不是生产运行时的字符串（见 `args_guard.rs` 的
//! 「抓不住什么」）。

use unlucky_presenter::dto::{
    LAUNCH_FAILURE_ACCOUNTS_AMBIGUOUS_CODE, LAUNCH_FAILURE_ACCOUNT_NOT_FOUND_CODE,
    LAUNCH_FAILURE_AUTHLIB_CREDENTIALS_MISSING_CODE, LAUNCH_FAILURE_AUTHLIB_IDENTITY_CONVERT_CODE,
    LAUNCH_FAILURE_INHERITANCE_CODE, LAUNCH_FAILURE_INSTANCE_CONFIG_CODE,
    LAUNCH_FAILURE_ISOLATION_CODE, LAUNCH_FAILURE_MANIFEST_PARSE_CODE,
    LAUNCH_FAILURE_MANIFEST_READ_CODE, LAUNCH_FAILURE_MS_CREDENTIALS_MISSING_CODE,
    LAUNCH_FAILURE_MS_IDENTITY_CONVERT_CODE, LAUNCH_FAILURE_MS_TOKEN_REFRESH_CODE,
    LAUNCH_FAILURE_MS_UNAVAILABLE_CODE, LAUNCH_FAILURE_OFFLINE_PARSE_CODE,
    LAUNCH_FAILURE_SPAWN_CODE,
};

/// 每个码的**真实参数名 + 夹具值**（顺序同 `catalog/toast.rs` 链尾的声明顺序）。
pub(super) const LAUNCH_FIXTURES: &[(&str, &[(&str, &str)])] = &[
    (
        LAUNCH_FAILURE_ACCOUNT_NOT_FOUND_CODE,
        &[("key", "steve@example.com")],
    ),
    (LAUNCH_FAILURE_ACCOUNTS_AMBIGUOUS_CODE, &[("count", "3")]),
    (
        LAUNCH_FAILURE_OFFLINE_PARSE_CODE,
        &[("error", "invalid offline name")],
    ),
    (
        LAUNCH_FAILURE_MS_CREDENTIALS_MISSING_CODE,
        &[("name", "Steve")],
    ),
    (
        LAUNCH_FAILURE_MS_UNAVAILABLE_CODE,
        &[("error", "ULL_MSA_CLIENT_ID is not set")],
    ),
    (
        LAUNCH_FAILURE_MS_TOKEN_REFRESH_CODE,
        &[("error", "invalid_grant (AADSTS70000)")],
    ),
    (
        LAUNCH_FAILURE_MS_IDENTITY_CONVERT_CODE,
        &[("error", "missing profile name")],
    ),
    (
        LAUNCH_FAILURE_AUTHLIB_CREDENTIALS_MISSING_CODE,
        &[("name", "Alex")],
    ),
    (
        LAUNCH_FAILURE_AUTHLIB_IDENTITY_CONVERT_CODE,
        &[("error", "missing access token")],
    ),
    (
        LAUNCH_FAILURE_MANIFEST_READ_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1/1.20.1.json"),
            // 生产走 `core::setting::error::io_reason`（`kind (os error N)`），不是 `io::Error`
            // 的本地化 `Display`。这里钉的正是 `io::Error::from_raw_os_error(2)` 经 `io_reason`
            // 的产物；中文 Windows 上旧写法会得到「系统找不到指定的文件。 (os error 2)」。
            ("error", "entity not found (os error 2)"),
        ],
    ),
    (
        LAUNCH_FAILURE_MANIFEST_PARSE_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1/1.20.1.json"),
            ("error", "expected value at line 1 column 1"),
        ],
    ),
    (
        LAUNCH_FAILURE_INHERITANCE_CODE,
        &[("error", "missing parent version 1.20")],
    ),
    (
        LAUNCH_FAILURE_INSTANCE_CONFIG_CODE,
        &[("error", "permission denied (os error 5)")],
    ),
    (
        LAUNCH_FAILURE_ISOLATION_CODE,
        &[("error", "the isolation mode is not usable")],
    ),
    (
        LAUNCH_FAILURE_SPAWN_CODE,
        &[(
            "error",
            "The system cannot find the file specified. (os error 2)",
        )],
    ),
];
