//! M729：多游戏根的判据（A 根选择 / B `ext-` id / C 外部根零写入）。
//!
//! 为什么单独一个文件：`host/adopt/tests.rs` 已贴 400 行硬线；夹具与 `recv` 仍在上层，
//! 这里只放「根选择器」这一族的用例。

use super::*;

/// 扫描结果里的版本 id（按回程顺序）。
pub(super) fn ids(scan: &crate::dto::AdoptScanView) -> Vec<String> {
    scan.candidates
        .iter()
        .map(|candidate| candidate.version_id.clone())
        .collect()
}

/// 面板/请求里的根路径写法（与 `Form` 发给 host 的是同一份）。
fn display(path: &std::path::Path) -> String {
    path.display().to_string()
}

/// 档案清单（`profiles.json`）里的条目。
pub(super) fn profiles(fixture: &Fixture) -> Vec<serde_json::Value> {
    let text = std::fs::read_to_string(fixture.root.join(".ULL/config/profiles.json"))
        .expect("profiles.json 应被写出来");
    let value: serde_json::Value =
        serde_json::from_str(&text).expect("profiles.json 应是合法 JSON");
    value["profiles"]
        .as_array()
        .expect("profiles 是数组")
        .clone()
}

/// **A**：选哪个根，扫描结果就来自那个根的 `versions/`（两个根放不同版本）。
///
/// 抓得住：根选择器被忽略（永远扫配置根）、`source_root` 没进扫描参数。
#[test]
fn a_selected_root_decides_which_versions_are_listed() {
    let fixture = Fixture::new("roots-a");
    fixture.version("1.20.1", MANIFEST);
    fixture.version_at(&fixture.external_root(), "1.20.4", MANIFEST_1204);
    let env = fixture.env_with_external();

    let (tx, rx) = job::channel();
    spawn_scan(env.clone(), tx, None, 1);
    let AdoptEvent::Scan(scan) = recv(&rx) else {
        panic!("扫描应回 AdoptEvent::Scan");
    };
    assert_eq!(scan.versions_dir, fixture.game_root().join("versions"));
    assert_eq!(ids(&scan), ["1.20.1"], "默认根 = 配置根");
    assert_eq!(
        scan.roots.len(),
        2,
        "配置根 + 发现的外部根：{:?}",
        scan.roots
    );
    assert_eq!(scan.roots[0].source, InstanceSource::Configured);
    assert_eq!(scan.roots[1].source, InstanceSource::Extra);
    assert_eq!(scan.roots[1].path, fixture.external_root());
    // M738：设置里没有 `game.extra_roots` 时，来源 = 其他根的只有规则②③那一条。
    assert_eq!(
        scan.roots
            .iter()
            .filter(|root| root.source == InstanceSource::Extra)
            .count(),
        1,
        "没有额外根时不该多出行：{:?}",
        scan.roots
    );

    let (tx, rx) = job::channel();
    spawn_scan(env, tx, Some(display(&fixture.external_root())), 2);
    let AdoptEvent::Scan(scan) = recv(&rx) else {
        panic!("扫描应回 AdoptEvent::Scan");
    };
    assert_eq!(scan.versions_dir, fixture.external_root().join("versions"));
    assert_eq!(ids(&scan), ["1.20.4"], "只出现所选根的那条");
    assert_eq!(
        scan.source_root.as_deref(),
        Some(fixture.external_root().as_path())
    );
}

/// **B**：外部根确认 ⇒ `ext-<fnv64(根键, 版本)>`，列表只多一条；配置根显式选中仍是 UUID。
#[test]
fn an_external_root_confirms_with_the_ext_id_and_one_profile() {
    let fixture = Fixture::new("roots-b");
    fixture.version("1.20.1", MANIFEST);
    fixture.version_at(&fixture.external_root(), "1.20.4", MANIFEST_1204);
    let env = fixture.env_with_external();
    let root = fixture.external_root();
    let before_ext = tree(&root);

    let (tx, rx) = job::channel();
    spawn_adopt(
        env.clone(),
        tx,
        request_at("1.20.4", AdoptTargetView::InstanceDir, Some(&root)),
        Mode::Preview,
        1,
    );
    let AdoptEvent::Planned(plan) = recv(&rx) else {
        panic!("外部根预检应回 AdoptEvent::Planned");
    };
    assert!(
        !fixture.root.join(".ULL/config/profiles.json").exists(),
        "预检零写盘"
    );

    let (tx, rx) = job::channel();
    spawn_adopt(
        env.clone(),
        tx,
        request_at("1.20.4", AdoptTargetView::InstanceDir, Some(&root)),
        Mode::Confirm,
        2,
    );
    let AdoptEvent::Done(done) = recv(&rx) else {
        panic!("外部根确认应回 AdoptEvent::Done");
    };
    let expected = external_instance_id(&key_of(&root), "1.20.4");
    assert_eq!(done.instance_id, expected, "id 必须与 core 的公式同值");
    assert!(done.instance_id.starts_with("ext-"), "{}", done.instance_id);
    assert_eq!(done.run_dir, plan.run_dir, "确认的落点必须与预检一致");
    assert_eq!(tree(&root), before_ext, "确认不写外部根");

    let list = profiles(&fixture);
    assert_eq!(list.len(), 1, "只多一条档案：{list:?}");
    assert_eq!(list[0]["id"].as_str(), Some(done.instance_id.as_str()));
    assert_eq!(list[0]["name"].as_str(), Some(done.name.as_str()));

    // 再扫一次这个根：「已登记」只认这一条 `ext-` 档案（列表不会多出第二条磁贴）。
    let (tx, rx) = job::channel();
    spawn_scan(env, tx, Some(display(&root)), 3);
    let AdoptEvent::Scan(scan) = recv(&rx) else {
        panic!("扫描应回 AdoptEvent::Scan");
    };
    assert_eq!(scan.candidates[0].registered, vec![done.name.clone()]);
}

/// 配置根**显式点选**也必须留在 `adopt`（UUID 档案）：选择器不能把配置根改造成外部根路径。
#[test]
fn the_configured_root_stays_on_the_uuid_path_when_selected() {
    let fixture = Fixture::new("roots-configured");
    fixture.version("1.20.1", MANIFEST);
    let env = fixture.env();

    let (tx, rx) = job::channel();
    spawn_adopt(
        env,
        tx,
        request_at(
            "1.20.1",
            AdoptTargetView::InstanceDir,
            Some(&fixture.game_root()),
        ),
        Mode::Confirm,
        1,
    );
    let AdoptEvent::Done(done) = recv(&rx) else {
        panic!("配置根确认应回 AdoptEvent::Done");
    };
    assert_eq!(done.instance_id.len(), 36, "{}", done.instance_id);
    assert_eq!(done.instance_id.matches('-').count(), 4);
    assert!(!done.instance_id.starts_with("ext-"));
    assert_eq!(
        profiles(&fixture)[0]["id"].as_str(),
        Some(done.instance_id.as_str())
    );
}

/// **C**：外部根在扫描与预检期间零写入（递归内容哈希不变），ULL 配置也还没落盘。
#[test]
fn scanning_and_previewing_an_external_root_write_nothing() {
    let fixture = Fixture::new("roots-c");
    fixture.version_at(&fixture.external_root(), "1.20.4", MANIFEST_1204);
    let env = fixture.env_with_external();
    let root = fixture.external_root();
    let before = tree(&root);

    let (tx, rx) = job::channel();
    spawn_scan(env.clone(), tx, Some(display(&root)), 1);
    assert!(matches!(recv(&rx), AdoptEvent::Scan(_)));

    let (tx, rx) = job::channel();
    spawn_adopt(
        env,
        tx,
        request_at("1.20.4", AdoptTargetView::Shared, Some(&root)),
        Mode::Preview,
        2,
    );
    assert!(matches!(recv(&rx), AdoptEvent::Planned(_)));

    assert_eq!(tree(&root), before, "外部根一个字节都不许动");
    assert!(!fixture.root.join(".ULL/config/profiles.json").exists());
    assert!(!fixture.root.join(".ULL/config/instances").exists());
}

/// 幂等：同一外部版本导入两次 ⇒ 第二次零写入，仍给出实例 id 与运行目录（按外部根派生）。
#[test]
fn importing_the_same_external_version_twice_writes_nothing() {
    let fixture = Fixture::new("roots-idempotent");
    fixture.version_at(&fixture.external_root(), "1.20.4", MANIFEST_1204);
    let env = fixture.env_with_external();
    let root = fixture.external_root();
    let request = request_at("1.20.4", AdoptTargetView::InstanceDir, Some(&root));

    let (tx, rx) = job::channel();
    spawn_adopt(env.clone(), tx, request.clone(), Mode::Confirm, 1);
    let AdoptEvent::Done(first) = recv(&rx) else {
        panic!("第一次确认应回 AdoptEvent::Done");
    };
    let profiles_before = std::fs::read(fixture.root.join(".ULL/config/profiles.json"))
        .expect("profiles.json 应存在");
    let before_ext = tree(&root);

    let (tx, rx) = job::channel();
    spawn_adopt(env, tx, request, Mode::Confirm, 2);
    let AdoptEvent::Done(second) = recv(&rx) else {
        panic!("第二次确认应回 AdoptEvent::Done（幂等，不是失败）");
    };
    assert_eq!(second.instance_id, first.instance_id);
    assert!(
        second
            .notes
            .iter()
            .any(|note| note.contains("Already imported")),
        "第二次要说明没有写任何东西：{:?}",
        second.notes
    );
    // 已导入时 `import` 不跑 `plan`：运行目录按**盘上那份实例设置**派生（与第一次导入一致）。
    assert_eq!(
        second.run_dir, first.run_dir,
        "第二次也要给出同一个运行目录"
    );
    assert_eq!(
        std::fs::read(fixture.root.join(".ULL/config/profiles.json")).expect("profiles.json"),
        profiles_before,
        "第二次导入不许改 profiles.json"
    );
    assert_eq!(tree(&root), before_ext, "第二次导入不许写外部根");
}

/// 不在发现表里的根 ⇒ 具名拒绝（不扫、不猜、不创建）。
#[test]
fn a_root_outside_the_discovery_table_is_rejected() {
    let fixture = Fixture::new("roots-unknown");
    fixture.version("1.20.1", MANIFEST);
    let stray = fixture.root.join("elsewhere").join(".minecraft");
    let (tx, rx) = job::channel();
    spawn_scan(fixture.env(), tx, Some(display(&stray)), 1);
    let AdoptEvent::Failed(failure) = recv(&rx) else {
        panic!("未发现的根应回 AdoptEvent::Failed");
    };
    assert_eq!(failure.code, "adopt_import_root_not_discovered");
}
