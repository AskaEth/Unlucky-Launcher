//! M609：CLI 的产品装配点（`snapshot::prepare`）也把 `mod_loader` 填上了。
//!
//! CLI 的装配点与 presenter **不共用**（presenter 是 `host/launch/build.rs`，这里是
//! `commands/snapshot.rs::prepare`，两份平行实现），所以这条用例单独守 CLI 这一份：磁盘上的
//! 版本 JSON → `prepare` 的 `AdapterOptions` → `assemble` → 最终 argv。
//!
//! **为什么不走 `crate::run(["launch", ..., "--dry-run"])`**：那条入口会先
//! `launcher_log::set_dir(...)` 再 `record_start`，改的是**进程级全局**目录；同 crate 的
//! `commands::sessions::tests::a_launch_attempt_writes_the_launcher_log` 用固定路径 + 全局目录，
//! 两条用例并行时会在 set_dir 与 record_start 之间互相踩（实测红过一次）。`ull launch` 自己
//! 也是 `prepare` → `Launcher::dry_run`（内部同一套 `assemble`），所以这里从 `prepare` 接。
//!
//! **抓得住**：CLI 装配点漏填 `mod_loader`（回到 `strict()` 的 Vanilla）⇒ argv 里没有
//! `-Dfml.*` 两条。
//! **抓不住**：加载器环境变量（`FORGE_INSTALL` 等）不在 argv 上——那一条由 presenter 的
//! `mod_loader_tests` 与 core 的 `tests/launch/mod_loader_cases.rs` 断言 env。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use unlucky_core::launch::args_table::{assemble, AssembledCommand};
use unlucky_core::launch::platform::{OsFamily, PlatformCtx};

use crate::cli::Globals;
use crate::context::Ctx;

use super::{prepare, PlanInput};

const VERSION: &str = "1.12.2-forge-14.23.5.2860";
const FORGE_LIBRARY: &str =
    "net/minecraftforge/forge/1.12.2-14.23.5.2860/forge-1.12.2-14.23.5.2860.jar";

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("ull-cli-m609-{tag}-{}-{seq}", std::process::id()));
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

fn write_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("建目录");
    }
    std::fs::write(path, content).expect("写文件");
}

fn ctx_at(dir: &TempDir) -> Ctx {
    let globals = Globals {
        data_dir: Some(dir.path().to_path_buf()),
        ..Globals::default()
    };
    Ctx::resolve(&globals).expect("解析数据根")
}

/// 1.12.2 + Forge 的数据根：父清单、加载器层、主 jar、加载器库 jar 都落盘（严格 classpath）。
fn write_forge_install(ctx: &Ctx) {
    let game = ctx.game();
    write_file(
        &game.version_json("1.12.2"),
        r#"{
          "id": "1.12.2",
          "type": "release",
          "mainClass": "net.minecraft.client.main.Main",
          "assets": "1.12",
          "assetIndex": { "id": "1.12" },
          "libraries": [],
          "downloads": { "client": { "size": 4, "url": "http://example.invalid/client.jar" } },
          "arguments": {
            "game": ["--username", "${auth_player_name}", "--gameDir", "${game_directory}"],
            "jvm": ["-Djava.library.path=${natives_directory}", "-cp", "${classpath}"]
          }
        }"#,
    );
    write_file(
        &game.version_json(VERSION),
        r#"{
          "id": "1.12.2-forge-14.23.5.2860",
          "inheritsFrom": "1.12.2",
          "jar": "1.12.2",
          "mainClass": "net.minecraft.launchwrapper.Launch",
          "libraries": [{"name": "net.minecraftforge:forge:1.12.2-14.23.5.2860"}]
        }"#,
    );
    write_file(&game.version_jar("1.12.2"), "junk");
    write_file(&game.libraries_dir().join(FORGE_LIBRARY), "");
}

fn assemble_plan(ctx: &Ctx, version_id: &str) -> AssembledCommand {
    let plan = prepare(
        ctx,
        &PlanInput {
            version_id: version_id.to_string(),
            instance_name: version_id.to_string(),
            ..PlanInput::default()
        },
    )
    .expect("装配应成功");
    assemble(
        &plan.request,
        &PlatformCtx::new(OsFamily::Windows, "x86_64"),
    )
    .expect("组装应成功")
}

#[test]
fn cli_assembly_fills_the_loader_and_emits_the_fml_args() {
    let dir = TempDir::new("forge");
    let ctx = ctx_at(&dir);
    write_forge_install(&ctx);

    let command = assemble_plan(&ctx, VERSION);

    assert!(
        command
            .args
            .iter()
            .any(|arg| arg == "-Dfml.ignoreInvalidMinecraftCertificates=true"),
        "CLI 装配点没填 mod_loader（Forge 的 is_fml_like 分支没走到）：{:?}",
        command.args
    );
    assert!(
        command
            .args
            .iter()
            .any(|arg| arg == "-Dfml.ignorePatchDiscrepancies=true"),
        "{:?}",
        command.args
    );
}
