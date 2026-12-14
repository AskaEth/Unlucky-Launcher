//! M273：实例快照 = **档案 ∪ 盘上的 `versions/*`**（外部实例发现）。
//!
//! 用户实测的症状是「HMCL 能看见 `<.minecraft>/versions/樱落怡然客户端`，ULL 的实例页是空的」。
//! 这组的三个用例正好按那次事故的形状造数据：临时数据根里只有 `versions/`，**没有**
//! `profiles.json`。
//!
//! | 用例 | 抓得住什么 | 抓不住什么 |
//! |---|---|---|
//! | [`versions_on_disk_become_instances`] | 列表漏读外部版本（用户那次事故的正面）；坏目录被当成实例；档案绑定的版本被重复列一遍 | 外部实例的**加载器/版本号识别是否准确**（那是 `describe_version` 的事）；真 `versions/<id>/<id>.json` 的全部变体（扫描判据在 core 的 `adopt` 测试里） |
//! | [`external_instance_writes_nothing_until_first_edit`] | 「一打开启动器就改别人的文件夹」——`instances()` 前后目录里不许多个文件；第一次改档位之后档案必须落盘且**幂等** | 别的写路径（启动参数写回、安装 mod）是否也守「先不写」——那条由 [`external_instance_launch_args_are_usable`] 与 core 的 adopt 用例分担 |
//! | [`external_instance_launch_args_are_usable`] | 外部实例能拿到可用的启动参数视图、能写回（不再报「找不到实例」） | 启动真的能进游戏（要真 jvm/账号/网络，见报告「没验的部分」） |

use super::super::CoreHost;
use super::*;

/// 临时数据根（每个用例一个目录；守卫在断言 panic 时也会删）。
mod temp {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::HostEnv;

    pub struct Root(pub PathBuf);

    impl Root {
        pub fn new(tag: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("{tag}-{}-{seq}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("建临时目录");
            Self(path)
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(Path::new(&self.0));
        }
    }

    /// 目录下所有文件/目录的相对路径（排序后比较，用来做「写盘前后」快照）。
    pub fn entries_under(dir: &Path) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(current) = stack.pop() {
            let Ok(read) = std::fs::read_dir(&current) else {
                continue;
            };
            for entry in read.flatten() {
                let path = entry.path();
                if let Ok(relative) = path.strip_prefix(dir) {
                    out.push(relative.to_string_lossy().replace('\\', "/"));
                }
                if path.is_dir() {
                    stack.push(path);
                }
            }
        }
        out.sort();
        out
    }

    /// 「浏览不写盘」快照：**两棵**树——游戏根（`<根>/.minecraft`：版本/模组/存档侧）与
    /// `config/`（档案与实例设置侧）。`tag/入口` 的拼法让失败信息一眼看出是哪一边多了东西。
    ///
    /// 为什么不采整个数据根（M595 r1 复审 P2-1）：启动器日志是**进程级单例**
    /// （`core::launch::launcher_log` 一个 `OnceLock` 装全进程唯一的目录，每构造一个 `HostEnv`
    /// 就改指一处），并行跑用例时别人的一条 `record()` 会把 `<根>/.ULL` 与
    /// `<根>/.ULL/logs/launcher.log` 落进这个根 ⇒ 整根比较假红（实测 1/7～1/3），而它与
    /// 「本用例写盘」无关。日志那一半的覆盖由 [`assert_no_session_logs`] 补：会话事件流只由
    /// **本用例自己的** host 写（`LauncherConfig` 拿的是本 env 的 `sessions_root`），能归因。
    ///
    /// **代价（写实）**：`.ULL` 的其它分区（`data/`、`cache/`）不再进快照。这条路径的写点只
    /// 有 game 根与 `config/`（`instances()` 只读、懒建档案落 `config/instances/`、
    /// `profiles.json` 在 `config/`）；真要盯 `data/`、`cache/` 得另立用例。
    pub fn snapshot(env: &HostEnv) -> Vec<String> {
        let mut out = Vec::new();
        let trees = [
            ("game", env.game.root().to_path_buf()),
            ("config", env.layout.config()),
        ];
        for (tag, dir) in trees {
            out.extend(
                entries_under(&dir)
                    .into_iter()
                    .map(|entry| format!("{tag}/{entry}")),
            );
        }
        out.sort();
        out
    }

    /// 会话事件流目录（`<根>/.ULL/logs/game/`）在不在——产品若在「浏览」时真的起了一场，
    /// 这里就会长出来。
    ///
    /// **不采 `launcher.log` 本身**：它的目录是进程级单例，并行用例的记录会落进来，归因不了
    /// （见 [`snapshot`]）；这里能盯的是「有没有起会话」这件事。
    pub fn session_logs_present(env: &HostEnv) -> bool {
        env.layout.game_logs().exists()
    }

    /// 浏览侧的两条只读判据（`instances()` / `run_dir()`）不许起会话。
    pub fn assert_no_session_logs(env: &HostEnv) {
        assert!(
            !session_logs_present(env),
            "浏览实例页不许起会话（进程/事件流都不该有）：{} 出现了",
            env.layout.game_logs().display()
        );
    }
}

/// 造一个「别人的 `.minecraft`」：`versions/<id>/<id>.json`，没有 `profiles.json`。
fn write_version(env: &HostEnv, id: &str) {
    let path = env.game.version_json(id);
    std::fs::create_dir_all(path.parent().expect("版本目录")).expect("版本目录");
    std::fs::write(&path, format!(r#"{{"id":"{id}"}}"#)).expect("写版本 JSON");
}

/// **M595 r1 复审 P2-1 的确定性判据**（不靠并发）：快照只比较**两棵归因得起来的树**，
/// 进程级启动器日志不算「本用例写盘」；而 `config/` 里真的多出一条时**必须红**。
///
/// 抓得住：①把别人的日志当成本用例写盘 ⇒ 假红；②懒建档案 / 实例设置被放过 ⇒ 假绿；
/// ③「浏览起了会话」被 [`temp::assert_no_session_logs`] 漏掉。
/// 抓不住：真实并发时序（那只由全量连跑兜着），也抓不住「产品写到别的临时目录」。
#[test]
fn the_browse_snapshot_ignores_process_wide_logs_and_still_catches_config_writes() {
    let root = temp::Root::new("ull-host-game-union-snapshot");
    let env = HostEnv::at_root(&root.0);
    let before = temp::snapshot(&env);
    assert!(!temp::session_logs_present(&env), "新根不该有会话流");

    // ① 并行用例的一条 `record()` 落进来（`launcher_log` 先 `create_dir_all(parent)`）：
    //    `.ULL` 与 `.ULL/logs/launcher.log` 一起长出来 —— 比较仍必须相等。
    std::fs::create_dir_all(env.layout.logs()).expect("logs 目录");
    std::fs::write(env.layout.logs().join("launcher.log"), "别人的一行\n").expect("写日志");
    assert_eq!(
        before,
        temp::snapshot(&env),
        "进程级启动器日志不该算本用例写盘"
    );

    // ② 懒建档案（真正的坏法）⇒ 必须红：`config/` 那棵树多了一条。
    std::fs::create_dir_all(env.layout.config()).expect("config 目录");
    std::fs::write(env.layout.config().join("profiles.json"), "{}").expect("写档案");
    assert_ne!(
        before,
        temp::snapshot(&env),
        "config 侧多出的档案必须被抓到"
    );

    // ③ 会话事件流（`logs/game/`）也必须被看见——真实用例靠 `assert_no_session_logs` 红。
    std::fs::create_dir_all(env.layout.game_logs()).expect("logs/game");
    assert!(temp::session_logs_present(&env), "会话流目录出现后必须可判");
}

/// 盘上有版本、没有档案 ⇒ 列表里必须有它（`versions/A/A.json` 合法 + `versions/B` 无清单）。
///
/// 「B 没有清单」是用户现场的另一半形状（别的启动器的残留目录）：它**不是**实例。
#[test]
fn versions_on_disk_become_instances() {
    let root = temp::Root::new("ull-host-game-union");
    let env = HostEnv::at_root(&root.0);
    write_version(&env, "A");
    std::fs::create_dir_all(env.game.version_dir("B")).expect("B 目录");

    let snapshot = instances(&env);
    assert_eq!(
        snapshot.len(),
        1,
        "只有 A 算实例（B 没有清单）：{snapshot:?}"
    );
    let tile = &snapshot[0];
    assert_eq!(tile.version_id, "A");
    assert_eq!(tile.name, "A", "显示名 = 版本目录名");
    assert_eq!(tile.mc_version, "A", "没有 inheritsFrom 时根就是自己");
    assert!(tile.version_present, "清单在盘上，磁贴不该亮黄条");

    // 实例 id 必须是**合法实例 id**（`config/instances/<id>.json` 与启动链都按它校验）。
    // 版本目录名可以是中文（用户现场就是），所以 id 不能直接沿用版本 id。
    assert!(
        unlucky_core::platform::layout::is_valid_instance_id(&tile.id),
        "合成的实例 id 不合法，启动链会在读实例设置时失败：{}",
        tile.id
    );

    // 同一个版本再被档案绑定（不论档案 id）⇒ 只出一条，且以档案为准（名字是用户改过的那个）。
    let profile = InstanceProfile {
        id: ProfileId::new("renamed-1"),
        name: "改过名的 A".to_string(),
        version_id: "A".to_string(),
        ..InstanceProfile::default()
    };
    write_profiles(
        &env.layout,
        &ProfileList {
            profiles: vec![profile],
            ..ProfileList::default()
        },
    )
    .expect("写清单");

    let snapshot = instances(&env);
    assert_eq!(
        snapshot.len(),
        1,
        "档案与外部版本不许重复列两遍：{snapshot:?}"
    );
    assert_eq!(snapshot[0].name, "改过名的 A");
    assert_eq!(snapshot[0].id, "renamed-1");
}

/// 浏览**不写盘**；第一次改隔离档才懒创建档案（并且幂等）。
///
/// 这是「不擅自动别人的文件夹」这条不变的唯一可验证形态：`instances()` 前后做一次目录快照，
/// 两边必须一模一样。
#[test]
fn external_instance_writes_nothing_until_first_edit() {
    let root = temp::Root::new("ull-host-game-union-readonly");
    let env = HostEnv::at_root(&root.0);
    write_version(&env, "A");

    let before = temp::snapshot(&env);
    let snapshot = instances(&env);
    let after = temp::snapshot(&env);
    temp::assert_no_session_logs(&env);
    assert_eq!(
        before, after,
        "读一次列表就在盘上多了东西（游戏根与 config/ 两棵树必须逐字不变）"
    );

    let id = snapshot[0].id.clone();
    assert_eq!(
        isolation_of(&env, &env.game, &id, "A"),
        "shared",
        "`versions/A/` 里没有 mods / saves / config / options.txt ⇒ 基底档是 shared（按共用目录读）"
    );

    set_isolation(&env, &id, "isolated").expect("第一次改档位 = 懒创建档案");
    assert_eq!(
        isolation_of(&env, &env.game, &id, "A"),
        "isolated",
        "实例文件里写下的档位优先于基底档"
    );

    let list = unlucky_core::game::install::instance::read_profiles(&env.layout).expect("读档案");
    assert_eq!(list.profiles.len(), 1, "懒创建只该写一条");
    let created = &list.profiles[0];
    assert_eq!(
        created.id.as_str(),
        id,
        "档案 id 必须与视图 id 一致（否则下次列表出两条）"
    );
    assert_eq!(created.version_id, "A");
    assert_eq!(created.name, "A");

    // 幂等：再改一次不会长出第二条档案。
    set_isolation(&env, &id, "shared").expect("第二次改档位");
    let list = unlucky_core::game::install::instance::read_profiles(&env.layout).expect("读档案");
    assert_eq!(list.profiles.len(), 1, "重复改档位不该再写第二条档案");

    // 外部实例仍然只出现一条（档案那条）。
    assert_eq!(instances(&env).len(), 1);
}

/// 外部实例的启动参数：读得到视图、写回不报「找不到实例」。
#[test]
fn external_instance_launch_args_are_usable() {
    let root = temp::Root::new("ull-host-game-union-args");
    let env = HostEnv::at_root(&root.0);
    write_version(&env, "A");

    let snapshot = instances(&env);
    let tile = &snapshot[0];
    assert_eq!(
        tile.launch.instance_id, tile.id,
        "启动参数视图绑的是同一个实例"
    );
    assert_eq!(tile.launch.mc_version, "A");

    let patch = crate::dto::LaunchArgsPatch {
        jvm_args: Some("-XX:+UseG1GC".to_string()),
        ..crate::dto::LaunchArgsPatch::default()
    };
    let mut host = CoreHost::headless(env.clone());
    host.apply_launch_args(&tile.id, &patch)
        .expect("外部实例写启动参数不该报「找不到实例」");

    let list = unlucky_core::game::install::instance::read_profiles(&env.layout).expect("读档案");
    assert_eq!(list.profiles.len(), 1, "写参数同时懒创建了档案");
    let reread = instances(&env);
    assert_eq!(reread.len(), 1);
    assert_eq!(reread[0].launch.jvm_args, "-XX:+UseG1GC");
}

/// **用户现场逐字复现**：`versions/樱落怡然客户端/樱落怡然客户端.json`
/// （`id` 与文件夹同名、`type` 是 `release`、没有 `inheritsFrom`）⇒ 列表里 1 条，名字就是它。
///
/// 这一条与 [`versions_on_disk_become_instances`] 的区别只在**目录名是中文**：那正是让
/// 「实例 id 直接沿用版本 id」这个看起来最自然的写法当场失败的地方
/// （`is_valid_instance_id` 只收 ASCII），而且失败点离现场很远（启动时才报实例设置读不出来）。
#[test]
fn the_chinese_version_folder_from_the_field_report_shows_up() {
    let root = temp::Root::new("ull-host-game-union-cjk");
    let env = HostEnv::at_root(&root.0);
    let name = "樱落怡然客户端";
    let path = env.game.version_json(name);
    std::fs::create_dir_all(path.parent().expect("版本目录")).expect("版本目录");
    std::fs::write(&path, format!(r#"{{"id":"{name}","type":"release"}}"#)).expect("写版本 JSON");

    let snapshot = instances(&env);
    assert_eq!(snapshot.len(), 1, "用户现场应当看到 1 个实例：{snapshot:?}");
    let tile = &snapshot[0];
    assert_eq!(tile.name, name, "显示名 = 文件夹名（不是哈希）");
    assert_eq!(tile.version_id, name);
    assert!(
        unlucky_core::platform::layout::is_valid_instance_id(&tile.id),
        "中文版本目录合成了一个非法实例 id：{}",
        tile.id
    );
    assert!(
        !tile.id.contains(name),
        "实例 id 不该是版本目录名本身（那份白名单只收 ASCII）：{}",
        tile.id
    );
}

// ------------------------------------------------------- 运行目录判据（M273 r1 · P2-1）
//
// **真值表**（自动发现的实例）：
//
// | `versions/<id>/` 里有 | 隔离档 | gameDir | 为什么 |
// |---|---|---|---|
// | `mods` / `saves` / `config` / `options.txt` 任一 | `isolated` | `versions/<id>` | 它本来就是「版本隔离」形态，别人的数据就放在里面 |
// | 一个都没有 | `shared` | 游戏根（`.minecraft`） | 从没用过隔离目录，写进 `versions/<id>` 等于往别人的版本目录里拉屎 |
//
// 两条用例都顺带断言**派生前后盘上零变化**：判据是只读的，写盘只在用户第一次改设置时发生。

/// `versions/A/` 里只有清单 ⇒ 按**共用目录**跑（gameDir = 游戏根）。
#[test]
fn external_instance_without_traces_runs_from_the_game_root() {
    let root = temp::Root::new("ull-host-game-union-shared");
    let env = HostEnv::at_root(&root.0);
    write_version(&env, "A");

    let before = temp::snapshot(&env);
    let snapshot = instances(&env);
    assert_eq!(snapshot.len(), 1);
    assert_eq!(
        snapshot[0].isolation, "shared",
        "没有 mods / saves / config / options.txt ⇒ 共用目录"
    );
    let dir = super::super::saves::run_dir(&env, &snapshot[0]).expect("派生运行目录");
    assert_eq!(
        dir,
        env.game.root(),
        "共用目录的运行目录应当就是 .minecraft 根"
    );
    temp::assert_no_session_logs(&env);
    assert_eq!(
        before,
        temp::snapshot(&env),
        "判定 + 派生运行目录不许在盘上多出任何东西（游戏根与 config/ 两棵树逐字不变）"
    );
}

/// `versions/B/mods/` 存在 ⇒ 按**独立目录**跑（gameDir = `versions/B`）。
#[test]
fn external_instance_with_mods_runs_in_its_version_folder() {
    let root = temp::Root::new("ull-host-game-union-isolated");
    let env = HostEnv::at_root(&root.0);
    write_version(&env, "B");
    std::fs::create_dir_all(env.game.version_dir("B").join("mods")).expect("mods 目录");

    let before = temp::snapshot(&env);
    let snapshot = instances(&env);
    assert_eq!(snapshot.len(), 1);
    assert_eq!(
        snapshot[0].isolation, "isolated",
        "`versions/B/mods/` 是「这个版本自带数据」的痕迹 ⇒ 独立目录"
    );
    let dir = super::super::saves::run_dir(&env, &snapshot[0]).expect("派生运行目录");
    assert_eq!(
        dir,
        env.game.version_dir("B"),
        "独立目录的运行目录应当是它自己的版本文件夹"
    );
    temp::assert_no_session_logs(&env);
    assert_eq!(
        before,
        temp::snapshot(&env),
        "判定 + 派生运行目录不许在盘上多出任何东西（游戏根与 config/ 两棵树逐字不变）"
    );
}
