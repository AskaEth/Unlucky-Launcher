//! M654：**显式重扫**必须重跑根发现，并把结果换进 host 的 env（列表看得见 == 启动点得着）。
//!
//! ## 判据与它们各自的「改坏就该红」
//!
//! | 用例 | 抓得住 | 抓不住 |
//! |---|---|---|
//! | [`a_root_created_while_running_appears_after_the_explicit_rescan`] | 显式重扫没重跑发现（B 不出现）；或重发现只更新展示、没换进 `host.env`（`game_for` 反查不到 B，启动回落配置根） | 真实用户点按钮那一下（`app/update/instances.rs` 派 `RefreshInstances` 由 app 侧用例守）；规则①官方根新出现（`standard_game` 是固定路径，`roots::all` 每趟复查 `is_dir`，本来就不需要重发现） |
//! | [`rescanning_without_changes_does_not_list_a_physical_root_twice`] | 夹具先自证规则②真的产出了两个候选（`Linked -> HMCL` ⇒ `HMCL/.minecraft` 与 `Linked/.minecraft`），再断言列表 / `roots::all` 里同一物理根只出现一次 ⇒ 去重被改坏（例如 `key_of` 不再 `canonicalize`）必红 | 造不出目录链接的环境：明确打印「本节未覆盖」并跳过，不假绿也不假装覆盖 |
//! | [`the_rescan_keeps_the_rest_of_the_host_state`] | 重扫顺手清空已发布快照 / 账户 / 安装槽 / 代次之外的 host 状态 | 界面的滚动位置与选中项（app 侧状态，本层看不见；host 只发一条 `InstancesChanged`，见模块文档） |
//! | [`list_refreshes_do_not_rediscover`] | 把重发现接进 `refresh_all` / `refresh_instances*` ⇒ 每次列表刷新都读一遍父目录（隐式盘读） | 发现函数自身读多少层（判据在 core 的 `game::roots::sibling_minecraft_roots` 用例） |
//!
//! ## 变异证明（任务⑤，实测见交付报告）
//!
//! 删掉 `game/rediscover.rs::rescan` 里的 `host.env = env.clone();`（只更新展示）⇒
//! 用例①的**最后一条断言**红：`game_for(host.env(), &b_id)` 拿旧 env 反查不到 B，回落配置根。
//!
//! 反向验证（r1 复审要求）：把 `crates/presenter/src/host/game/roots.rs::key_of` 的
//! `canonicalize` 去掉（退回字面路径比较）⇒ 用例②红在「`roots::all` 里同一个根出现了两次」；
//! 用例先自证候选确实是 2 条，所以这条红证明的是去重判据本身，不是夹具没造出重复。
//!
//! 环境准备：`HostEnv::at_root` 是截图/用例通道，发现开关是关的（`standard_game == None`）。
//! 这里用 [`enabled_env`] 把它打开到一个**不存在**的官方位置——既让重建闸门放行，又不让用例
//! 依赖这台机器装没装官方启动器。B 根走规则②（配置根的兄弟目录），与用户的现场同一条规则。

use std::path::{Path, PathBuf};

use crate::dto::{AppCommand, Backend, InstanceSource};

use super::super::rediscover::{rediscoveries_on_current_thread, reset_rediscoveries};
use super::super::{discovered, game_for, roots};
use super::tests::snapshots;
use crate::host::{CoreHost, HostEnv};

/// 临时根（断言 panic 也要删）。
struct TempRoot(PathBuf);

impl TempRoot {
    #[track_caller]
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "ull-m654-{label}-{}-{}",
            std::process::id(),
            std::panic::Location::caller().line()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时目录");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn mkdir(path: &Path) {
    std::fs::create_dir_all(path).expect("建目录");
}

fn write_version(game: &Path, id: &str) {
    let dir = game.join("versions").join(id);
    mkdir(&dir);
    std::fs::write(
        dir.join(format!("{id}.json")),
        format!(r#"{{"id":"{id}"}}"#),
    )
    .expect("写版本 JSON");
}

/// 生产口径的发现开关（见模块文档）。官方位置指向一个不存在的路径，机器相关性为零。
fn enabled_env(root: &Path) -> HostEnv {
    let mut env = HostEnv::at_root(root);
    env.standard_game = Some(root.join("official").join(".minecraft"));
    env
}

#[test]
fn a_root_created_while_running_appears_after_the_explicit_rescan() {
    let temp = TempRoot::new("new-root");
    let configured = temp.path().join(".minecraft");
    write_version(&configured, "A");
    let mut host = CoreHost::headless(enabled_env(temp.path()));
    let _ = host.drain_events();

    // 启动时只有根 A：先扫一趟，拿到第一份快照。
    host.dispatch(AppCommand::RefreshInstances);
    host.pump_instances();
    let first = snapshots(host.drain_events()).pop().expect("第一份快照");
    let a_id = discovered::external_instance_id(&roots::key_of(&configured), "A");
    assert!(
        first.iter().any(|tile| tile.id == a_id),
        "前提：启动时 A 就在列表里：{first:?}"
    );

    // 运行中新建根 B（用户现场：`D:/MC` 旁边新建 `HMCL/.minecraft`）。
    let b = temp.path().join("HMCL").join(".minecraft");
    write_version(&b, "B");
    let b_key = roots::key_of(&b);
    let b_id = discovered::external_instance_id(&b_key, "B");
    assert!(
        !first.iter().any(|tile| tile.id == b_id),
        "前提：重扫之前 B 不在列表里"
    );

    // 用户点「重新扫描」。
    host.dispatch(AppCommand::RefreshInstances);

    // 展示链：这一趟扫描用的是刚重建的 env ⇒ 快照里出现 B。
    host.pump_instances();
    let after = snapshots(host.drain_events())
        .pop()
        .expect("重扫之后的快照");
    let tile = after
        .iter()
        .find(|tile| tile.id == b_id)
        .unwrap_or_else(|| panic!("重扫之后 B 不在列表里：{after:?}"));
    assert_eq!(
        tile.source,
        InstanceSource::Extra,
        "规则②发现的根必须标 Extra"
    );
    assert_eq!(roots::key_of(&tile.root_path), b_key, "B 磁贴指错了根");
    assert!(
        after.iter().any(|tile| tile.id == a_id),
        "重扫不许把原来的 A 弄丢：{after:?}"
    );

    // 启动链：**host 手里那份 env** 也必须反查得到 B（不是只有这一趟扫描的临时副本看得到）。
    let resolved = game_for(host.env(), &b_id);
    assert_eq!(
        roots::key_of(resolved.root()),
        b_key,
        "重发现只更新了展示、没换进 host.env：启动会按配置根解析 B（列表看得见 == 启动点得着）"
    );
}

#[test]
fn rescanning_without_changes_does_not_list_a_physical_root_twice() {
    let temp = TempRoot::new("dedupe");
    write_version(&temp.path().join(".minecraft"), "A");
    let launcher = temp.path().join("HMCL");
    let b = launcher.join(".minecraft");
    write_version(&b, "B");

    // 规则②以「`game_home.parent()` 的直接子目录」为单位找 `<子目录>/.minecraft`，所以链接
    // 必须指向**启动器目录**：`Linked -> HMCL` 时规则②会同时发现 `HMCL/.minecraft` 与
    // `Linked/.minecraft`（同一物理根、两种写法）。指向 `.minecraft` 自己时 `Linked` 展开后
    // 没有 `.minecraft` 项 ⇒ 只会发现一次，去重判据一次都走不到（r1 复审实测的假绿夹具）。
    let link = temp.path().join("Linked");
    if !roots::make_dir_link(&link, &launcher) {
        eprintln!("跳过（本节未覆盖）：这个环境造不出目录链接，规范化去重未被验证");
        return;
    }
    // 同一个物理根的两种写法：按**路径后缀**识别（不依赖 `key_of`，否则夹具自证会被
    // 被检的规范化逻辑反向污染）。
    let is_b =
        |path: &Path| path.ends_with("HMCL/.minecraft") || path.ends_with("Linked/.minecraft");

    // 夹具自证：规则②**真的**产出了两个候选，否则下面的「只列一条」是空绿。
    let candidates = super::super::discovery::discover(&temp.path().join(".minecraft"), None);
    let b_candidates = candidates.iter().filter(|path| is_b(path)).count();
    assert_eq!(
        b_candidates, 2,
        "夹具没造出重复候选：规则②对 HMCL / Linked 只发现 {b_candidates} 次（链接没生效？）"
    );

    let mut host = CoreHost::headless(enabled_env(temp.path()));
    host.dispatch(AppCommand::RefreshInstances);
    host.pump_instances();
    let _ = host.drain_events();

    // 没事发生时再点一次：两种写法仍然只列一条实例 / 一个根。
    host.dispatch(AppCommand::RefreshInstances);
    host.pump_instances();
    let list = snapshots(host.drain_events()).pop().expect("快照");
    let tiles = list.iter().filter(|tile| is_b(&tile.root_path)).count();
    assert_eq!(
        tiles, 1,
        "同一个物理根（HMCL/.minecraft 与 Linked/.minecraft）在列表里列了 {tiles} 遍：{list:?}"
    );
    let all = roots::all(host.env());
    let listed = all.iter().filter(|root| is_b(root.path())).count();
    assert_eq!(
        listed, 1,
        "roots::all 里同一个根出现了两次（规范化去重失效）：{all:?}"
    );
}

#[test]
fn the_rescan_keeps_the_rest_of_the_host_state() {
    let temp = TempRoot::new("keep-state");
    let configured = temp.path().join(".minecraft");
    write_version(&configured, "A");
    let mut host = CoreHost::headless(enabled_env(temp.path()));

    // 先有一份已发布快照（重扫前后「界面上的列表」只在扫描回程那一刻换）。
    host.dispatch(AppCommand::RefreshInstances);
    host.pump_instances();
    let _ = host.drain_events();
    let published = host.published.clone();
    let adopted = host.instances_scan.adopted().map(|adopted| adopted.count);
    let epoch = host.instances_scan.epoch();
    assert!(!published.is_empty(), "前提：有一份非空快照");

    write_version(&temp.path().join("HMCL").join(".minecraft"), "B");
    host.dispatch(AppCommand::RefreshInstances);

    // 扫描在飞时列表不许被清空（否则用户会看到闪一下空态），其余会话状态也不许动。
    assert_eq!(host.published, published, "重扫一开始就把已发布快照清空了");
    assert_eq!(host.active_account, None, "重扫不许改当前账户");
    assert!(host.install.is_none(), "重扫不许碰安装槽");
    assert_eq!(
        host.instances_scan.adopted().map(|adopted| adopted.count),
        adopted,
        "扫描还没回来，采纳记录不许变"
    );
    assert_eq!(
        host.instances_scan.epoch(),
        epoch + 1,
        "显式重扫必须真派一趟新扫描（代次 +1）"
    );

    // 回程之后：原来的 A 仍在列表里（选中项按 id，因此不会因为重扫丢选中）。
    host.pump_instances();
    let after = snapshots(host.drain_events()).pop().expect("快照");
    let a_id = discovered::external_instance_id(&roots::key_of(&configured), "A");
    assert!(
        after.iter().any(|tile| tile.id == a_id),
        "重扫之后原来的实例不见了：{after:?}"
    );
}

#[test]
fn list_refreshes_do_not_rediscover() {
    reset_rediscoveries();
    let temp = TempRoot::new("no-implicit");
    write_version(&temp.path().join(".minecraft"), "A");
    let mut host = CoreHost::headless(enabled_env(temp.path()));

    // 冷启动那条 `AppCommand::RefreshAll`（它的实例半边就是 `refresh_instances_unchanged`）。
    host.dispatch(AppCommand::RefreshAll);
    assert_eq!(
        rediscoveries_on_current_thread(),
        0,
        "RefreshAll 不许重跑根发现（那会把刷新变成隐式盘读）"
    );

    // 变更之后的刷新（装完 / 换账户 / 游戏收尾都走这条）。
    host.refresh_instances();
    host.refresh_instances_unchanged();
    assert_eq!(
        rediscoveries_on_current_thread(),
        0,
        "普通列表刷新不许重跑根发现"
    );

    // 只有用户显式点「重新扫描」才重跑，一次一条。
    host.dispatch(AppCommand::RefreshInstances);
    assert_eq!(
        rediscoveries_on_current_thread(),
        1,
        "显式重扫必须重跑一次发现"
    );
    host.dispatch(AppCommand::RefreshInstances);
    assert_eq!(
        rediscoveries_on_current_thread(),
        2,
        "再点一次就再跑一次（重启不是唯一出路）"
    );
}

/// 截图 / 用例通道（`at_root`）的重扫**仍然不发现**——那条通道的确定性不因为本改动放宽。
#[test]
fn a_pinned_test_root_still_discovers_nothing_on_rescan() {
    reset_rediscoveries();
    let temp = TempRoot::new("at-root");
    write_version(&temp.path().join(".minecraft"), "A");
    write_version(&temp.path().join("HMCL").join(".minecraft"), "B");
    let mut host = CoreHost::headless(HostEnv::at_root(temp.path()));

    host.dispatch(AppCommand::RefreshInstances);

    assert!(
        host.env().discovered_games.is_empty(),
        "at_root 通道不许在重扫时开始发现：{:?}",
        host.env().discovered_games
    );
    assert_eq!(
        rediscoveries_on_current_thread(),
        0,
        "闸门要先拦住，连盘都不该读"
    );
}
