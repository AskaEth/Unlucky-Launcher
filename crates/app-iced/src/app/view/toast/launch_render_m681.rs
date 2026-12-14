//! M681 的 15 条启动失败老码的中 / 英关键片段（数据表；`launch_render.rs` 守 400 行）。
//!
//! 判据在父模块的两条用例里。

use super::Case;

pub(super) const M681_CASES: &[Case] = &[
    // ── M681 老码（15）
    (
        "launch.failure.account_not_found",
        "找不到账户 steve@example.com",
        "No such account: steve@example.com",
    ),
    (
        "launch.failure.accounts_ambiguous",
        "有 3 个账户",
        "There are 3 accounts",
    ),
    (
        "launch.failure.offline_parse",
        "离线账户解析失败：invalid offline name",
        "resolve the offline account: invalid offline name",
    ),
    (
        "launch.failure.ms_credentials_missing",
        "账户 Steve 的微软凭据缺失",
        "Microsoft credentials for account Steve",
    ),
    (
        "launch.failure.ms_unavailable",
        "微软登录不可用：ULL_MSA_CLIENT_ID is not set",
        "Microsoft sign-in is unavailable: ULL_MSA_CLIENT_ID",
    ),
    (
        "launch.failure.ms_token_refresh",
        "微软令牌刷新失败：invalid_grant",
        "refresh the Microsoft token: invalid_grant",
    ),
    (
        "launch.failure.ms_identity_convert",
        "微软身份转换失败：missing profile name",
        "convert the Microsoft identity: missing profile name",
    ),
    (
        "launch.failure.authlib_credentials_missing",
        "账户 Alex 的第三方凭据缺失",
        "third-party credentials for account Alex",
    ),
    (
        "launch.failure.authlib_identity_convert",
        "第三方身份转换失败：missing access token",
        "convert the third-party identity: missing access token",
    ),
    (
        "launch.failure.manifest_read",
        "1.20.1.json：entity not found (os error 2)",
        "read the version manifest",
    ),
    (
        "launch.failure.manifest_parse",
        "1.20.1.json：expected value at line 1 column 1",
        "parse the version manifest",
    ),
    (
        "launch.failure.inheritance",
        "missing parent version 1.20",
        "inheritance chain is broken",
    ),
    (
        "launch.failure.instance_config",
        "permission denied (os error 5)",
        "instance settings could not be read",
    ),
    (
        "launch.failure.isolation",
        "the isolation mode is not usable",
        "isolated game folder could not be prepared",
    ),
    (
        "launch.failure.spawn",
        "The system cannot find the file specified. (os error 2)",
        "game process could not be started",
    ),
];
