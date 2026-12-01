//! M609：presenter 真启动装配点（[`build_request_with`]）必须把加载器真的填进
//! `AdapterOptions`，而且判据来自**继承链清单**而不是版本 id 猜串。
//!
//! 以前的形态：`AdapterOptions::strict()` 留 `ModLoaderKind::Vanilla`，于是
//! `jvm_args` 的 `is_fml_like` 分支与 `defaults::environment` 的加载器环境变量对真实实例
//! 恒不命中——单测绿、产品路径永远走不到。这里每个用例都从磁盘上的版本 JSON 走**整条装配链**
//! （`build_request_with` → `assemble`），断言最终 argv / env 里出现具体参数。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use unlucky_core::game::java::JavaRequirement;
use unlucky_core::game::library::MavenCoordinate;
use unlucky_core::launch::args_table::{assemble, AssembledCommand};
use unlucky_core::launch::platform::{OsFamily, PlatformCtx};
use unlucky_core::launch::request::{JavaSelection, LaunchRequest, ModLoaderKind};

use super::*;

/// 一次性临时数据根（与本目录其它用例同一个写法：不引第三方 tempfile）。
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ull-m609-modloader-{tag}-{}-{seq}",
            std::process::id()
        ));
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

fn write_version(env: &HostEnv, id: &str, json: &str) {
    write_file(&env.game.version_json(id), json);
}

/// 写一个真实存在的（空）库 jar：严格 classpath 下装配才不会因缺组件失败。
fn write_library(env: &HostEnv, coordinate: &str) {
    let coordinate = MavenCoordinate::parse(coordinate).expect("库坐标");
    write_file(&env.game.library(&coordinate), "");
}

fn write_primary_jar(env: &HostEnv, id: &str) {
    write_file(&env.game.version_jar(id), "");
}

/// 真启动路径用的 JavaPick：装配段只消费它，不再探测（M331 的口径）。
fn java_pick() -> JavaPick {
    JavaPick {
        selection: JavaSelection::new("C:/java/bin/java.exe", 17, 64),
        summary: "Java 17".to_string(),
        required: JavaRequirement::table(17, None),
        mismatch: None,
        probed_major: Some(17),
    }
}

/// 1.12.2 原版层（两条加载器用例的父清单）。
const VANILLA_1_12_2: &str = r#"{
  "id": "1.12.2",
  "type": "release",
  "mainClass": "net.minecraft.client.main.Main",
  "assets": "1.12",
  "assetIndex": { "id": "1.12" },
  "libraries": [],
  "arguments": {
    "game": ["--username", "${auth_player_name}", "--version", "${version_name}",
             "--gameDir", "${game_directory}"],
    "jvm": ["-Djava.library.path=${natives_directory}", "-cp", "${classpath}"]
  }
}"#;

/// 走**真启动**装配入口 + 组装，返回请求与最终命令。
fn assemble_for(env: &HostEnv, version_id: &str) -> (LaunchRequest, AssembledCommand) {
    let target = LaunchTarget {
        id: "inst-m609".to_string(),
        name: "生存服".to_string(),
        version_id: version_id.to_string(),
        account: None,
    };
    let (request, _warnings) = build_request_with(env, &target, java_pick()).expect("装配应成功");
    let ctx = PlatformCtx::new(OsFamily::Windows, "x86_64");
    let command = assemble(&request, &ctx).expect("组装应成功");
    (request, command)
}

fn env_value<'a>(command: &'a AssembledCommand, key: &str) -> Option<&'a str> {
    command
        .env
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

fn has_fml_args(command: &AssembledCommand) -> bool {
    command
        .args
        .iter()
        .any(|arg| arg == "-Dfml.ignoreInvalidMinecraftCertificates=true")
        && command
            .args
            .iter()
            .any(|arg| arg == "-Dfml.ignorePatchDiscrepancies=true")
}

/// 产品路径（GUI 点启动）：1.12.2-Forge 实例的清单里有 `net.minecraftforge:forge`。
///
/// 抓得住：装配点没填 `mod_loader`（回到 `strict()` 的 Vanilla）⇒ 两条 `-Dfml.*` 与
/// `FORGE_INSTALL` 都不会出现。
/// 抓不住：真进程起来之后 FML 认不认这些参数（那是 Forge 自己的事）。
#[test]
fn forge_instance_from_the_gui_path_reaches_the_fml_args() {
    let dir = TempDir::new("forge");
    let env = HostEnv::at_root(dir.path());
    write_version(&env, "1.12.2", VANILLA_1_12_2);
    write_version(
        &env,
        "1.12.2-forge-14.23.5.2860",
        r#"{
          "id": "1.12.2-forge-14.23.5.2860",
          "inheritsFrom": "1.12.2",
          "jar": "1.12.2",
          "mainClass": "net.minecraft.launchwrapper.Launch",
          "libraries": [{"name": "net.minecraftforge:forge:1.12.2-14.23.5.2860"}]
        }"#,
    );
    write_primary_jar(&env, "1.12.2");
    write_library(&env, "net.minecraftforge:forge:1.12.2-14.23.5.2860");

    let (request, command) = assemble_for(&env, "1.12.2-forge-14.23.5.2860");

    assert_eq!(
        request.mod_loader,
        ModLoaderKind::Forge,
        "装配点必须把清单里的 Forge 库翻成 Forge"
    );
    assert!(
        has_fml_args(&command),
        "Forge 的 is_fml_like 分支要走得到：{:?}",
        command.args
    );
    assert_eq!(env_value(&command, "FORGE_INSTALL"), Some("1"));
}

/// 整包导入后被重命名成中文名的实例：id 里没有 `forge`，清单还留着加载器库。
///
/// 抓得住：派生退化成「按版本 id 猜」（`contains("forge")` 那类）⇒ 这里判成原版。
/// 抓不住：清单里连库都被魔改掉的包（那时只能判原版，见 core 的 `mod_loader` 文档）。
#[test]
fn a_renamed_pack_still_reaches_the_fml_args() {
    let dir = TempDir::new("renamed");
    let env = HostEnv::at_root(dir.path());
    write_version(&env, "1.12.2", VANILLA_1_12_2);
    write_version(
        &env,
        "我的整合包 v3",
        r#"{
          "id": "我的整合包 v3",
          "inheritsFrom": "1.12.2",
          "jar": "1.12.2",
          "mainClass": "net.minecraft.launchwrapper.Launch",
          "libraries": [{"name": "net.minecraftforge:forge:1.12.2-14.23.5.2860"}]
        }"#,
    );
    write_primary_jar(&env, "1.12.2");
    write_library(&env, "net.minecraftforge:forge:1.12.2-14.23.5.2860");

    let (request, command) = assemble_for(&env, "我的整合包 v3");

    assert_eq!(request.mod_loader, ModLoaderKind::Forge);
    assert!(has_fml_args(&command), "{:?}", command.args);
}

/// OptiFine：清单里没有库坐标证据，版本 id 是唯一来源；`INST_OPTIFINE` 那一支以前恒不命中。
#[test]
fn optifine_instance_reaches_the_optifine_env_flag() {
    let dir = TempDir::new("optifine");
    let env = HostEnv::at_root(dir.path());
    write_version(
        &env,
        "1.20.1-OptiFine_HD_U_I6",
        r#"{
          "id": "1.20.1-OptiFine_HD_U_I6",
          "type": "release",
          "mainClass": "net.minecraft.client.main.Main",
          "assets": "5",
          "assetIndex": { "id": "5" },
          "libraries": [],
          "arguments": {
            "game": ["--username", "${auth_player_name}", "--gameDir", "${game_directory}"],
            "jvm": ["-cp", "${classpath}"]
          }
        }"#,
    );
    write_primary_jar(&env, "1.20.1-OptiFine_HD_U_I6");

    let (request, command) = assemble_for(&env, "1.20.1-OptiFine_HD_U_I6");

    assert_eq!(request.mod_loader, ModLoaderKind::OptiFine);
    assert_eq!(env_value(&command, "INST_OPTIFINE"), Some("1"));
    assert!(
        !has_fml_args(&command),
        "OptiFine 不是 FML 系：{:?}",
        command.args
    );
}

/// 原版反向锚：判据不能把谁都当加载器。
#[test]
fn vanilla_instance_gets_neither_fml_args_nor_loader_env() {
    let dir = TempDir::new("vanilla");
    let env = HostEnv::at_root(dir.path());
    write_version(&env, "1.12.2", VANILLA_1_12_2);
    write_primary_jar(&env, "1.12.2");

    let (request, command) = assemble_for(&env, "1.12.2");

    assert_eq!(request.mod_loader, ModLoaderKind::Vanilla);
    assert!(!has_fml_args(&command), "{:?}", command.args);
    for key in ["FORGE_INSTALL", "NEOFORGE_INSTALL", "INST_OPTIFINE"] {
        assert_eq!(env_value(&command, key), None, "{key} 不该出现");
    }
}
