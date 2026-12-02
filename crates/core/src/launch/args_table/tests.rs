//! `effective_classpath` 的加载器分支：原版 client jar 什么时候该进 `-cp`。
//!
//! 夹具是**继承展开后的版本 JSON 形状**（父清单给原版 jvm 参数，子清单给加载器参数），
//! 走的是与 presenter/CLI 同一条链：`game::resolve` → `Arguments::expand` → `adapter::build_request`
//! → `assemble`。路径不落盘，适配层用宽松模式（`check_classpath = false`）——
//! 本文件只判 argv，不判文件是否存在。

use std::path::PathBuf;

use crate::game::arguments::Environment;
use crate::game::{self, VersionJson};
use crate::launch::adapter::{build_request, AdapterOptions, LibraryInput, SnapshotInput};
use crate::launch::args_table::{assemble, AssembledCommand};
use crate::launch::platform::{OsFamily, PlatformCtx};
use crate::launch::request::{JavaSelection, OptimizationOptions};

const VANILLA_1_20_1: &str = r#"{
  "id": "1.20.1",
  "mainClass": "net.minecraft.client.main.Main",
  "arguments": {
    "jvm": [
      "-Djava.library.path=${natives_directory}",
      "-cp", "${classpath}",
      "-Dminecraft.launcher.brand=${launcher_name}",
      "-Dminecraft.launcher.version=${launcher_version}"
    ],
    "game": ["--username", "${auth_player_name}", "--version", "${version_name}"]
  },
  "libraries": [{"name": "com.mojang:authlib:4.0.43"}]
}"#;

const FORGE_1_20_1: &str = r#"{
  "id": "1.20.1-forge-47.1.39",
  "inheritsFrom": "1.20.1",
  "jar": "1.20.1",
  "mainClass": "cpw.mods.bootstraplauncher.BootstrapLauncher",
  "arguments": {
    "jvm": [
      "-Djava.net.preferIPv6Addresses=system",
      "-DignoreList=client-extra,1.20.1-forge-47.1.39.jar",
      "-DlibraryDirectory=${library_directory}",
      "-p", "${library_directory}/cpw/mods/bootstraplauncher/1.1.2/bootstraplauncher-1.1.2.jar",
      "--add-modules", "ALL-MODULE-PATH"
    ],
    "game": ["--launchTarget", "forgeclient"]
  },
  "libraries": [{"name": "cpw.mods:securejarhandler:2.1.10"}]
}"#;

const VANILLA_1_21_1: &str = r#"{
  "id": "1.21.1",
  "mainClass": "net.minecraft.client.main.Main",
  "arguments": {
    "jvm": [
      "-Djava.library.path=${natives_directory}",
      "-cp", "${classpath}",
      "-Dminecraft.launcher.brand=${launcher_name}"
    ],
    "game": ["--username", "${auth_player_name}"]
  },
  "libraries": [{"name": "com.mojang:authlib:6.0.54"}]
}"#;

const NEOFORGE_1_21_1: &str = r#"{
  "id": "1.21.1-neoforge-21.1.216",
  "inheritsFrom": "1.21.1",
  "jar": "1.21.1",
  "mainClass": "cpw.mods.bootstraplauncher.BootstrapLauncher",
  "arguments": {
    "jvm": [
      "-Djava.net.preferIPv6Addresses=system",
      "-DignoreList=client-extra,1.21.1-neoforge-21.1.216.jar",
      "-DlibraryDirectory=${library_directory}",
      "-p", "${library_directory}/cpw/mods/bootstraplauncher/2.0.2/bootstraplauncher-2.0.2.jar",
      "--add-modules", "ALL-MODULE-PATH"
    ],
    "game": ["--launchTarget", "forgeclient"]
  },
  "libraries": [{"name": "cpw.mods:securejarhandler:3.0.8"}]
}"#;

const VANILLA_1_12_2: &str = r#"{
  "id": "1.12.2",
  "mainClass": "net.minecraft.client.main.Main",
  "minecraftArguments": "--username ${auth_player_name} --version ${version_name}",
  "libraries": [{"name": "com.mojang:authlib:3.9.2"}]
}"#;

const FORGE_1_12_2: &str = r#"{
  "id": "1.12.2-forge-14.23.5.2860",
  "inheritsFrom": "1.12.2",
  "jar": "1.12.2",
  "mainClass": "net.minecraft.launchwrapper.Launch",
  "minecraftArguments": "--username ${auth_player_name} --tweakClass net.minecraftforge.fml.common.launcher.FMLTweaker",
  "libraries": [{"name": "net.minecraftforge:forge:1.12.2-14.23.5.2860"}]
}"#;

const VANILLA_1_16_5: &str = r#"{
  "id": "1.16.5",
  "mainClass": "net.minecraft.client.main.Main",
  "arguments": {
    "jvm": ["-Djava.library.path=${natives_directory}", "-cp", "${classpath}"],
    "game": ["--username", "${auth_player_name}"]
  },
  "libraries": [{"name": "com.mojang:authlib:3.0.38"}]
}"#;

const FORGE_1_16_5: &str = r#"{
  "id": "1.16.5-forge-36.2.34",
  "inheritsFrom": "1.16.5",
  "jar": "1.16.5",
  "mainClass": "cpw.mods.modlauncher.Launcher",
  "arguments": {
    "jvm": [
      "-DignoreList=client-extra",
      "-p", "${library_directory}/cpw/mods/modlauncher/8.0.9/modlauncher-8.0.9.jar",
      "--add-modules", "ALL-MODULE-PATH"
    ],
    "game": ["--launchTarget", "fmlclient"]
  },
  "libraries": [{"name": "cpw.mods:modlauncher:8.0.9"}]
}"#;

/// 与 presenter/CLI 同序装配：继承展开 → 参数展开 → 适配层 → 组装。
///
/// 返回（组装结果，适配层数出的 `-cp` 条目数）。
fn argv_for(mc: &str, version_json: &str, parent_json: &str) -> (AssembledCommand, usize) {
    let manifest = VersionJson::from_json_str(version_json).expect("版本 JSON 夹具应可解析");
    let parent = VersionJson::from_json_str(parent_json).expect("父版本 JSON 夹具应可解析");
    let source = |id: &str| (parent.id.as_deref() == Some(id)).then(|| parent.clone());
    let resolved = game::resolve(&source, &manifest).expect("继承链应可解析");
    let environment = Environment::host();
    let expanded = resolved
        .arguments
        .as_ref()
        .map(|arguments| arguments.expand(&environment))
        .unwrap_or_default();

    let jar_id = resolved.jar.clone().unwrap_or_else(|| mc.to_string());
    let libraries = vec![LibraryInput::new(
        "C:/mc/libraries/fixture-library.jar",
        "org.example:fixture:1",
    )];
    let snapshot = SnapshotInput {
        version_id: resolved.id.as_deref().unwrap_or(mc),
        version_name: Some("fixture"),
        game_version: Some(mc),
        main_class: resolved.main_class.as_deref(),
        jvm_arguments: &expanded.jvm,
        game_arguments: &expanded.game,
        legacy_arguments: resolved.minecraft_arguments.as_deref(),
        libraries: &libraries,
        primary_jar: PathBuf::from(format!("C:/mc/versions/{jar_id}/{jar_id}.jar")),
        game_dir: PathBuf::from("C:/mc"),
        assets_index: Some("5"),
        natives_dir: PathBuf::from("C:/mc/versions/fixture/natives"),
        library_dir: PathBuf::from("C:/mc/libraries"),
        assets_root: PathBuf::from("C:/mc/assets"),
        game_assets: PathBuf::from("C:/mc/assets"),
        ..SnapshotInput::minimal(mc, "")
    };
    let mut options = AdapterOptions::strict();
    options.check_classpath = false;
    options.java = JavaSelection::new("C:/java/bin/java.exe", 17, 64);
    options.launcher_name = "UnluckyLauncher".to_string();
    options.launcher_version = "0.2.5".to_string();
    options.log4j_config = Some(PathBuf::from("C:/mc/log4j2.xml"));
    options.optimization = OptimizationOptions {
        enabled: false,
        physical_memory_mb: None,
    };

    let output = build_request(&snapshot, options);
    let ctx = PlatformCtx::new(OsFamily::Windows, "x86_64");
    let command = assemble(&output.request, &ctx).expect("组装应成功");
    (command, output.classpath_entries)
}

/// `-cp` 后面的值按 Windows 分隔符拆开。
fn classpath_entries(command: &AssembledCommand) -> Vec<&str> {
    let index = command
        .args
        .iter()
        .position(|arg| arg == "-cp")
        .expect("argv 里应有 -cp");
    command.args[index + 1].split(';').collect()
}

/// `-Dminecraft.client.jar=` 的值（没有该参数时为 `None`）。
fn client_jar_property(command: &AssembledCommand) -> Option<&str> {
    command
        .args
        .iter()
        .find_map(|arg| arg.strip_prefix("-Dminecraft.client.jar="))
}

fn classpath_has_vanilla(command: &AssembledCommand, mc: &str) -> bool {
    let expected = format!("versions/{mc}/{mc}.jar");
    classpath_entries(command)
        .iter()
        .any(|entry| entry.ends_with(&expected))
}

/// ① 现代 Forge（1.17+ 的 `BootstrapLauncher`）：原版 client jar **不进** `-cp`，
/// 但 `-Dminecraft.client.jar` 仍在——Forge 只用这条属性拿原版 jar。
///
/// 抓得住：`-cp` 里又出现原版 jar（本轮 P1 的重复模块 `ResolutionException`）；
/// `-Dminecraft.client.jar` 被顺手删掉（Forge 找不到原版 jar）。
/// 抓不住：版本 JSON 把主类换成别的 `BootstrapLauncher` 变体；`-cp` 里混进**别处**
/// 指向同一只原版 jar 的等义路径（判据按 `versions/<mc>/<mc>.jar` 后缀，不做规范化）。
#[test]
fn modern_forge_drops_the_vanilla_jar_from_classpath() {
    let (command, count) = argv_for("1.20.1", FORGE_1_20_1, VANILLA_1_20_1);
    let entries = classpath_entries(&command);
    assert_eq!(count, 1, "适配层报的条目数也要按加载器分支（只剩库）");
    assert!(
        !classpath_has_vanilla(&command, "1.20.1"),
        "现代 Forge 的 -cp 不该含原版 client jar：{entries:?}"
    );
    assert!(
        entries
            .iter()
            .any(|entry| entry.ends_with("fixture-library.jar")),
        "库必须仍留在 -cp：{entries:?}"
    );
    assert_eq!(
        client_jar_property(&command),
        Some("C:/mc/versions/1.20.1/1.20.1.jar"),
        "-Dminecraft.client.jar 必须保留且指向原版 client jar"
    );
}

/// ② NeoForge（`BootstrapLauncher` + `ALL-MODULE-PATH`）：与原版 Forge 同一条判据。
///
/// 抓得住：只给 Forge 开了分支、NeoForge 漏掉（审查现场两条都 exit 1）；
/// NeoForge 的 `-Dminecraft.client.jar` 被误删。
/// 抓不住：NeoForge 未来换主类/换启动机制；jar id 不是 MC 版本号的实例（判据只看属性值）。
#[test]
fn neoforge_drops_the_vanilla_jar_from_classpath() {
    let (command, _) = argv_for("1.21.1", NEOFORGE_1_21_1, VANILLA_1_21_1);
    let entries = classpath_entries(&command);
    assert!(
        !classpath_has_vanilla(&command, "1.21.1"),
        "NeoForge 的 -cp 不该含原版 client jar：{entries:?}"
    );
    assert_eq!(
        client_jar_property(&command),
        Some("C:/mc/versions/1.21.1/1.21.1.jar"),
        "-Dminecraft.client.jar 必须保留"
    );
}

/// ③ 反向断言：1.12.2 Forge 走 `LaunchWrapper`，原版 jar **必须留在** `-cp`。
///
/// 依据：LaunchWrapper 用 URLClassLoader 从 classpath 找原版类（`analyse/02` §3.3 的
/// `LAUNCH_WRAPPER` 约束同源）。去掉它会直接 `NoClassDefFoundError`/黑屏。
///
/// 抓得住：判据被写成「有加载器就去掉」（一刀切）。
/// 抓不住：其它 ≤1.12 的 Forge/LiteLoader/OptiFine 混合栈——同一个主类，行为相同。
#[test]
fn legacy_forge_keeps_the_vanilla_jar_on_classpath() {
    let (command, _) = argv_for("1.12.2", FORGE_1_12_2, VANILLA_1_12_2);
    let entries = classpath_entries(&command);
    assert_eq!(
        command.main_class, "net.minecraft.launchwrapper.Launch",
        "夹具必须真的落在 LaunchWrapper 分支"
    );
    assert!(
        classpath_has_vanilla(&command, "1.12.2"),
        "1.12.2 Forge 的 -cp 必须仍含原版 jar：{entries:?}"
    );
    assert_eq!(
        client_jar_property(&command),
        Some("C:/mc/versions/1.12.2/1.12.2.jar"),
        "-Dminecraft.client.jar 不受影响"
    );
}

/// ④ 原版（无加载器）：classpath 不变，原版 jar 仍在末位。
///
/// 抓得住：判据退化成「只要是 Minecraft 就去掉」。
/// 抓不住：原版 + OptiFine/LiteLoader 等非 Forge 加载器——它们各有主类，本判据不命中。
#[test]
fn vanilla_keeps_the_vanilla_jar_on_classpath() {
    let (command, _) = argv_for("1.20.1", VANILLA_1_20_1, VANILLA_1_20_1);
    let entries = classpath_entries(&command);
    assert_eq!(command.main_class, "net.minecraft.client.main.Main");
    assert!(
        classpath_has_vanilla(&command, "1.20.1"),
        "原版的 -cp 必须仍含主 jar：{entries:?}"
    );
    let last = entries.last().expect("-cp 不应为空");
    assert!(
        last.ends_with("versions/1.20.1/1.20.1.jar"),
        "主 jar 仍应在 classpath 末位：{entries:?}"
    );
}

/// ⑤ 边界：1.13~1.16 的 `cpw.mods.modlauncher.Launcher` **不**在本判据内。
///
/// 这一代的模块路径由 JSON 显式 `-p` 给出，`-cp` 不参与模块层；原版 jar 留在 classpath
/// 只会有同名类遮蔽（库在前、补丁 jar 胜出），不会触发重复导出。没有真机证据前不动它。
///
/// 抓得住：判据从「`BootstrapLauncher`」放宽成「任何 ModLauncher 系主类」。
/// 抓不住：Forge 1.13~1.16 与 1.17+ 在启动机制上的真实差异（只能靠上游实现与 HMCL 的分派参照）。
#[test]
fn modlauncher_forge_keeps_the_vanilla_jar_on_classpath() {
    let (command, _) = argv_for("1.16.5", FORGE_1_16_5, VANILLA_1_16_5);
    assert_eq!(command.main_class, "cpw.mods.modlauncher.Launcher");
    assert!(
        classpath_has_vanilla(&command, "1.16.5"),
        "Forge 1.16.5（ModLauncher）不在本轮修改面内，-cp 保持原样：{:?}",
        classpath_entries(&command)
    );
}
