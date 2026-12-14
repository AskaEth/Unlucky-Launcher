//! M718 CLI 端到端：`ull instances import` 的真实入口（解析 → 执行 → 两条输出 → 读回路径）。
//!
//! 用的都是**真磁盘**：`support::TempDir` 作数据根（`--data-dir`），外部根放在它的子目录
//! `<数据根>/HMCL/.minecraft`——规则②（配置根同级目录里的 `.minecraft`）会把它发现进来。
//! 外部文件哈希 / mtime 的比对复用 `adopt_test` 那一份全节点快照（`adopt_test/fixture.rs`）。
//!
//! 抓不住：真实启动（会往 `<外部根>/versions/<id>/natives` 写）、GUI 的并集去重、并发导入。

#[path = "adopt_test/fixture.rs"]
mod fixture;
#[path = "support/mod.rs"]
mod support;

use std::path::{Path, PathBuf};

use fixture::{assert_unchanged, snapshot, snapshot_opt};
use support::{parse_json, run_cli, TempDir};

/// 外部（或配置）根里的版本 id：**只**在外部根里出现，配置根里没有。
const VERSION: &str = "1.21.4";

/// 写一份最小可登记的版本 JSON + client jar。
fn write_version(game_root: &Path, id: &str) {
    let dir = game_root.join("versions").join(id);
    std::fs::create_dir_all(&dir).expect("建版本目录");
    let version = serde_json::json!({
        "id": id,
        "type": "release",
        "mainClass": "net.minecraft.client.main.Main",
        "assets": "5",
        "assetIndex": { "id": "5" },
        "arguments": {
            "game": ["--username", "${auth_player_name}", "--version", "${version_name}",
                     "--gameDir", "${game_directory}"],
            "jvm": ["-Djava.library.path=${natives_directory}", "-cp", "${classpath}"]
        },
        "libraries": [],
        "downloads": { "client": { "size": 4, "url": "http://example.invalid/client.jar" } }
    });
    std::fs::write(
        dir.join(format!("{id}.json")),
        serde_json::to_vec_pretty(&version).expect("序列化版本 JSON"),
    )
    .expect("写版本 JSON");
    std::fs::write(dir.join(format!("{id}.jar")), b"junk").expect("写 client jar");
}

/// 数据根 + 配置根（`<root>/.minecraft`，`foreign_data_root` 里只有 1.20.1）+ 外部根 1.21.4。
fn fixture_root(dir: &TempDir) -> PathBuf {
    let external = dir.path().join("HMCL").join(".minecraft");
    fixture::foreign_data_root(dir.path());
    write_version(&external, VERSION);
    external
}

fn import(dir: &TempDir, path: &Path, extra: &[&str]) -> (i32, String, String) {
    let owned = path.display().to_string();
    let data_dir = dir.arg();
    let mut args = vec![
        "instances",
        "import",
        owned.as_str(),
        "--json",
        "--data-dir",
        data_dir.as_str(),
    ];
    args.extend_from_slice(extra);
    run_cli(&args)
}

/// 导入后 `instances list` 与 `launch --dry-run` 指向**同一个外部根**。
///
/// 抓得住：
/// - id 里没带根（`list` 的 `version_present` 会用配置根算，而配置根里没有 1.21.4 ⇒ false）；
/// - `launch` 的装配仍读配置根（版本 JSON 只有外部根有 ⇒ `version_missing`，退出码 1）；
/// - 导入写外部根（快照比对）。
///
/// 抓不住：真实启动是否用这个根（会写 natives）；GUI 的懒创建是否同 id。
#[test]
fn import_points_list_and_launch_at_the_same_external_root() {
    let dir = TempDir::new("import-create");
    let external = fixture_root(&dir);
    let version_dir = external.join("versions").join(VERSION);
    let before = snapshot(&external);
    assert!(
        matches!(before.get("."), Some(fixture::Node::Dir { .. })),
        "快照必须含目录节点，否则「凭空建个空目录」看不出来"
    );

    let (code, stdout, stderr) = import(&dir, &version_dir, &[]);
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    let data = parse_json(&stdout)["data"].clone();
    assert_eq!(data["dry_run"], false);
    assert_eq!(data["already_imported"], false);
    assert_eq!(data["version_id"], VERSION);
    assert_eq!(data["source"], "extra", "HMCL 根是规则②的 Extra");
    assert_eq!(data["instance"]["created"], true);
    assert_eq!(data["instance"]["run_dir_source"], "instance_dir");
    let id = data["instance"]["id"].as_str().expect("实例 id");
    assert!(id.starts_with("ext-"), "外部实例 id 必须是 ext-：{id}");
    let name = data["instance"]["name"].as_str().expect("展示名");
    assert!(
        name.contains("HMCL"),
        "外部根的缺省展示名必须带根路径（否则两个根同名版本会撞名）：{name}"
    );
    let after = snapshot(&external);
    assert_unchanged(&before, &after, "import 之后");

    // `instances list`：`version_present` 必须按这个实例自己的根算（配置根里没有 1.21.4）。
    let (code, stdout, stderr) =
        run_cli(&["instances", "list", "--json", "--data-dir", &dir.arg()]);
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    let listed = parse_json(&stdout);
    let rows = listed["data"]["instances"].as_array().expect("instances");
    let row = rows
        .iter()
        .find(|row| row["id"] == id)
        .expect("导入的实例要在列表里");
    assert_eq!(
        row["version_present"], true,
        "列表仍用配置根算 version_present（配置根里没有 {VERSION}）：{row}"
    );

    // `launch --dry-run`：版本 JSON 只在外部根，读错根就 `version_missing`（退出码 1）。
    let (code, stdout, stderr) = run_cli(&[
        "launch",
        id,
        "--dry-run",
        "--json",
        "--data-dir",
        &dir.arg(),
    ]);
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    let plan = parse_json(&stdout);
    assert_eq!(plan["data"]["version_id"], VERSION);
    assert_eq!(plan["data"]["instance_found"], true);
}

/// 重复导入：成功、`created:false` / `already_imported:true`、`profiles.json` 逐字节不变、
/// 列表仍一条、**连数据根锁锚点都不建**。
///
/// 抓得住：幂等被做成错误退出；第二次生成第二条档案；第二次取锁（`.lock` 锚点会重现）。
/// 抓不住：两个进程并发导入（需要单独持锁用例）。
#[test]
fn importing_the_same_root_and_version_twice_is_a_zero_write_success() {
    let dir = TempDir::new("import-idempotent");
    let external = fixture_root(&dir);
    let version_dir = external.join("versions").join(VERSION);
    let (code, stdout, stderr) = import(&dir, &version_dir, &[]);
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    let first = parse_json(&stdout)["data"].clone();
    let id = first["instance"]["id"]
        .as_str()
        .expect("实例 id")
        .to_string();
    let profiles = dir.path().join(".ULL").join("config").join("profiles.json");
    let profiles_before = std::fs::read(&profiles).expect("第一次导入应写 profiles.json");
    // 删掉锁锚点：第二次如果取锁，这个文件会重现（先删再取快照，否则「不变」里含它）。
    let lock = dir.path().join(".ULL").join(".lock");
    let _ = std::fs::remove_file(&lock);
    let before = snapshot(dir.path());

    let (code, stdout, stderr) = import(&dir, &version_dir, &[]);
    assert_eq!(
        code, 0,
        "重复导入必须是成功：stdout={stdout}\nstderr={stderr}"
    );
    let second = parse_json(&stdout)["data"].clone();
    assert_eq!(second["dry_run"], false);
    assert_eq!(second["already_imported"], true);
    assert_eq!(second["instance"]["created"], false);
    assert_eq!(second["instance"]["id"], id);
    assert_eq!(
        std::fs::read(&profiles).expect("profiles.json"),
        profiles_before,
        "重复导入不许改 profiles.json"
    );
    assert!(
        snapshot_opt(&lock).is_none(),
        "重复导入在校验那一拍就返回，不该取数据根锁（会建 .lock 锚点）"
    );

    let after = snapshot(dir.path());
    assert_unchanged(&before, &after, "重复导入之后的数据根");

    let (code, stdout, _) = run_cli(&["instances", "list", "--json", "--data-dir", &dir.arg()]);
    assert_eq!(code, 0);
    assert_eq!(
        parse_json(&stdout)["data"]["instances"]
            .as_array()
            .expect("instances")
            .len(),
        1,
        "列表仍只有一条"
    );
}

/// `--dry-run`：零写入（连 `.ULL` 都不建）、`instance.id` / `config_path` 为 null。
#[test]
fn dry_run_returns_no_id_and_writes_nothing() {
    let dir = TempDir::new("import-dry");
    let external = fixture_root(&dir);
    let version_dir = external.join("versions").join(VERSION);
    let before = snapshot(&external);

    let (code, stdout, stderr) = import(&dir, &version_dir, &["--dry-run"]);
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    let data = parse_json(&stdout)["data"].clone();
    assert_eq!(data["dry_run"], true);
    assert!(
        data["instance"]["id"].is_null(),
        "dry-run 不给假 id：{data}"
    );
    assert!(data["instance"]["config_path"].is_null());
    assert_eq!(data["instance"]["created"], false);
    assert!(
        data["candidate"].is_object(),
        "dry-run 要带落点判据：{data}"
    );
    let after = snapshot(&external);
    assert_unchanged(&before, &after, "--dry-run 之后");
    assert!(
        snapshot_opt(&dir.path().join(".ULL")).is_none(),
        "--dry-run 连配置目录都不许建"
    );
}

/// 根不在发现表 ⇒ 退出码 1 + `adopt_import_root_not_discovered`，外部根零写入。
///
/// 抓得住：import 静默接受一个反查不回去的根（启动会去配置根找版本）。
/// 抓不住：那个根后来被移进发现表（下一次调用自然覆盖）。
#[test]
fn a_root_outside_the_discovery_table_is_rejected() {
    let dir = TempDir::new("import-undiscovered");
    fixture::foreign_data_root(dir.path());
    // 数据根**之外**（temp 目录的另一侧）：配置根的父目录是数据根，规则②只扫它的子目录。
    let outside = std::env::temp_dir().join(format!(
        "ull-import-outside-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos())
    ));
    let _ = std::fs::remove_dir_all(&outside);
    let game = outside.join(".minecraft");
    write_version(&game, VERSION);
    let before = snapshot(&outside);

    let (code, stdout, _) = import(&dir, &game.join("versions").join(VERSION), &[]);
    assert_eq!(code, 1, "{stdout}");
    let value = parse_json(&stdout);
    assert_eq!(value["ok"], false);
    assert_eq!(
        value["error"]["code"], "adopt_import_root_not_discovered",
        "{stdout}"
    );
    let after = snapshot(&outside);
    assert_unchanged(&before, &after, "被拒绝的导入之后");
    std::fs::remove_dir_all(&outside).ok();
}

/// 游戏根不猜版本：没给 `--version` 是用法错误；给了就能导入。
#[test]
fn a_game_root_needs_an_explicit_version() {
    let dir = TempDir::new("import-root");
    let external = fixture_root(&dir);

    let (code, stdout, _) = import(&dir, &external, &[]);
    assert_eq!(code, 1, "{stdout}");
    let value = parse_json(&stdout);
    assert_eq!(value["error"]["code"], "usage");
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("--version"),
        "{stdout}"
    );

    let (code, stdout, stderr) = import(&dir, &external, &["--version", VERSION]);
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    assert_eq!(parse_json(&stdout)["data"]["version_id"], VERSION);
}

/// 两个根里的同名版本共存：两个 `ext-` id、两条列表、外部那条名字带根路径。
///
/// 抓得住：id 里漏掉根（两条撞成一个 id）；`registered_for` 的根盲判据把第二个根误挡成
/// 「已登记」；缺省名不带根路径（两条同名磁贴）。
#[test]
fn the_same_version_in_two_roots_coexists() {
    let dir = TempDir::new("import-two-roots");
    let external = fixture_root(&dir);
    // 配置根里也放一个**同名**版本。
    write_version(&dir.path().join(".minecraft"), VERSION);

    let configured = dir.path().join(".minecraft");
    let (code, stdout, stderr) = import(&dir, &configured, &["--version", VERSION]);
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    let first = parse_json(&stdout)["data"].clone();
    let (code, stdout, stderr) = import(
        &dir,
        &external.join("versions").join(VERSION),
        &["--version", VERSION],
    );
    assert_eq!(code, 0, "stdout={stdout}\nstderr={stderr}");
    let second = parse_json(&stdout)["data"].clone();

    let first_id = first["instance"]["id"].as_str().expect("配置根 id");
    let second_id = second["instance"]["id"].as_str().expect("外部根 id");
    assert_ne!(first_id, second_id, "两个根的同名版本必须是两个 id");
    assert!(first_id.starts_with("ext-") && second_id.starts_with("ext-"));
    assert_eq!(first["instance"]["name"], VERSION, "配置根保持版本 id");
    assert!(
        second["instance"]["name"]
            .as_str()
            .expect("外部名")
            .contains("HMCL"),
        "外部根的名字要带根路径：{}",
        second["instance"]["name"]
    );

    let (code, stdout, _) = run_cli(&["instances", "list", "--json", "--data-dir", &dir.arg()]);
    assert_eq!(code, 0);
    let listed = parse_json(&stdout);
    let rows = listed["data"]["instances"].as_array().expect("instances");
    assert_eq!(rows.len(), 2, "两个根的两条实例：{rows:?}");
    assert!(
        rows.iter().all(|row| row["version_present"] == true),
        "{rows:?}"
    );
}
