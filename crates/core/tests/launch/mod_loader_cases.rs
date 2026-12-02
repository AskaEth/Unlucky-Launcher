//! `ModLoaderKind` 的派生（M609）：清单库坐标是权威、版本 id 是兜底，且每条分叉在产品管道里
//! 真的能走到。
//!
//! 这里守两件事：
//! 1. [`detect`] 的判据（清单优先、id 兜底、多家同时命中时的取舍），并与导出侧
//!    `addon::export::read_instance_snapshot` 对**同一份磁盘清单**交叉核对；
//! 2. 装配管道（`detect` → `AdapterOptions.mod_loader` → `build_request` → `assemble`）下，
//!    `jvm_args` 的 `is_fml_like` 分支与 `defaults::environment` 的加载器分支真的产出参数/
//!    环境变量——**断言具体 argv 与 env，而不是只看 `mod_loader` 被赋值**。

use std::path::PathBuf;

use unlucky_core::game::{self, VersionJson};
use unlucky_core::launch::mod_loader::detect;

use crate::prelude::*;

/// 用一份清单 + 版本 id 走完整适配/组装链（宽松 classpath：本用例只关心加载器分叉）。
fn assemble_manifest(manifest_json: &str, version_id: &str, main_class: &str) -> AssembledCommand {
    let resolved = VersionJson::from_json_str(manifest_json).expect("清单应能解析");
    let jvm = vec!["-cp".to_string(), "${classpath}".to_string()];
    let game = vec![
        "--username".to_string(),
        "${auth_player_name}".to_string(),
        "--gameDir".to_string(),
        "${game_directory}".to_string(),
    ];
    let libraries = vec![LibraryInput::new(
        PathBuf::from("C:/mc/libraries/lib.jar"),
        "org.example:lib:1",
    )];
    let snapshot = SnapshotInput {
        version_name: Some(version_id),
        game_version: Some("1.12.2"),
        main_class: Some(main_class),
        jvm_arguments: &jvm,
        game_arguments: &game,
        libraries: &libraries,
        primary_jar: PathBuf::from("C:/mc/versions/1.12.2/1.12.2.jar"),
        game_dir: PathBuf::from("C:/mc"),
        assets_index: Some("5"),
        natives_dir: PathBuf::from("C:/mc/natives"),
        library_dir: PathBuf::from("C:/mc/libraries"),
        assets_root: PathBuf::from("C:/mc/assets"),
        game_assets: PathBuf::from("C:/mc/assets"),
        ..SnapshotInput::minimal(version_id, "")
    };
    let mut options = AdapterOptions::strict();
    options.check_classpath = false;
    options.java = JavaSelection::new("C:/java/bin/java.exe", 17, 64);
    options.mod_loader = detect(&resolved, version_id);
    let ctx = PlatformCtx::new(OsFamily::Windows, "x86_64");
    let output = build_request(&snapshot, options);
    assemble(&output.request, &ctx).expect("组装应成功")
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

/// 清单里的 Forge 库坐标 ⇒ `is_fml_like` 分支真的产出两条 `-Dfml.*`。
#[test]
fn forge_libraries_reach_the_fml_jvm_args() {
    let command = assemble_manifest(
        r#"{"id":"1.12.2-forge-14.23.5.2860",
            "libraries":[{"name":"net.minecraftforge:forge:1.12.2-14.23.5.2860"}]}"#,
        "1.12.2-forge-14.23.5.2860",
        "net.minecraft.launchwrapper.Launch",
    );
    assert!(
        has_fml_args(&command),
        "Forge 必须走到 is_fml_like 分支：{:?}",
        command.args
    );
    assert_eq!(env_value(&command, "FORGE_INSTALL"), Some("1"));
}

/// NeoForge 1.20.1 的库坐标落在 `net.neoforged:forge`（还叫 forge 那代），同一份清单还会有
/// `net.minecraftforge:fmlloader` 这类拆分包——判据必须给出 NeoForge，而不是 Forge。
#[test]
fn neoforge_1_20_1_split_packages_still_count_as_neoforge() {
    let command = assemble_manifest(
        r#"{"id":"1.20.1-neoforge-47.1.106",
            "libraries":[
              {"name":"net.minecraftforge:fmlloader:1.20.1-47.1.106"},
              {"name":"net.neoforged:forge:1.20.1-47.1.106"}]}"#,
        "1.20.1-neoforge-47.1.106",
        "cpw.mods.bootstraplauncher.BootstrapLauncher",
    );
    assert!(has_fml_args(&command), "{:?}", command.args);
    assert_eq!(
        env_value(&command, "NEOFORGE_INSTALL"),
        Some("1"),
        "NeoForge 的证据要压过同清单里的 Forge 拆分包"
    );
    assert_eq!(env_value(&command, "FORGE_INSTALL"), None);
}

/// LiteLoader 也在 `is_fml_like` 里（`-Dfml.*` 下发），环境变量是它自己那支。
#[test]
fn liteloader_libraries_reach_the_fml_jvm_args() {
    let command = assemble_manifest(
        r#"{"id":"1.12.2-liteloader-SNAPSHOT",
            "libraries":[{"name":"com.mumfrey:liteloader:1.12.2-SNAPSHOT"}]}"#,
        "1.12.2-liteloader-SNAPSHOT",
        "net.minecraft.launchwrapper.Launch",
    );
    assert!(has_fml_args(&command), "{:?}", command.args);
    assert_eq!(env_value(&command, "LITELOADER_INSTALL"), Some("1"));
}

/// OptiFine 没有仓库内的库坐标证据：版本 id 是唯一来源，走 `INST_OPTIFINE` 那一支
/// （`defaults::environment` 的 OptiFine 分支在 M609 之前恒不命中）。
#[test]
fn optifine_id_fills_the_optifine_env_flag() {
    let command = assemble_manifest(
        r#"{"id":"1.20.1-OptiFine_HD_U_I6","libraries":[]}"#,
        "1.20.1-OptiFine_HD_U_I6",
        "net.minecraft.client.main.Main",
    );
    assert_eq!(env_value(&command, "INST_OPTIFINE"), Some("1"));
    assert!(
        !has_fml_args(&command),
        "OptiFine 不是 FML 系：{:?}",
        command.args
    );
}

/// Fabric / Quilt 只下发自己的 `*_INSTALL`，**不**带 `-Dfml.*`（`is_fml_like` 不含它们）。
#[test]
fn fabric_and_quilt_get_their_env_but_not_fml_args() {
    let fabric = assemble_manifest(
        r#"{"id":"1.20.4-fabric-0.16.5",
            "libraries":[{"name":"net.fabricmc:fabric-loader:0.16.5"}]}"#,
        "1.20.4-fabric-0.16.5",
        "net.fabricmc.loader.impl.launch.knot.KnotClient",
    );
    assert_eq!(env_value(&fabric, "FABRIC_INSTALL"), Some("1"));
    assert!(!has_fml_args(&fabric), "{:?}", fabric.args);

    let quilt = assemble_manifest(
        r#"{"id":"1.20.4-quilt-0.27.0",
            "libraries":[{"name":"org.quiltmc:quilt-loader:0.27.0"}]}"#,
        "1.20.4-quilt-0.27.0",
        "org.quiltmc.loader.impl.launch.knot.KnotClient",
    );
    assert_eq!(env_value(&quilt, "QUILT_INSTALL"), Some("1"));
    assert!(!has_fml_args(&quilt), "{:?}", quilt.args);
}

/// 原版：两个分支都不该被走到（反向锚——判据不能「谁都当加载器」）。
#[test]
fn vanilla_gets_neither_fml_args_nor_loader_env() {
    let command = assemble_manifest(
        r#"{"id":"1.20.1","libraries":[{"name":"org.lwjgl:lwjgl:3.3.2"}]}"#,
        "1.20.1",
        "net.minecraft.client.main.Main",
    );
    assert!(!has_fml_args(&command), "{:?}", command.args);
    for key in [
        "FORGE_INSTALL",
        "NEOFORGE_INSTALL",
        "FABRIC_INSTALL",
        "QUILT_INSTALL",
        "LITELOADER_INSTALL",
        "INST_OPTIFINE",
    ] {
        assert_eq!(env_value(&command, key), None, "{key} 不该出现");
    }
}

/// 整包导入后被重命名成 `我的整合包`（id 里没有加载器痕迹）：清单库坐标仍然认得出。
#[test]
fn a_renamed_pack_is_recognized_from_its_libraries() {
    let manifest = VersionJson::from_json_str(
        r#"{"id":"我的整合包 v3",
            "libraries":[{"name":"net.minecraftforge:forge:1.12.2-14.23.5.2860"}]}"#,
    )
    .expect("清单");
    assert_eq!(detect(&manifest, "我的整合包 v3"), ModLoaderKind::Forge);
}

/// 清单认不出加载器时退回版本 id（全仓唯一的 id 解析入口）。
#[test]
fn a_bare_manifest_falls_back_to_the_version_id() {
    let manifest = VersionJson::from_json_str(r#"{"id":"1.12.2","libraries":[]}"#).expect("清单");
    assert_eq!(detect(&manifest, "1.12.2"), ModLoaderKind::Vanilla);
    assert_eq!(
        detect(&manifest, "1.12.2-OptiFine_HD_U_C7"),
        ModLoaderKind::OptiFine
    );
    assert_eq!(
        detect(&manifest, "1.12.2-LiteLoader"),
        ModLoaderKind::LiteLoader
    );
}

/// 与导出侧同一张坐标表的**交叉核对**：同一份磁盘清单，`detect` 与
/// `addon::export::read_instance_snapshot` 必须给出同一家（防两份表各漂一边）。
#[test]
fn detect_agrees_with_the_exporter_on_the_same_disk_manifest() {
    use unlucky_core::addon::export::read_instance_snapshot;
    use unlucky_core::addon::LoaderKind as PackKind;

    let root = temp_dir("mod-loader-cross");
    write_layer(&root, "1.20.1", r#"{"id":"1.20.1","libraries":[]}"#);
    let layers: [(&str, &str, PackKind, ModLoaderKind); 4] = [
        (
            "1.20.1-fabric-0.15.11",
            r#"{"id":"1.20.1-fabric-0.15.11","inheritsFrom":"1.20.1",
                "libraries":[{"name":"net.fabricmc:fabric-loader:0.15.11"}]}"#,
            PackKind::Fabric,
            ModLoaderKind::Fabric,
        ),
        (
            "1.20.1-quilt-0.24.0",
            r#"{"id":"1.20.1-quilt-0.24.0","inheritsFrom":"1.20.1",
                "libraries":[{"name":"org.quiltmc:quilt-loader:0.24.0"}]}"#,
            PackKind::Quilt,
            ModLoaderKind::Quilt,
        ),
        (
            "1.20.1-forge-47.2.0",
            r#"{"id":"1.20.1-forge-47.2.0","inheritsFrom":"1.20.1",
                "libraries":[{"name":"net.minecraftforge:forge:1.20.1-47.2.0:universal"}]}"#,
            PackKind::Forge,
            ModLoaderKind::Forge,
        ),
        (
            "1.20.1-neoforge-47.1.106",
            r#"{"id":"1.20.1-neoforge-47.1.106","inheritsFrom":"1.20.1",
                "libraries":[{"name":"net.neoforged:neoforge:1.20.1-47.1.106"}]}"#,
            PackKind::NeoForge,
            ModLoaderKind::NeoForge,
        ),
    ];
    for (id, json, pack, expected) in layers {
        write_layer(&root, id, json);
        let resolved = resolve_from_disk(&root, id);
        assert_eq!(detect(&resolved, id), expected, "{id} 的派生");
        let snapshot = read_instance_snapshot(&root, Some(id)).expect("导出侧应能读同一份清单");
        assert_eq!(
            snapshot.loaders.first().map(|loader| loader.kind),
            Some(pack),
            "{id} 的导出侧认定"
        );
    }
}

fn write_layer(root: &std::path::Path, id: &str, json: &str) {
    let dir = root.join("versions").join(id);
    std::fs::create_dir_all(&dir).expect("建版本目录");
    std::fs::write(dir.join(format!("{id}.json")), json).expect("写版本 JSON");
}

/// 用 `game::resolve` 读盘解析（与两条真启动路径同一个继承链口径）。
fn resolve_from_disk(root: &std::path::Path, id: &str) -> VersionJson {
    let read = |wanted: &str| -> Option<VersionJson> {
        let path = root
            .join("versions")
            .join(wanted)
            .join(format!("{wanted}.json"));
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| VersionJson::from_json_str(&text).ok())
    };
    let manifest = read(id).expect("根清单必须存在");
    game::resolve(&read, &manifest).expect("继承链应能解析")
}
