//! M646：实例**来源**（`InstanceSummary.source` / `root_path`）的端到端判据。
//!
//! | 用例 | 抓得住什么 | 抓不住什么 |
//! |---|---|---|
//! | [`the_two_discoverable_roots_report_configured_and_official`] | 真临时盘上配置根 + 官方根各一个版本 ⇒ `source` 分别是 `Configured` / `Official`，`root_path` 指向各自的根 | 第三个根（`Extra`）的端到端用例在 M647 的 `tests_discovery`（规则②③注入 `discovered_games`）；分类器判据仍在 `roots::tests` |
//! | [`a_lazily_created_profile_keeps_the_source_of_its_root`] | 官方根里的实例被懒创建成档案后，`source` 仍是 `Official`（不许因为「有档案了」就冒充配置根） | 档案文件里是否存了根（不存，根只从 id 反查） |
//! | [`the_display_root_path_never_steers_the_instance_root`] | 改 `root_path` 不影响启动装配（`game_dir` / 清单根），启动只认 `(根, 版本)` 反查 | 真把游戏拉起来（要真 jvm / 账号） |
//!
//! 「三个根各造一个实例」这条任务书的要求按塔的裁决拆成「端到端两根 + 分类器单元一条」
//! （`roots::tests::a_root_that_is_neither_configured_nor_official_is_extra`）。M647 之后
//! `Extra` 的端到端用例在 `tests_discovery`（`discovered_games` 注入第三个根）。

use std::path::{Path, PathBuf};

use unlucky_core::game::GameLayout;

use crate::dto::InstanceSource;

use super::*;

/// 一次性临时根（与本 crate 其它 host 用例同款）。
struct TempRoot(PathBuf);

impl TempRoot {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("建临时目录");
        Self(path)
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 配置根 = `<root>/.minecraft`，官方位置 = `<root>/official/.minecraft`（真目录，非 DTO）。
fn two_roots(tag: &str) -> (TempRoot, HostEnv) {
    let root = TempRoot::new(tag);
    let mut env = HostEnv::at_root(&root.0);
    let official = root.0.join("official").join(".minecraft");
    std::fs::create_dir_all(&official).expect("官方根目录");
    env.standard_game = Some(official);
    (root, env)
}

fn official(env: &HostEnv) -> PathBuf {
    env.standard_game.clone().expect("用例里一定钉了官方根")
}

fn write_version(game: &GameLayout, id: &str) {
    let path = game.version_json(id);
    std::fs::create_dir_all(path.parent().expect("版本目录")).expect("版本目录");
    std::fs::write(&path, format!(r#"{{"id":"{id}"}}"#)).expect("写版本 JSON");
}

fn tile_of<'a>(snapshot: &'a [InstanceSummary], version: &str) -> &'a InstanceSummary {
    snapshot
        .iter()
        .find(|tile| tile.version_id == version)
        .unwrap_or_else(|| panic!("列表里没有版本 {version}：{snapshot:?}"))
}

/// **判据 ①**：两个可发现的根各一个实例 ⇒ 来源与展示路径各对。
///
/// 变异与期望红（每条只改一处）：
///
/// | 变异 | 改哪里 | 期望红在哪句 |
/// |---|---|---|
/// | 把来源写死成配置根 | `host/game/discovered.rs::external_summary` 的 `source: root.source()` → `InstanceSource::Configured`（或 `host/game/roots.rs::source_of` 恒返回 `Configured`） | 官方那条的 `source` 断言红 |
/// | 展示路径不按根给 | `external_summary` 的 `root_path: root.path().to_path_buf()` → `env.game.root().to_path_buf()` | 官方那条的 `root_path` 断言红 |
#[test]
fn the_two_discoverable_roots_report_configured_and_official() {
    let (_root, env) = two_roots("ull-source-two-roots");
    write_version(&env.game, "A");
    write_version(&GameLayout::new(official(&env)), "B");

    let snapshot = instances(&env);
    assert_eq!(snapshot.len(), 2, "两个根各一条：{snapshot:?}");

    let configured = tile_of(&snapshot, "A");
    assert_eq!(configured.source, InstanceSource::Configured);
    assert_eq!(configured.root_path, env.game.root());

    let official_tile = tile_of(&snapshot, "B");
    assert_eq!(official_tile.source, InstanceSource::Official);
    assert_eq!(official_tile.root_path, official(&env));

    // 两个来源不许撞：这一条是「筛到 official 只剩官方实例」在数据层的前提。
    assert_ne!(configured.source, official_tile.source);
    for tile in &snapshot {
        assert!(
            tile.root_path == env.game.root() || tile.root_path == official(&env),
            "实例 {} 的展示路径落在了两个真实根之外：{}",
            tile.id,
            tile.root_path.display()
        );
    }
}

/// **判据 ②**：官方根里的实例被懒创建成档案后，来源仍是官方根。
///
/// 这一条抓的是「有档案 ⇒ 当成自己建的」那种偷懒判据：档案只是用户改过设置，根没变。
#[test]
fn a_lazily_created_profile_keeps_the_source_of_its_root() {
    let (_root, env) = two_roots("ull-source-lazy-profile");
    write_version(&GameLayout::new(official(&env)), "A");

    let snapshot = instances(&env);
    let tile = tile_of(&snapshot, "A").clone();
    assert_eq!(tile.source, InstanceSource::Official, "前提：先是官方根");

    // 第一次改设置 = 懒创建档案（与用户实际操作同一条通路）。
    set_isolation(&env, &tile.id, "shared").expect("懒创建档案");

    let after = instances(&env);
    let same = after
        .iter()
        .find(|candidate| candidate.id == tile.id)
        .expect("懒创建后那条还在");
    assert_eq!(
        same.source,
        InstanceSource::Official,
        "有档案之后被当成配置根了（用户会以为这是自己建的）"
    );
    assert_eq!(same.root_path, official(&env));
}

/// **判据 ③**：`root_path` 只展示，不参与启动路径计算。
///
/// 启动装配的入口是 [`LaunchTarget`]（id / name / version_id）——它**根本拿不到** `root_path`；
/// 这条用例把展示字段改成一个不存在的盘符再走同一条装配链，`game_dir` 与清单根必须一个字不变。
///
/// 抓得住：有人把 `root_path` 接进 `run_dir` / `game_for` / 装配参数（等价于「按展示路径启动」）。
/// 抓不住：真启动（要 jvm / 账号 / 网络）。
#[test]
fn the_display_root_path_never_steers_the_instance_root() {
    let (_root, env) = two_roots("ull-source-display-only");
    std::fs::create_dir_all(env.layout.config()).expect("config 目录");
    write_version(&GameLayout::new(official(&env)), "A");

    let snapshot = instances(&env);
    let mut tile = tile_of(&snapshot, "A").clone();
    let target_of = |tile: &InstanceSummary| super::super::launch::LaunchTarget {
        id: tile.id.clone(),
        name: tile.name.clone(),
        version_id: tile.version_id.clone(),
        account: None,
    };
    let (before, _) = super::super::launch::build_request(&env, &target_of(&tile))
        .expect("清单在官方根里，装配应当成功");
    assert_eq!(
        before.dirs.game_dir,
        official(&env),
        "前提：启动路径按根对象解析到官方根"
    );

    // 展示字段被改坏（盘符不存在）——行为必须一点都不变。
    tile.root_path = Path::new("Z:/this/path/does/not/exist").to_path_buf();
    let (after, _) =
        super::super::launch::build_request(&env, &target_of(&tile)).expect("展示字段不影响装配");

    assert_eq!(
        after.dirs.game_dir, before.dirs.game_dir,
        "改了展示路径，启动目录跟着变了（root_path 进了行为分支）"
    );
    assert_eq!(after.instance.id, before.instance.id);
    assert_eq!(
        game_for(&env, &tile.id).root(),
        official(&env),
        "改展示路径之后根反查也变了"
    );
}
