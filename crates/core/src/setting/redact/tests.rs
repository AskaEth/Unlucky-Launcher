use super::*;
use crate::setting::keys::launcher_schema;
use serde_json::json;

fn sanitize(text: &str) -> String {
    String::from_utf8(sanitize_backup(text.as_bytes(), &launcher_schema())).expect("UTF-8 备份")
}

/// 解析不了的文件也要抹（这是备份最常见的来源）：值换成占位符，别的字节一个不动。
#[test]
fn an_unparseable_backup_still_loses_its_credentials() {
    let corrupt = r#"{"ai":{"api_key":"sk-live-123"},"download":{"concurrency":8},"#;
    let sanitized = sanitize(corrupt);
    assert!(!sanitized.contains("sk-live-123"), "{sanitized}");
    assert!(
        sanitized.contains(r#""api_key":"<redacted>""#),
        "占位符要留在原位: {sanitized}"
    );
    assert!(
        sanitized.contains(r#""concurrency":8"#),
        "非敏感值原样照抄（备份还要能读）: {sanitized}"
    );
}

/// 坏文件里的代理地址：只打掉口令，主机 / 端口留在备份里（回滚要它）。
#[test]
fn an_unparseable_backup_masks_only_the_proxy_password() {
    let corrupt = r#"{"download":{"proxy_url":"http://user:p@ss@127.0.0.1:7890","concurrency":8},"#;
    let sanitized = sanitize(corrupt);
    assert!(!sanitized.contains("p@ss"), "口令漏了: {sanitized}");
    assert!(
        sanitized.contains(r#""proxy_url":"http://user:***@127.0.0.1:7890""#),
        "主机 / 端口 / 用户名要留下: {sanitized}"
    );
}

/// 文本扫要认 JSON 的转义：值里的 `\"` 不能被当成字符串结尾，否则只抹半截。
#[test]
fn text_scan_honours_escaped_quotes_in_the_value() {
    let corrupt = r#"{"token": "abc\"def", "other": "keep"}"#;
    let sanitized = sanitize(corrupt);
    assert!(!sanitized.contains("abc"), "{sanitized}");
    assert!(
        sanitized.contains(r#""token": "<redacted>""#),
        "{sanitized}"
    );
    assert!(sanitized.contains(r#""other": "keep""#), "{sanitized}");
}

/// 未收尾的字符串不让扫描器 panic：抹不掉的尾巴原样留着。
#[test]
fn an_unterminated_tail_is_left_alone() {
    let corrupt = r#"{"api_key": "sk-live-"#;
    let sanitized = sanitize(corrupt);
    assert!(!sanitized.contains("sk-live-"), "{sanitized}");
}

/// 能解析的备份：schema 声明的凭据键 + 名字网都生效，High 但非凭据的键（`ai.provider`）不动。
#[test]
fn a_parseable_backup_keeps_everything_except_credentials() {
    let raw = json!({
        "ai": {
            "api_key": "sk-live-1",
            "base_url": "https://user:pw@relay.example/v1",
            "provider": "anthropic"
        },
        "download": { "proxy_url": "http://user:p@ss@127.0.0.1:7890", "concurrency": 32 },
        "online": { "curseforge": { "api_key": "cf-2" } },
        "agent": { "mcp": { "token": "mcp-3" } },
        "from_the_future": { "access_token": "future-4", "mode": "x" }
    })
    .to_string();
    let sanitized = sanitize(&raw);
    let value: Value = serde_json::from_str(&sanitized).expect("备份仍是合法 JSON");
    assert_eq!(value["ai"]["api_key"], json!(REDACTED));
    assert_eq!(value["online"]["curseforge"]["api_key"], json!(REDACTED));
    assert_eq!(value["agent"]["mcp"]["token"], json!(REDACTED));
    assert_eq!(
        value["ai"]["base_url"],
        json!("https://user:***@relay.example/v1"),
        "端点地址只打掉口令（路径留给回滚）"
    );
    assert_eq!(
        value["download"]["proxy_url"],
        json!("http://user:***@127.0.0.1:7890")
    );
    assert_eq!(
        value["from_the_future"]["access_token"],
        json!(REDACTED),
        "名字网要管住 schema 不认识的子树"
    );
    assert_eq!(value["from_the_future"]["mode"], json!("x"));
    assert_eq!(value["ai"]["provider"], json!("anthropic"));
    assert_eq!(value["download"]["concurrency"], json!(32));
    for leaked in ["sk-live-1", "cf-2", "mcp-3", "future-4", "pw@", "p@ss@"] {
        assert!(
            !sanitized.contains(leaked),
            "凭据漏了 {leaked}: {sanitized}"
        );
    }
}

/// 声明式那张网不靠名字：把 `secret` 标在随便一个键上也照样抹。
#[test]
fn a_declared_secret_is_redacted_whatever_its_name() {
    use crate::setting::catalog::SettingSchema;
    use crate::setting::schema::{SchemaId, SchemaVersion};
    use crate::setting::spec::{AiPolicy, SettingSpec};

    let schema = SettingSchema::new(SchemaId::LAUNCHER, SchemaVersion::new(1, 0, 0))
        .with(SettingSpec::text("weird.thing", "", 32, AiPolicy::silent(), "测试键").secret());
    let bytes = sanitize_backup(br#"{"weird":{"thing":"not-a-known-name"}}"#, &schema);
    let text = String::from_utf8(bytes).expect("UTF-8");
    assert_eq!(
        text,
        serde_json::to_string_pretty(&json!({"weird":{"thing":REDACTED}})).expect("JSON")
    );
}

/// 「已抹过」的判据：整值占位符 / userinfo 口令 `***` 都认；真口令与无口令地址都不认。
#[test]
fn redaction_marks_are_recognised_per_kind() {
    for value in ["<redacted>", "<redacted>"] {
        assert!(looks_redacted(&json!(value), SecretKind::Value));
    }
    for value in ["sk-live", "", "<redacted"] {
        assert!(!looks_redacted(&json!(value), SecretKind::Value));
    }
    assert!(looks_redacted(
        &json!("http://user:***@127.0.0.1:7890"),
        SecretKind::UrlUserinfo
    ));
    for value in [
        "http://user:real@127.0.0.1:7890",
        "http://127.0.0.1:7890",
        "http://user@127.0.0.1:7890",
        "http://127.0.0.1:7890/a:***@b",
        "",
    ] {
        assert!(
            !looks_redacted(&json!(value), SecretKind::UrlUserinfo),
            "{value} 不是抹过的"
        );
    }
    assert!(
        !looks_redacted(&json!(42), SecretKind::Value),
        "非字符串不认"
    );
}

/// 自己的口令探测与 `redact_proxy_url` 的切分**不许漂**：抹了谁、留在哪，两边同一份判断。
#[test]
fn the_password_probe_agrees_with_the_redactor() {
    for url in [
        "http://user:pw@127.0.0.1:7890",
        "http://user:p@ss@127.0.0.1:7890",
        "http://user:***@127.0.0.1:7890",
        "http://user@127.0.0.1:7890",
        "http://127.0.0.1:7890",
        "127.0.0.1:7890",
        "http://127.0.0.1:7890/a:b@c",
        "",
    ] {
        let masked = redact_proxy_url(url);
        let probe = url_password(url);
        assert_eq!(
            probe.is_some() && probe != Some(MASKED_PASSWORD),
            masked != url,
            "{url}: 探测说 {:?}，脱敏说 {masked}",
            probe
        );
    }
}
