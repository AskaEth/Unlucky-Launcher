//! M698：`AuthError::args()`（码沿用既有实现）与 `Display` 逐字不改。

use super::{xbox_hint, AuthError, ResponseDetail, XERR_ADD_FAMILY};

fn has_cjk(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF))
}

fn assert_neutral(code: &str, args: &[(&'static str, String)]) {
    for (name, value) in args {
        assert!(name.is_ascii(), "{code} 的键 {name} 不是 ASCII 占位符名");
        assert!(!has_cjk(value), "{code} 的 {{{name}}} 里还有 CJK：{value}");
    }
}

fn response() -> AuthError {
    AuthError::Response(Box::new(ResponseDetail {
        step: "login_with_xbox".to_string(),
        what: "Minecraft 登录被拒".to_string(),
        status: 403,
        content_type: Some("text/html".to_string()),
        kind: crate::auth::body::BodyKind::Html,
        server_message: None,
        digest: String::new(),
    }))
}

fn samples() -> Vec<AuthError> {
    vec![
        AuthError::Network {
            url: "https://login.example/x".to_string(),
            detail: "connection reset".to_string(),
        },
        AuthError::Timeout {
            what: "设备码授权".to_string(),
        },
        AuthError::Canceled,
        AuthError::CredentialExpired,
        AuthError::Denied {
            code: "invalid_grant".to_string(),
            description: "AADSTS70000: bad redirect".to_string(),
        },
        response(),
        AuthError::Xbox { code: 2148916238 },
        AuthError::Malformed("XBL 响应缺 Token".to_string()),
        AuthError::Store {
            path: "accounts/steve.json".to_string(),
            detail: "denied".to_string(),
        },
        AuthError::NotFound {
            account: "Steve".to_string(),
        },
        AuthError::Conflict {
            account: "Steve".to_string(),
        },
        AuthError::Unsupported("未配置 Azure client id".to_string()),
    ]
}

#[test]
fn codes_are_stable() {
    let codes: Vec<&str> = samples().iter().map(AuthError::code).collect();
    assert_eq!(
        codes,
        vec![
            "network",
            "timeout",
            "canceled",
            "credential_expired",
            "denied",
            // 粗分流层与 `Denied` 共用 `denied`。
            "denied",
            "xbox",
            "malformed",
            "store",
            "not_found",
            "conflict",
            "unsupported",
        ]
    );
}

#[test]
fn args_are_language_neutral() {
    for error in samples() {
        assert_neutral(error.code(), &error.args());
    }
}

#[test]
fn prose_fields_stay_out_of_args() {
    let denied = AuthError::Denied {
        code: "invalid_grant".to_string(),
        description: "AADSTS70000: bad redirect".to_string(),
    };
    assert_eq!(denied.args(), vec![("code", "invalid_grant".to_string())]);

    let timeout = AuthError::Timeout {
        what: "设备码授权".to_string(),
    };
    assert!(timeout.args().is_empty());

    let store = AuthError::Store {
        path: "accounts/steve.json".to_string(),
        detail: "写入被拒绝".to_string(),
    };
    assert_eq!(
        store.args(),
        vec![("path", "accounts/steve.json".to_string())]
    );

    let malformed = AuthError::Malformed("XBL 响应缺 Token".to_string());
    assert!(malformed.args().is_empty());
    let unsupported = AuthError::Unsupported("未配置 Azure client id".to_string());
    assert!(unsupported.args().is_empty());
}

#[test]
fn response_args_carry_the_diagnostic_shape() {
    assert_eq!(
        response().args(),
        vec![
            ("step", "login_with_xbox".to_string()),
            ("status", "403".to_string()),
            ("detail_code", "login_with_xbox_non_json".to_string()),
            ("content_type", "text/html".to_string()),
        ]
    );
}

#[test]
fn messages_carry_no_secret_shape() {
    let error = AuthError::Denied {
        code: "invalid_grant".to_string(),
        description: "AADSTS70000: bad redirect".to_string(),
    };
    assert!(error.message().contains("AADSTS70000"));
    assert!(AuthError::Xbox {
        code: XERR_ADD_FAMILY
    }
    .message()
    .contains("家庭组"));
    assert!(!xbox_hint(0).is_empty());
    assert!(AuthError::Xbox {
        code: XERR_ADD_FAMILY
    }
    .is_transient());
    assert!(!AuthError::Canceled.is_transient());
}

#[test]
fn response_shares_denied_coarse_code_but_has_its_own_detail_code() {
    let error = response();
    // 粗分流层向后兼容：仍是 `denied`；排障层才是细分码。
    assert_eq!(error.code(), "denied");
    assert_eq!(error.detail_code(), "login_with_xbox_non_json");
    assert!(error.is_transient(), "拦截页可以重试");
    assert_eq!(
        AuthError::Canceled.detail_code(),
        "canceled",
        "没有细分的错误回落到 code()"
    );
}

#[test]
fn display_is_unchanged() {
    let cases = [
        (
            AuthError::Network {
                url: "https://login.example/x".to_string(),
                detail: "connection reset".to_string(),
            },
            "网络请求失败（https://login.example/x）：connection reset",
        ),
        (
            AuthError::Timeout {
                what: "设备码授权".to_string(),
            },
            "等待超时：设备码授权",
        ),
        (AuthError::Canceled, "登录已取消"),
        (AuthError::CredentialExpired, "凭据已过期，需要重新登录"),
        (
            AuthError::Denied {
                code: "invalid_grant".to_string(),
                description: "bad redirect".to_string(),
            },
            "服务端拒绝（invalid_grant）：bad redirect",
        ),
        (
            response(),
            "Minecraft 登录被拒（HTTP 403，Content-Type: text/html）：响应非 JSON（可能网络拦截/网关页）；请检查网络或代理（关掉/换掉代理后再试，必要时用镜像方案）",
        ),
        (
            AuthError::Xbox { code: 2148916227 },
            "Xbox 授权失败（XErr 2148916227）：该微软账号已被 Xbox Live 封禁",
        ),
        (
            AuthError::Malformed("缺字段".to_string()),
            "响应不符合预期：缺字段",
        ),
        (
            AuthError::Store {
                path: "accounts/steve.json".to_string(),
                detail: "denied".to_string(),
            },
            "账户数据读写失败（accounts/steve.json）：denied",
        ),
        (
            AuthError::NotFound {
                account: "Steve".to_string(),
            },
            "找不到账户 `Steve`",
        ),
        (
            AuthError::Conflict {
                account: "Steve".to_string(),
            },
            "账户 `Steve` 已存在",
        ),
        (
            AuthError::Unsupported("未配置 Azure client id".to_string()),
            "未配置 Azure client id",
        ),
    ];
    for (error, expected) in cases {
        assert_eq!(error.to_string(), expected);
    }
}
