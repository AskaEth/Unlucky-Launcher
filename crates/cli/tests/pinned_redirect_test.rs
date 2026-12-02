//! M620：**钉根是硬边界，不跟随 `redirect.json`**；没钉根时照旧跟随。
//!
//! 分歧现场（M616 复审真进程实测）：`--data-dir X` + `X/.ULL/redirect.json → Y` 时，
//! `Ctx` 经 `resolve_default` 跟到 Y，而 presenter 的 `portable_data` 读 X ⇒
//! 「AI 说已保存、设置页不变」。裁定后两条解析口径在钉根下重合（都读 X），默认根仍只有
//! 一套（都经 `Resolver::resolve_default` 跟随）。
//!
//! 用例断言的是**具体路径**（`launcher_home` / `redirected_from` / 设置文件），不是只看值：
//! 值相同可能只是两份配置碰巧一样，路径才说明「读的是哪一棵树」。

#[path = "support/mod.rs"]
mod support;

use std::path::Path;

use support::{parse_json, run_cli, TempDir};
use unlucky_cli::cli::Globals;
use unlucky_cli::context::Ctx;
use unlucky_core::platform::data_dir::DataMode;
use unlucky_core::platform::redirect::{write, RedirectPointer, REDIRECT_SCHEMA_VERSION};

/// 钉根本身那份配置里的值。
const PIN_VALUE: &str = "from-pinned-root";
/// redirect 目标那份配置里的值（与上面不同，读到哪个一眼可辨）。
const REDIRECT_VALUE: &str = "from-redirect-target";

fn schema_url() -> String {
    use unlucky_core::setting::keys::launcher_version;
    use unlucky_core::setting::schema::{SchemaId, SchemaRef};
    SchemaRef::new(SchemaId::LAUNCHER, launcher_version()).url()
}

/// 写一份只含 `ai.model` 的 `launcher.json`（父目录自动创建）。
fn write_launcher_config(path: &Path, ai_model: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("建配置目录");
    }
    let document = serde_json::json!({
        "$schema": schema_url(),
        "schemaVersion": 1,
        "ai": { "model": ai_model },
    });
    std::fs::write(path, document.to_string()).expect("写 launcher.json");
}

/// 在 `launcher_home` 下写一个指向 `target_launcher_home` 的 `redirect.json`。
fn write_redirect(launcher_home: &Path, target_launcher_home: &Path, target_game_home: &Path) {
    let pointer = RedirectPointer {
        schema_version: REDIRECT_SCHEMA_VERSION,
        mode: DataMode::Portable,
        launcher_home: target_launcher_home.to_path_buf(),
        game_home: target_game_home.to_path_buf(),
        migrated_at_ms: 1_700_000_000_000,
    };
    write(launcher_home, &pointer).expect("写 redirect.json");
}

/// 一棵完整的「钉子根 + 指针」树：X 是真根，Y 是指针目标；两份配置的值不同。
struct RedirectTree {
    _temp: TempDir,
    x: std::path::PathBuf,
    y_launcher_home: std::path::PathBuf,
    y_game_home: std::path::PathBuf,
}

impl RedirectTree {
    fn new(tag: &str) -> Self {
        let temp = TempDir::new(tag);
        let x = temp.path().join("x");
        let y = temp.path().join("y");
        let x_launcher_home = x.join(".ULL");
        let y_launcher_home = y.join(".ULL");
        let y_game_home = y.join(".minecraft");
        write_launcher_config(
            &x_launcher_home.join("config").join("launcher.json"),
            PIN_VALUE,
        );
        write_launcher_config(
            &y_launcher_home.join("config").join("launcher.json"),
            REDIRECT_VALUE,
        );
        write_redirect(&x_launcher_home, &y_launcher_home, &y_game_home);
        Self {
            _temp: temp,
            x,
            y_launcher_home,
            y_game_home,
        }
    }

    fn x_launcher_home(&self) -> std::path::PathBuf {
        self.x.join(".ULL")
    }

    fn x_config(&self) -> std::path::PathBuf {
        self.x_launcher_home().join("config").join("launcher.json")
    }

    fn y_config(&self) -> std::path::PathBuf {
        self.y_launcher_home.join("config").join("launcher.json")
    }
}

/// 钉根：`--data-dir X` + `X/.ULL/redirect.json → Y` ⇒ **读 X**（值、路径、解析结果三处）。
///
/// 抓得住：把钉根分支改回 `resolve_default`（跟随 redirect）——值会变成
/// `from-redirect-target`、路径会变成 Y 那份。
/// 抓不住：presenter 侧是否也读 X（那是 `portable_data` 的用例，本条只守 CLI/Ctx）。
#[test]
fn pinned_root_reads_its_own_config_not_the_redirect_target() {
    let tree = RedirectTree::new("pin-redirect");
    let x_arg = tree.x.display().to_string();

    let (code, stdout, stderr) =
        run_cli(&["config", "get", "ai.model", "--json", "--data-dir", &x_arg]);
    assert_eq!(code, 0, "{stderr}");
    let report = parse_json(&stdout);
    assert_eq!(
        report["data"]["value"], PIN_VALUE,
        "钉根必须读自己那份，实得：{stdout}"
    );
    assert_eq!(
        report["data"]["path"],
        tree.x_config().display().to_string(),
        "设置文件必须落在钉根本身：{stdout}"
    );

    let globals = Globals {
        data_dir: Some(tree.x.clone()),
        ..Globals::default()
    };
    let ctx = Ctx::resolve_in(&globals, None).expect("钉根解析");
    assert_eq!(ctx.data.launcher_home, tree.x_launcher_home());
    assert_eq!(
        ctx.data.redirected_from, None,
        "钉根不跟随 redirect，不许记录 redirected_from"
    );
    assert_eq!(ctx.launcher_config(), tree.x_config());
    assert_ne!(ctx.launcher_config(), tree.y_config());
}

/// 同一棵树**不钉根**（exe 目录 = X，便携模式）：仍然跟到 Y。
///
/// 这条是「没钉根时行为完全不变」的守门：裁定的范围只有钉根分支。
#[test]
fn unpinned_root_still_follows_the_redirect_target() {
    let tree = RedirectTree::new("no-pin-redirect");

    let ctx = Ctx::resolve_in(&Globals::default(), Some(tree.x.clone())).expect("默认根解析");
    assert!(!ctx.data_dir_forced(), "本条必须走没钉根的分支");
    assert_eq!(ctx.data.mode, DataMode::Portable);
    assert_eq!(ctx.data.launcher_home, tree.y_launcher_home);
    assert_eq!(ctx.data.game_home, tree.y_game_home);
    assert_eq!(
        ctx.data.redirected_from,
        Some(tree.x_launcher_home()),
        "默认根必须记录被跳过的旧根"
    );
    assert_eq!(ctx.launcher_config(), tree.y_config());
}

/// 钉根 + 指针目标不存在：**不再报错**，就地读 X（以前 `RedirectTargetUnusable` ⇒ AI 降级）。
///
/// 这是裁定带出来的一处行为变化（报告里单列）：钉根不看 redirect，所以目标盘被拔掉也与
/// 钉根无关。
#[test]
fn pinned_root_ignores_a_pointer_whose_target_is_missing() {
    let temp = TempDir::new("pin-redirect-missing");
    let x = temp.path().join("x");
    let x_launcher_home = x.join(".ULL");
    let y_launcher_home = temp.path().join("y").join(".ULL");
    write_launcher_config(
        &x_launcher_home.join("config").join("launcher.json"),
        PIN_VALUE,
    );
    write_redirect(
        &x_launcher_home,
        &y_launcher_home,
        &temp.path().join("y").join(".minecraft"),
    );
    assert!(!y_launcher_home.exists(), "前提：目标根不存在");

    let globals = Globals {
        data_dir: Some(x.clone()),
        ..Globals::default()
    };
    let ctx = Ctx::resolve_in(&globals, None).expect("钉根不看 redirect，目标缺失也不该报错");
    assert_eq!(ctx.data.launcher_home, x_launcher_home);
    assert_eq!(ctx.data.redirected_from, None);
}

/// 没钉根 + 指针目标不存在：**照旧报错**（M613 的防线：不在错盘长空根）。
#[test]
fn unpinned_root_still_refuses_a_pointer_whose_target_is_missing() {
    let temp = TempDir::new("no-pin-redirect-missing");
    let x = temp.path().join("x");
    let x_launcher_home = x.join(".ULL");
    let y_launcher_home = temp.path().join("y").join(".ULL");
    std::fs::create_dir_all(&x_launcher_home).expect("建 X");
    write_redirect(
        &x_launcher_home,
        &y_launcher_home,
        &temp.path().join("y").join(".minecraft"),
    );

    let error = Ctx::resolve_in(&Globals::default(), Some(x))
        .expect_err("默认根仍跟随 redirect，目标不在必须拒");
    let text = error.to_string();
    assert!(
        text.contains("redirect.json 目标不可用"),
        "错误文案要点名 redirect 目标不可用，实得：{text}"
    );
}
