//! [`super`] 的单测：落点只问 `Ctx`（AI 与 CLI 同一份）、数据根键与其余键的分流。
//!
//! 与 `commands/config/tests.rs` 同一套造场手法：临时目录 + `Ctx::resolve_in`
//! 把便携目录钉死在临时路径里，不动真实数据根。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::*;
use crate::cli::Globals;
use crate::commands::agent::ports::build;
use crate::context::Ctx;

/// 一次性临时目录（`Drop` 时清理；cli 没有 dev-dependency 的 tempfile）。
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("ull-ai-setting-{tag}-{}-{seq}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("建临时目录");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 便携模式现场：exe 目录钉在临时目录里（`<exe>/.ULL/config/launcher.json` 就是落点）。
fn portable_ctx(temp: &TempDir) -> Ctx {
    Ctx::resolve_in(&Globals::default(), Some(temp.path().to_path_buf())).expect("解析数据根")
}

#[test]
fn schema_omits_credential_keys_and_writable_keys_match_policy() {
    let temp = TempDir::new("schema");
    let port = CoreSetting::from_ctx(&portable_ctx(&temp));
    let schema = port.schema();
    let text = schema.to_string();
    assert!(!text.contains("ai.api_key"), "凭据键不得进 AI schema");
    assert!(text.contains("agent.mcp.port"), "M39 的新键应可写：{text}");

    let paths: Vec<String> = port.writable_keys().into_iter().map(|k| k.path).collect();
    assert!(paths.contains(&"download.concurrency".to_string()));
    assert!(!paths.contains(&"ai.api_key".to_string()));
}

#[test]
fn summary_masks_high_sensitivity_but_keeps_low() {
    let temp = TempDir::new("mask");
    let port = CoreSetting::from_ctx(&portable_ctx(&temp));
    let summary = port.summary();
    assert_eq!(summary["ai.base_url"], json!(MASK), "High 键要掩码");
    assert_ne!(
        summary["download.concurrency"],
        json!(MASK),
        "Low 键不必掩码"
    );
}

#[test]
fn credential_key_get_is_refused() {
    let temp = TempDir::new("credential");
    let port = CoreSetting::from_ctx(&portable_ctx(&temp));
    let err = port.get("ai.api_key").unwrap_err();
    assert!(err.contains("凭据类配置"), "{err}");
}

#[test]
fn set_then_get_round_trips_a_low_key() {
    let temp = TempDir::new("roundtrip");
    let ctx = portable_ctx(&temp);
    let path = ctx.setting_path_for("download.concurrency");
    let port = CoreSetting::from_ctx(&ctx);
    let change = port
        .set("download.concurrency", &json!(16))
        .expect("应写入");
    assert_eq!(change.new, json!(16));
    assert_eq!(port.get("download.concurrency").unwrap(), json!(16));
    assert!(path.is_file(), "应落盘 {}", path.display());
}

/// 正确的 `$schema`（认不出的前缀会让加载降级成只读）。
fn schema_url() -> String {
    use unlucky_core::setting::keys::launcher_version;
    use unlucky_core::setting::schema::{SchemaId, SchemaRef};
    SchemaRef::new(SchemaId::LAUNCHER, launcher_version()).url()
}

fn write_json(path: &Path, value: &Value) {
    std::fs::create_dir_all(path.parent().expect("有父目录")).expect("建目录");
    std::fs::write(path, value.to_string()).expect("写配置");
}

fn read_json(path: &Path) -> Value {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("读 {} 失败：{e}", path.display()));
    serde_json::from_slice(&bytes).expect("合法 JSON")
}

/// standard 模式现场：便携目录那份说 standard + 自定义 launcher home（数据根留在临时目录里）。
fn standard_fixture(temp: &TempDir) -> (PathBuf, PathBuf, PathBuf) {
    let exe = temp.path().join("exe");
    let launcher_home = temp.path().join("lhome");
    let portable = exe.join(".ULL").join("config").join("launcher.json");
    write_json(
        &portable,
        &json!({
            "$schema": schema_url(),
            "schemaVersion": 1,
            "core": {
                "data_mode": "standard",
                "launcher_home": launcher_home.display().to_string(),
            },
        }),
    );
    (exe, portable, launcher_home)
}

/// **AI 面改 `core.data_mode` 真的生效**：写便携目录那份，下一次解析换模式。
///
/// 走的是 `ports::build` 装出来的同一个端口（`set_config` 工具背后就是它）。
#[test]
fn ai_set_of_core_data_mode_takes_effect_on_the_next_resolve() {
    let temp = TempDir::new("core-ai");
    let (exe, portable, launcher_home) = standard_fixture(&temp);
    let ctx = Ctx::resolve_in(&Globals::default(), Some(exe.clone())).expect("解析数据根");
    assert_eq!(ctx.data.mode.as_str(), "standard");
    let ports = build(&ctx);

    ports
        .setting
        .set("core.data_mode", &json!("portable"))
        .expect("AI 侧写 core.data_mode");

    assert_eq!(
        read_json(&portable)["core"]["data_mode"],
        json!("portable"),
        "数据根键要落在便携目录那份"
    );
    let data_file = launcher_home.join("config").join("launcher.json");
    assert!(
        !data_file.exists() || read_json(&data_file)["core"].get("data_mode").is_none(),
        "数据根那份不该被写入 core.data_mode"
    );

    let next = Ctx::resolve_in(&Globals::default(), Some(exe)).expect("重新解析");
    assert_eq!(
        next.data.mode.as_str(),
        "portable",
        "改了没反应到此为止：下一次解析必须换模式"
    );

    // 其余键仍走数据根那份，且不污染便携目录那份。
    ports
        .setting
        .set("download.concurrency", &json!(16))
        .expect("AI 侧写普通键");
    assert_eq!(read_json(&data_file)["download"]["concurrency"], json!(16));
    assert!(
        read_json(&portable)["download"]
            .get("concurrency")
            .is_none(),
        "普通键不该写进便携目录那份"
    );
}

/// 取值来源与解析同源：数据根键问便携目录那份（哪怕数据根那份留着陈旧值），其余键问数据根。
///
/// 变异：把 `Ctx::setting_path_for` 里 `if is_data_root_key(key)` 那段（返回便携目录那份）删掉，
/// 一律回落 `launcher_config()`，前两条 `path_for` 断言就红。
#[test]
fn data_root_keys_ask_the_portable_file() {
    let temp = TempDir::new("core-summary");
    let (exe, portable, launcher_home) = standard_fixture(&temp);
    // 老版本 AI 写错文件留下的现场：数据根那份有个陈旧的 core.data_mode。
    let data_file = launcher_home.join("config").join("launcher.json");
    write_json(
        &data_file,
        &json!({
            "$schema": schema_url(),
            "schemaVersion": 1,
            "core": { "data_mode": "custom" },
            "download": { "concurrency": 4 },
        }),
    );

    let ctx = Ctx::resolve_in(&Globals::default(), Some(exe)).expect("解析数据根");
    assert_eq!(ctx.data.mode.as_str(), "standard");
    let port = CoreSetting::from_ctx(&ctx);

    assert_eq!(
        port.path_for("core.data_mode"),
        portable,
        "数据根键 = 解析读到的那份"
    );
    assert_eq!(port.path_for("core.launcher_home"), portable);
    assert_eq!(
        port.path_for("download.concurrency"),
        ctx.launcher_config(),
        "其余键仍取数据根那份"
    );
    // `core.*` 是 M12 的 High 键，概要里照旧掩码（值不可见，但来源必须对）。
    assert_eq!(port.summary()["core.data_mode"], json!(MASK));
}

/// 便携模式下两条落点本就是同一份文件：不留第二份，免得重复加载。
#[test]
fn portable_mode_keeps_a_single_landing_file() {
    let temp = TempDir::new("core-portable");
    let ctx = portable_ctx(&temp);
    assert_eq!(ctx.data.mode.as_str(), "portable");
    let port = CoreSetting::from_ctx(&ctx);
    assert_eq!(port.path_for("core.data_mode"), ctx.launcher_config());
    assert_eq!(port.path_for("download.concurrency"), ctx.launcher_config());
}

/// **钉根时 CLI 的两条写路落进同一个文件**：`config set core.*` 与 AI `set_config core.*`。
///
/// 变异（任一条都让本用例红）：
/// 1. 删掉 `Ctx::setting_path_for` 开头那句 `if self.data_dir_forced { return
///    self.launcher_config(); }` → AI 那条路退回「数据根键 → 便携目录那份」，`<exe>/.ULL/…`
///    冒出来（正是钉根运行时没人读的那一份），最后一条断言失败；
/// 2. 把 `ports::build` 的 `CoreSetting::from_ctx(ctx)` 换回自带判据的 `CoreSetting::split(path,
///    portable)` 装配 → 同样写出 `<exe>/.ULL/…`：这就是 M510 修掉的分家。
#[test]
fn data_dir_flag_puts_cli_and_ai_writes_in_the_same_file() {
    let temp = TempDir::new("core-datadir");
    let exe = temp.path().join("exe");
    std::fs::create_dir_all(&exe).expect("建 exe 目录");
    let data = temp.path().join("data");
    let data_file = data.join(".ULL").join("config").join("launcher.json");
    let portable = exe.join(".ULL").join("config").join("launcher.json");
    let globals = Globals {
        data_dir: Some(data.clone()),
        ..Globals::default()
    };
    let ctx = Ctx::resolve_in(&globals, Some(exe.clone())).expect("解析数据根");
    assert_eq!(ctx.data.mode.as_str(), "custom");

    // 路一：`ull config set core.data_mode standard`
    crate::commands::config::set(&ctx, "core.data_mode", "standard").expect("CLI 写路");
    // 路二：`ull agent serve` 的 AI 工具 `set_config core.game_home`（同一个 ctx 装出来的端口）
    let port = build(&ctx).setting;
    port.set("core.game_home", &json!("D:/games/mc"))
        .expect("AI 写路");
    // 两条路的落点判据就是同一个函数：这一条断言就是「两者相等」的钉法。
    assert_eq!(
        CoreSetting::from_ctx(&ctx).path_for("core.game_home"),
        ctx.setting_path_for("core.game_home")
    );

    let document = read_json(&data_file);
    assert_eq!(
        document["core"]["data_mode"],
        json!("standard"),
        "CLI 那条路：{document}"
    );
    assert_eq!(
        document["core"]["game_home"],
        json!("D:/games/mc"),
        "AI 那条路：{document}"
    );
    assert!(
        !portable.exists(),
        "钉根运行时 <exe>/.ULL 那份没有任何人读，不该被写出来：{}",
        portable.display()
    );
}
