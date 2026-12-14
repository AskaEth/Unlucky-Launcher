//! `mods list` / `saves list` 的端到端用例（M658）。
//!
//! 走真入口 [`crate::run`]（`--data-dir` 钉在临时目录），**真磁盘**上铺实例清单、实例设置与
//! `mods/` / `saves/` 夹具；断言的是 `--json` 信封与人读行，不是内部函数返回值。
//!
//! 覆盖两条最容易漂的边界：
//! - 运行目录必须按实例设置派生（`custom` / 全局 `shared` 各一条），不是「永远是 `.minecraft`」；
//! - 目录不存在 = 空结果（退出码 0），不是错误；坏条目要带具名原因进 `skipped`。

use super::test_support::{
    parse_json, run_cli, write_custom_instance, write_launcher_config, write_profile, TempDir,
    INSTANCE_ID,
};

#[test]
fn mods_list_reads_the_instance_custom_run_dir_and_reports_skips() {
    let temp = TempDir::new("mods");
    let root = temp.path();
    write_profile(root, "生存", "1.20.1");
    let run_dir = root.join("run");
    write_custom_instance(root, &run_dir);
    let mods = run_dir.join("mods");
    std::fs::create_dir_all(&mods).expect("建 mods");
    std::fs::write(mods.join("sodium.jar"), b"0123456789").expect("写 mod");
    std::fs::write(mods.join("iris.jar.disabled"), b"0123456789").expect("写禁用 mod");
    std::fs::create_dir_all(mods.join("folder")).expect("建一个目录条目");

    let (code, stdout, stderr) =
        run_cli(&["mods", "list", "生存", "--json", "--data-dir", &temp.arg()]);
    assert_eq!(code, 0, "stdout={stdout} stderr={stderr}");
    let value = parse_json(&stdout);
    let data = &value["data"];
    assert_eq!(data["instance"], INSTANCE_ID);
    assert_eq!(data["exists"], true, "{data}");
    assert_eq!(data["enabled"], 1, "{data}");
    assert_eq!(data["disabled"], 1, "{data}");
    assert!(
        data["dir"].as_str().unwrap_or_default().ends_with("mods"),
        "{data}"
    );
    let entries = data["entries"].as_array().expect("entries 数组");
    assert!(
        entries
            .iter()
            .any(|entry| entry["file"] == "sodium.jar" && entry["enabled"] == true),
        "{data}"
    );
    assert!(
        entries
            .iter()
            .any(|entry| entry["file"] == "iris.jar.disabled" && entry["enabled"] == false),
        "{data}"
    );
    assert!(
        data["skipped"]
            .as_array()
            .expect("skipped 数组")
            .iter()
            .any(|skip| skip["file"] == "folder" && skip["reason"] == "not_a_file"),
        "目录条目要带具名原因进 skipped：{data}"
    );

    // 人读：同一个事实的另一副面孔（文件原名 + 启停两档）。
    let (code, stdout, stderr) = run_cli(&["mods", "list", "生存", "--data-dir", &temp.arg()]);
    assert_eq!(code, 0, "stderr={stderr}");
    assert!(stdout.contains("sodium.jar"), "{stdout}");
    assert!(stdout.contains("[启用]"), "{stdout}");
    assert!(stdout.contains("[禁用]"), "{stdout}");
    assert!(stdout.contains("共 2 个（启用 1 / 禁用 1）"), "{stdout}");
}

#[test]
fn mods_list_missing_dir_is_an_empty_result_not_an_error() {
    let temp = TempDir::new("mods-empty");
    let root = temp.path();
    write_profile(root, "生存", "1.20.1");
    write_launcher_config(
        root,
        serde_json::json!({ "instances": { "mode": "shared" } }),
    );
    // 共享档的运行目录是 `<数据根>/.minecraft`；不建 mods/。
    std::fs::create_dir_all(root.join(".minecraft")).expect("建 .minecraft");

    let (code, stdout, stderr) =
        run_cli(&["mods", "list", "生存", "--json", "--data-dir", &temp.arg()]);
    assert_eq!(code, 0, "stderr={stderr}");
    let data = &parse_json(&stdout)["data"];
    assert_eq!(data["exists"], false, "{data}");
    assert_eq!(data["entries"].as_array().map(Vec::len), Some(0), "{data}");
}

#[test]
fn saves_list_reads_worlds_and_screenshots_from_the_shared_root() {
    let temp = TempDir::new("saves");
    let root = temp.path();
    write_profile(root, "生存", "1.20.1");
    write_launcher_config(
        root,
        serde_json::json!({ "instances": { "mode": "shared" } }),
    );
    let saves = root.join(".minecraft").join("saves").join("World A");
    std::fs::create_dir_all(&saves).expect("建世界目录");
    std::fs::write(saves.join("level.dat"), b"level").expect("写 level.dat");
    std::fs::write(saves.join("icon.png"), b"png").expect("写图标");
    let screenshots = root.join(".minecraft").join("screenshots");
    std::fs::create_dir_all(&screenshots).expect("建截图目录");
    std::fs::write(screenshots.join("2026-01-02_03.04.05.png"), b"png").expect("写截图");

    let (code, stdout, stderr) =
        run_cli(&["saves", "list", "生存", "--json", "--data-dir", &temp.arg()]);
    assert_eq!(code, 0, "stdout={stdout} stderr={stderr}");
    let data = &parse_json(&stdout)["data"];
    assert_eq!(data["exists"], true, "{data}");
    assert_eq!(data["worlds"].as_array().map(Vec::len), Some(1), "{data}");
    assert_eq!(data["worlds"][0]["dir"], "World A", "{data}");
    assert_eq!(data["worlds"][0]["icon"], true, "{data}");
    assert_eq!(data["screenshots_exists"], true, "{data}");
    assert_eq!(
        data["screenshots"].as_array().map(Vec::len),
        Some(1),
        "{data}"
    );
    assert_eq!(data["counts"]["worlds"], 1, "{data}");
    assert_eq!(data["counts"]["screenshots"], 1, "{data}");

    let (code, stdout, stderr) = run_cli(&["saves", "list", "生存", "--data-dir", &temp.arg()]);
    assert_eq!(code, 0, "stderr={stderr}");
    assert!(stdout.contains("World A"), "{stdout}");
    assert!(stdout.contains("2026-01-02_03.04.05.png"), "{stdout}");
    assert!(stdout.contains("截图 1 张"), "{stdout}");
}

#[test]
fn an_unknown_instance_is_a_named_user_error() {
    let temp = TempDir::new("missing");
    let (code, stdout, stderr) =
        run_cli(&["saves", "list", "nope", "--json", "--data-dir", &temp.arg()]);
    assert_eq!(code, 1, "stdout={stdout} stderr={stderr}");
    let value = parse_json(&stdout);
    assert_eq!(value["ok"], false, "{value}");
    assert_eq!(value["error"]["code"], "not_found", "{value}");
    assert!(
        value["error"]["hint"]
            .as_str()
            .unwrap_or_default()
            .contains("instances list"),
        "错误要给出下一步：{value}"
    );
}
