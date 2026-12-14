//! M738：导入面板的根列表接入 `game.extra_roots`（用户额外根，来源 = 其他根）。
//!
//! M737 把额外根接进了实例发现（`host::game::roots`），但 adopt 面板的根表仍只走 `all_from`，
//! 于是设置里手填的根在「导入已有版本」里看不见。本文件钉三条判据：
//!
//! | 用例 | 抓得住什么 | 抓不住什么 |
//! |---|---|---|
//! | [`a_settings_extra_root_is_listed_and_scans_its_versions`] | 列表缺额外根；选中后仍扫配置根 | 根行的视觉（视图层另有用例） |
//! | [`b_confirming_an_extra_root_writes_the_core_ext_id`] | 额外根退回 `adopt`（UUID）而不是 `import`（`ext-`） | 启动游戏用不用这个运行目录（launch 链路） |
//! | [`c_removing_the_extra_root_drops_only_that_row`] | 删设置 / 删目录后额外根仍留在列表；把配置根 / 官方根一起带掉 | — |
//!
//! 变异证明（实跑红，见 `DevDocs/artifacts/m738/report.md`）：
//! 1. `discovered` 退回 `all_from`（丢掉额外根）⇒ A / C 红；
//! 2. `external_root_key` 恒返回 `None`（额外根走 `adopt`）⇒ B 红（id 不是 `ext-`）。

use super::*;
use unlucky_core::game::instance_id::external_instance_id;
use unlucky_core::game::roots::key_of;
use unlucky_core::setting::keys::game::KEY_EXTRA_ROOTS;

/// 用户在设置里手填的额外根（不与配置根 / 规则②③ 的目录重叠）。
fn extra_root(fixture: &Fixture) -> std::path::PathBuf {
    fixture.root.join("manual").join(".minecraft")
}

/// 把额外根写进 `<root>/.ULL/config/launcher.json`（真实 `SettingStore`，与设置页同一条路）。
fn write_extra_roots(fixture: &Fixture, roots: &[&std::path::Path]) {
    let mut store = fixture.env().store();
    let paths = roots
        .iter()
        .map(|root| root.display().to_string())
        .collect::<Vec<_>>();
    store
        .set(KEY_EXTRA_ROOTS, serde_json::json!(paths))
        .expect("写额外根");
    store.save().expect("落盘");
}

/// 扫描结果里的版本 id（按回程顺序）。
fn ids(scan: &crate::dto::AdoptScanView) -> Vec<String> {
    scan.candidates
        .iter()
        .map(|candidate| candidate.version_id.clone())
        .collect()
}

/// **A**：设置里加一条额外根 ⇒ 根列表出现它（来源 = 其他根），选中后版本列表来自该根。
///
/// 抓得住：`discovered` 只走 `all_from`（额外根根本不进根表）；选中额外根后扫描仍回配置根。
#[test]
fn a_settings_extra_root_is_listed_and_scans_its_versions() {
    let fixture = Fixture::new("m738-a");
    let extra = extra_root(&fixture);
    fixture.version("1.20.1", MANIFEST);
    fixture.version_at(&extra, "1.20.4", MANIFEST_1204);
    write_extra_roots(&fixture, &[&extra]);
    let env = fixture.env();

    let (tx, rx) = job::channel();
    spawn_scan(env.clone(), tx, None, 1);
    let AdoptEvent::Scan(scan) = recv(&rx) else {
        panic!("扫描应回 AdoptEvent::Scan");
    };
    assert_eq!(ids(&scan), ["1.20.1"], "默认根仍是配置根");
    assert_eq!(scan.roots[0].source, InstanceSource::Configured);
    let row = scan
        .roots
        .iter()
        .find(|root| root.path == extra)
        .unwrap_or_else(|| panic!("设置里的额外根应出现在根列表：{:?}", scan.roots));
    assert_eq!(row.source, InstanceSource::Extra, "来源 = 其他根");
    assert_eq!(
        scan.roots.last().map(|root| root.path.as_path()),
        Some(extra.as_path()),
        "额外根排在发现表最后"
    );

    let (tx, rx) = job::channel();
    spawn_scan(env, tx, Some(extra.display().to_string()), 2);
    let AdoptEvent::Scan(scan) = recv(&rx) else {
        panic!("扫描应回 AdoptEvent::Scan");
    };
    assert_eq!(ids(&scan), ["1.20.4"], "选中额外根后版本列表来自它");
    assert_eq!(scan.versions_dir, extra.join("versions"));
    assert_eq!(scan.source_root.as_deref(), Some(extra.as_path()));
}

/// **B**：选中额外根确认 ⇒ `ext-<fnv64(根键, 版本)>`（与 core 的公式同值），外部根零写入。
///
/// 抓得住：额外根落进 `adopt`（UUID 档案）；id 的哈希输入用了路径字面量而不是比较键。
#[test]
fn b_confirming_an_extra_root_writes_the_core_ext_id() {
    let fixture = Fixture::new("m738-b");
    let extra = extra_root(&fixture);
    fixture.version_at(&extra, "1.20.4", MANIFEST_1204);
    write_extra_roots(&fixture, &[&extra]);
    let env = fixture.env();
    let before = tree(&extra);
    let request = request_at("1.20.4", AdoptTargetView::InstanceDir, Some(&extra));

    let (tx, rx) = job::channel();
    spawn_adopt(env.clone(), tx, request.clone(), Mode::Preview, 1);
    let AdoptEvent::Planned(plan) = recv(&rx) else {
        panic!("额外根预检应回 AdoptEvent::Planned");
    };
    assert!(
        !fixture.root.join(".ULL/config/profiles.json").exists(),
        "预检零写盘"
    );

    let (tx, rx) = job::channel();
    spawn_adopt(env, tx, request, Mode::Confirm, 2);
    let AdoptEvent::Done(done) = recv(&rx) else {
        panic!("额外根确认应回 AdoptEvent::Done");
    };
    let expected = external_instance_id(&key_of(&extra), "1.20.4");
    assert_eq!(done.instance_id, expected, "id 必须与 core 的公式同值");
    assert!(done.instance_id.starts_with("ext-"), "{}", done.instance_id);
    assert_eq!(done.run_dir, plan.run_dir, "确认的落点必须与预检一致");
    assert_eq!(tree(&extra), before, "确认不写额外根");

    let list = super::roots::profiles(&fixture);
    assert_eq!(list.len(), 1, "只多一条档案：{list:?}");
    assert_eq!(list[0]["id"].as_str(), Some(done.instance_id.as_str()));
}

/// **C**：删掉额外根（设置里删 / 目录被删）⇒ 列表不再出现它，配置根 / 官方根 / 规则②③ 不受影响。
///
/// 抓得住：额外根被缓存在别处（删了仍列出）；core 的来源去重把配置根 / 官方根顶掉。
#[test]
fn c_removing_the_extra_root_drops_only_that_row() {
    let fixture = Fixture::new("m738-c");
    let extra = extra_root(&fixture);
    let official = fixture.root.join("official").join(".minecraft");
    std::fs::create_dir_all(&official).expect("官方根目录");
    fixture.version("1.20.1", MANIFEST);
    fixture.version_at(&fixture.external_root(), "1.20.4", MANIFEST_1204);
    std::fs::create_dir_all(&extra).expect("额外根目录");
    write_extra_roots(&fixture, &[&extra]);

    let mut env = fixture.env_with_external();
    env.standard_game = Some(official.clone());

    let (tx, rx) = job::channel();
    spawn_scan(env.clone(), tx, None, 1);
    let AdoptEvent::Scan(scan) = recv(&rx) else {
        panic!("扫描应回 AdoptEvent::Scan");
    };
    let paths: Vec<_> = scan.roots.iter().map(|root| root.path.clone()).collect();
    assert_eq!(
        paths,
        [
            fixture.game_root(),
            official.clone(),
            fixture.external_root(),
            extra.clone()
        ],
        "配置根 → 官方根 → 规则②③ → 额外根"
    );
    assert_eq!(scan.roots[3].source, InstanceSource::Extra);

    // ① 设置里删掉：列表当拍少一行，其余三根原样。
    write_extra_roots(&fixture, &[]);
    let (tx, rx) = job::channel();
    spawn_scan(env.clone(), tx, None, 2);
    let AdoptEvent::Scan(scan) = recv(&rx) else {
        panic!("删额外根后扫描仍应成功");
    };
    let paths: Vec<_> = scan.roots.iter().map(|root| root.path.clone()).collect();
    assert_eq!(
        paths,
        [
            fixture.game_root(),
            official.clone(),
            fixture.external_root()
        ],
        "额外根不见了，配置根 / 官方根 / 规则②③ 不动"
    );

    // ② 设置还在、目录被删：发现侧复查 `is_dir()` 跳过，不报错也不列出。
    write_extra_roots(&fixture, &[&extra]);
    std::fs::remove_dir_all(&extra).expect("删额外根目录");
    let (tx, rx) = job::channel();
    spawn_scan(env, tx, None, 3);
    let AdoptEvent::Scan(scan) = recv(&rx) else {
        panic!("目录没了的额外根不该让扫描失败");
    };
    assert!(
        scan.roots.iter().all(|root| root.path != extra),
        "目录不存在时额外根不出现：{:?}",
        scan.roots
    );
    assert_eq!(scan.roots.len(), 3);
}
