//! M640：备份的**次数**与**内容**（`Examination/18` P2：`backup_on_next_save` 不复位 ⇒ 每次 save
//! 多一份备份，且备份含 `ai.api_key` 明文）。
//!
//! 判据按「不泄露 > 能回滚」排：先钉次数（不能无限增长），再钉凭据不出现在备份里（整值 + 代理
//! 地址的 userinfo 口令），最后钉两件回滚上的事——非敏感设置照样能回滚，抹掉的凭据**不许冒充
//! 已配置**（M640 复审 p2-2）。

use serde_json::{json, Value};
use unlucky_core::setting::document::LoadProblem;
use unlucky_core::setting::keys::{launcher_schema, launcher_version};
use unlucky_core::setting::schema::{SchemaId, SchemaRef, SchemaVersion, SCHEMA_KEY};
use unlucky_core::setting::spec::SecretKind;
use unlucky_core::setting::store::SettingStore;

use crate::common::TempDir;

fn schema_url(version: SchemaVersion) -> String {
    SchemaRef::new(SchemaId::LAUNCHER, version).url()
}

fn backup_path(index: u32) -> String {
    format!("config/launcher.json.{index}")
}

fn read_json(temp: &TempDir, name: &str) -> Value {
    serde_json::from_str(&temp.read(name)).expect("合法 JSON")
}

/// 坏文件只备份**一次**：`backup_on_next_save` 在写成功后必须复位。
///
/// 变异：删掉 `store::SettingStore::save` 里那句复位 ⇒ 第二次保存又抄一份 `.2` ⇒ 本条红。
#[test]
fn a_corrupt_load_is_backed_up_once_not_once_per_save() {
    let temp = TempDir::new("backup-once");
    temp.write("config/launcher.json", "{ definitely not json");
    let mut store = SettingStore::load(temp.child("config/launcher.json"), launcher_schema());

    store.set("ui.language", json!("en_us")).expect("改配置");
    store.save().expect("第一次保存");
    store
        .set("download.concurrency", json!(8))
        .expect("再改配置");
    store.save().expect("第二次保存");

    assert!(temp.exists(&backup_path(1)), "坏文件要留一份");
    assert!(
        !temp.exists(&backup_path(2)),
        "保存两次只该产生一份备份；每存一次再抄一份就是明文在盘上无限堆"
    );
    assert_eq!(
        read_json(&temp, "config/launcher.json")["download"]["concurrency"],
        json!(8),
        "复位标志位不能挡掉第二次保存本身"
    );
}

/// 没坏的文件不产生备份（备份的触发面只有「加载时坏了」与用户显式强写两条）。
#[test]
fn clean_saves_never_make_a_backup() {
    let temp = TempDir::new("backup-clean");
    temp.write(
        "config/launcher.json",
        &json!({
            SCHEMA_KEY: schema_url(launcher_version()),
            "download": { "concurrency": 4 },
        })
        .to_string(),
    );
    let mut store = SettingStore::load(temp.child("config/launcher.json"), launcher_schema());

    store.set("ui.language", json!("en_us")).expect("改配置");
    store.save().expect("第一次保存");
    store.set("ui.language", json!("zh_cn")).expect("再改配置");
    store.save().expect("第二次保存");

    assert!(!temp.exists(&backup_path(1)), "文件没坏就不该留备份");
}

/// 坏文件里的凭据是备份**最常见**的明文来源（加载判坏的会话才会置位 `backup_on_next_save`）。
///
/// 两条路一起钉：整值凭据（`api_key`）换成占位符；地址类凭据（`base_url` / `proxy_url`）只打掉
/// userinfo 口令——主机、端口、路径仍留在备份里，回滚才做得了事。
///
/// 变异：把 `store::SettingStore::backup_existing` 的 `sanitize_backup` 换成原样拷贝 ⇒ 本条红；
/// 只删 `SECRET_NAMES` 里的 `proxy_url`／`download.proxy_url` 的 `secret_url()` ⇒ 口令那两句红。
#[test]
fn the_corrupt_backup_never_carries_the_api_key() {
    let temp = TempDir::new("backup-corrupt-secret");
    // 截断的 JSON（少一个收尾括号）：加载判 `Unparseable`，明文 key 与代理口令就躺在里面。
    temp.write(
        "config/launcher.json",
        r#"{"ai":{"api_key":"sk-live-TOP-SECRET","base_url":"https://user:pw@relay.test/v1"},"download":{"proxy_url":"http://user:p@ss@127.0.0.1:7890","concurrency":8}"#,
    );
    let mut store = SettingStore::load(temp.child("config/launcher.json"), launcher_schema());
    store.set("ui.language", json!("en_us")).expect("改配置");
    store.save().expect("保存");

    let backup = temp.read(&backup_path(1));
    assert!(
        !backup.contains("sk-live-TOP-SECRET"),
        "备份里有明文 api_key: {backup}"
    );
    assert!(backup.contains("<redacted>"), "占位符要留在原位: {backup}");
    assert!(!backup.contains("p@ss"), "备份里有代理口令: {backup}");
    assert!(
        backup.contains(r#""proxy_url":"http://user:***@127.0.0.1:7890""#),
        "代理的主机 / 端口要留给回滚: {backup}"
    );
    assert!(
        backup.contains(r#""base_url":"https://user:***@relay.test/v1""#),
        "端点的路径要留给回滚: {backup}"
    );
    assert!(backup.contains(r#""concurrency":8"#), "{backup}");
}

/// 能解析的备份（`save_forced` 那条路）：凭据脱敏、其余逐字保留，且**备份本身仍是一份能加载的
/// 配置**——回滚非敏感设置靠的就是这一点；抹掉的凭据在加载后按「未设置」处理，不冒充已配置。
#[test]
fn a_forced_backup_redacts_credentials_and_stays_restorable() {
    let temp = TempDir::new("backup-forced-secret");
    temp.write(
        "config/launcher.json",
        &json!({
            SCHEMA_KEY: schema_url(launcher_version()),
            "ai": {
                "api_key": "sk-live-TOP-SECRET",
                "base_url": "https://user:pw@relay.test/v1",
                "provider": "anthropic",
            },
            "online": { "curseforge": { "api_key": "cf-TOP-SECRET" } },
            "agent": { "mcp": { "token": "mcp-TOP-SECRET" } },
            "download": {
                "proxy_url": "http://user:p@ss@127.0.0.1:7890",
                "concurrency": 32,
            },
        })
        .to_string(),
    );
    let mut store = SettingStore::load(temp.child("config/launcher.json"), launcher_schema());
    store.save_forced().expect("显式强写");

    let raw = temp.read(&backup_path(1));
    for secret in [
        "sk-live-TOP-SECRET",
        "cf-TOP-SECRET",
        "mcp-TOP-SECRET",
        "p@ss",
        "pw@relay",
    ] {
        assert!(!raw.contains(secret), "备份里有明文凭据 {secret}: {raw}");
    }
    let backup: Value = serde_json::from_str(&raw).expect("备份仍是合法 JSON");
    assert_eq!(backup["ai"]["api_key"], json!("<redacted>"));
    assert_eq!(
        backup["online"]["curseforge"]["api_key"],
        json!("<redacted>")
    );
    assert_eq!(backup["agent"]["mcp"]["token"], json!("<redacted>"));
    assert_eq!(
        backup["ai"]["base_url"],
        json!("https://user:***@relay.test/v1"),
        "端点只打掉口令（路径留给回滚）"
    );
    assert_eq!(
        backup["download"]["proxy_url"],
        json!("http://user:***@127.0.0.1:7890")
    );
    assert_eq!(
        backup["ai"]["provider"],
        json!("anthropic"),
        "High 但非凭据的键不许动（回滚要它）"
    );
    assert_eq!(backup["download"]["concurrency"], json!(32));

    // 只控**备份面**：设置文件本身照旧留着真值（本单不改存储位置）。
    let live = temp.read("config/launcher.json");
    assert!(
        live.contains("sk-live-TOP-SECRET"),
        "设置文件不该被抹（抹的是备份）: {live}"
    );

    // 回滚：把 `.1` 当配置读，非敏感设置一个不少……
    let mut restored = SettingStore::load(temp.child(&backup_path(1)), launcher_schema());
    assert_eq!(restored.effective("download.concurrency"), Some(&json!(32)));
    assert_eq!(restored.effective("ai.provider"), Some(&json!("anthropic")));
    // ……而抹掉的凭据**不是**「已配置」：`<redacted>` 一旦当真值，UI 会显示「已配置（10 字符）」、
    // CF 判 `Configured`（`presenter` 侧就靠 `doc.effective_str(CF_KEY)` 判定）、然后请求 401。
    assert_eq!(
        restored.effective("ai.api_key"),
        None,
        "占位符不许冒充已配置的 Key"
    );
    assert_eq!(
        restored.effective("online.curseforge.api_key"),
        None,
        "CF 必须判「未配置」"
    );
    assert_eq!(
        restored.effective("agent.mcp.token"),
        Some(&json!("")),
        "MCP 令牌回到「空」（空 = 不校验）"
    );
    assert_eq!(
        restored.effective("download.proxy_url"),
        Some(&json!("")),
        "代理地址回到「没填」（`***` 口令拿去连只会 407）"
    );
    assert_eq!(
        restored.effective("ai.base_url"),
        Some(&json!("")),
        "端点地址回到「没填」"
    );
    // 每条都要有一条问题，UI 才能明说「请重填」而不是静默失效。
    for key in [
        "ai.api_key",
        "online.curseforge.api_key",
        "agent.mcp.token",
        "download.proxy_url",
        "ai.base_url",
    ] {
        assert!(
            restored.problems().iter().any(
                |problem| matches!(problem, LoadProblem::RedactedSecret { key: found } if found == key)
            ),
            "{key} 没有 RedactedSecret 问题: {:?}",
            restored.problems()
        );
    }
    // 回滚后还能重填并保存：保存后盘上不该再留占位符（它们没进 `values`，不会被写回）。
    restored
        .set("download.proxy_url", json!("http://127.0.0.1:7890"))
        .expect("回滚后的文件仍可编辑");
    restored.save().expect("回滚后的保存");
    let after = temp.read(&backup_path(1));
    assert!(!after.contains("<redacted>"), "占位符不许再落盘: {after}");
    assert!(!after.contains(":***@"), "抹掉的口令不许再落盘: {after}");
    assert!(after.contains("http://127.0.0.1:7890"), "{after}");
}

/// 声明面：哪把凭据没进 schema，备份就会漏哪一把；**怎么抹**也要分清——整值 vs 只抹 URL 口令。
/// 反过来，High 但不带凭据语义的键不许进这张表（它们必须能回滚）。
#[test]
fn the_credential_keys_are_declared_secret() {
    let schema = launcher_schema();
    for key in ["ai.api_key", "online.curseforge.api_key", "agent.mcp.token"] {
        assert_eq!(
            schema.secret_kind(key),
            Some(SecretKind::Value),
            "{key} 应当是整值脱敏"
        );
    }
    for key in ["download.proxy_url", "ai.base_url"] {
        assert_eq!(
            schema.secret_kind(key),
            Some(SecretKind::UrlUserinfo),
            "{key} 含 userinfo 凭据，应当只抹口令"
        );
    }
    for key in [
        "download.proxy_mode",
        "download.concurrency",
        "java.selected_path",
    ] {
        assert_eq!(schema.secret_kind(key), None, "{key} 是配置不是凭据");
    }
}
