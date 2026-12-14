//! M625 的 presenter 侧判据（从 `instance_actions.rs` 拆出守 400 行）。
//!
//! | 用例 | 抓得住 |
//! |---|---|
//! | `a_version_id_that_escapes_the_versions_dir_is_refused` | 第 1 道闸（`..` / 分隔符 / 盘符 / 绝对路径 / 空） |
//! | `a_target_that_is_not_a_direct_child_is_refused` | 第 4 道闸的判据本体（纯函数） |
//! | `the_direct_child_gate_rejects_when_the_judgement_says_no` | 第 4 道闸的**可注入**行为用例（复审 P3-1） |
//! | `a_symlinked_version_dir_is_refused` | 第 3 道闸（符号链接；建不了链接的机器上跳过并说明） |
//! | `a_version_path_that_is_not_a_directory_is_refused` | 目标存在但不是目录 |
//! | `a_second_delete_is_refused_until_the_first_releases` | 重入闸 RAII |
//! | `a_refused_reentry_leaves_a_receipt` | 重入被拒有 Warn 回执 |
//! | `deleting_an_instance_removes_it_from_the_snapshot` | 删除后**快照**里不再有它（抓假删） |
//! | `a_leftover_profile_is_cleaned_when_the_version_directory_is_already_gone` | 复审 P2-1：目录已不在仍能清档案（不再是死胡同） |
//! | `deleting_a_shared_instance_leaves_the_shared_game_directories_alone` | 复审 P3-4：shared 哨兵文件一个字节不动 |
//! | `the_folder_that_gets_opened_is_the_version_directory` | 打开的是版本目录（路径层面） |

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use unlucky_core::game::install::instance::{read_profiles, write_profiles};
use unlucky_core::game::{InstanceProfile, ProfileId, ProfileList};

use crate::dto::{
    AppCommand, AppEvent, Backend, CoreEvent, InstanceSummary, GATE_OUTSIDE_PARENT_CODE,
};
use crate::toast::{ToastKind, DELETE_CLEANED_STALE_CODE, DELETING_IN_PROGRESS_CODE};

use super::super::env::HostEnv;
use super::gates::{
    find_instance, game_of, gated_child, gated_child_with, is_direct_child, version_dir_in,
};
use super::{begin_delete, CoreHost};

/// 一个干净的唯一临时根（用例结束不强制删：失败时留下现场比删干净更有用）。
pub(super) fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("ull-m625-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("临时根");
    root
}

/// 一个档案 + 可选盘上版本目录的临时 host 环境。
///
/// `id` 必须**每个用例一个**：重入闸是进程级 `static`，并行用例共用 `abc` 时会把彼此的删除
/// 挡成「正在删除中」（实测过）。
pub(super) fn env_with_profile(root: &Path, id: &str, with_version: bool) -> HostEnv {
    let env = HostEnv::at_root(root);
    std::fs::create_dir_all(root.join(".ULL/config")).expect("config");
    if with_version {
        let version_dir = root.join(".minecraft/versions/1.20.1");
        std::fs::create_dir_all(&version_dir).expect("版本目录");
        std::fs::write(version_dir.join("1.20.1.json"), "{}").expect("版本清单");
    }
    let mut list = ProfileList::default();
    list.profiles.push(InstanceProfile {
        id: ProfileId::new(id),
        name: "One".to_string(),
        version_id: "1.20.1".to_string(),
        ..InstanceProfile::default()
    });
    write_profiles(&env.layout, &list).expect("写档案");
    env
}

pub(super) fn env_with_one_profile(root: &Path, id: &str) -> HostEnv {
    env_with_profile(root, id, true)
}

// ------------------------------------------------------------ 四道闸

/// 第 1 道：版本 id 只能是单段名（`..` / 分隔符 / 盘符 / 绝对路径全部拒）。
#[test]
fn a_version_id_that_escapes_the_versions_dir_is_refused() {
    let root = temp_root("gate-escape");
    let versions = root.join("versions");
    std::fs::create_dir_all(versions.join("ok")).expect("versions");
    for name in ["..", "../escape", "a/b", "C:\\evil", "/abs", ""] {
        let refused = gated_child(&versions, name);
        assert!(refused.is_err(), "{name:?} 必须被拒：{refused:?}");
    }
    assert!(gated_child(&versions, "ok").is_ok(), "正常名字要放行");
}

/// 第 4 道闸的判据本体：正规化后必须仍是 `versions/` 的直接子目录。
#[test]
fn a_target_that_is_not_a_direct_child_is_refused() {
    let versions = Path::new("/game/versions");
    assert!(is_direct_child(
        Path::new("/game/versions/1.20.1"),
        versions
    ));
    assert!(!is_direct_child(
        Path::new("/game/versions/1.20.1/run"),
        versions
    ));
    assert!(!is_direct_child(Path::new("/game/other/1.20.1"), versions));
}

/// 第 4 道闸的**行为**用例（复审 P3-1）：注入一个恒假的判据，让 `gated_child_with` 走到
/// 「规范化后不在 `versions/` 之下」那一支。
///
/// 为什么要注入：本平台（Windows）上 junction / 符号链接先被第 3 道闸拒（rustc 1.99.1 实测
/// `symlink_metadata` 对 junction 报 `is_symlink = true`），生产链路上这一支物理不可达。判据
/// 因此必须能注入，否则删掉这道闸没有任何用例会红。
#[test]
fn the_direct_child_gate_rejects_when_the_judgement_says_no() {
    let root = temp_root("gate-injected");
    let versions = root.join("versions");
    std::fs::create_dir_all(versions.join("ok")).expect("versions");
    match gated_child_with(&versions, "ok", |_, _| false) {
        Err(error) => {
            assert_eq!(
                error.code(),
                GATE_OUTSIDE_PARENT_CODE,
                "要给出越界的稳定码：{error:?}"
            );
            let args = error.args();
            assert!(
                args.iter()
                    .any(|(name, value)| *name == "dir" && value.ends_with("ok")),
                "参数要带实际路径（越界的那一个）：{args:?}"
            );
            assert!(
                args.iter()
                    .any(|(name, value)| *name == "path" && value.ends_with("versions")),
                "参数要带父目录：{args:?}"
            );
        }
        other => panic!("第 4 道闸必须拒绝：{other:?}"),
    }
}

/// 第 3 道：符号链接一律拒绝（链接到根外更拒）。创建不了链接的机器上跳过并说明。
#[test]
fn a_symlinked_version_dir_is_refused() {
    let root = temp_root("gate-link");
    let versions = root.join("versions");
    let outside = root.join("outside/1.20.1");
    std::fs::create_dir_all(&versions).expect("versions");
    std::fs::create_dir_all(&outside).expect("outside");
    if make_dir_link(&outside, &versions.join("1.20.1")).is_err() {
        eprintln!("跳过符号链接闸门：这台机器不允许创建目录符号链接（需要开发者模式 / 管理员）");
        return;
    }
    let refused = gated_child(&versions, "1.20.1");
    assert!(refused.is_err(), "符号链接必须被拒：{refused:?}");
}

#[cfg(unix)]
pub(super) fn make_dir_link(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
pub(super) fn make_dir_link(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_dir(target, link)
}

#[cfg(not(any(unix, windows)))]
pub(super) fn make_dir_link(_target: &Path, _link: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other("这个平台没有目录符号链接"))
}

/// 目标存在但不是目录（例如同名文件）也拒。
#[test]
fn a_version_path_that_is_not_a_directory_is_refused() {
    let root = temp_root("gate-file");
    let versions = root.join("versions");
    std::fs::create_dir_all(&versions).expect("versions");
    std::fs::write(versions.join("1.20.1"), "not a directory").expect("文件");
    assert!(gated_child(&versions, "1.20.1").is_err());
}

// ------------------------------------------------------------ 重入闸

/// 同一 id 第二次进入删除必须被拒；第一份标记释放后又能进（RAII 的 `Drop`）。
#[test]
fn a_second_delete_is_refused_until_the_first_releases() {
    let first = begin_delete("reentrant").expect("第一次");
    assert!(
        begin_delete("reentrant").is_err(),
        "在删的同一个实例必须被拒"
    );
    drop(first);
    assert!(begin_delete("reentrant").is_ok(), "释放之后要能再进");
}

/// 重入被拒时**有回执**（一条 Warn Toast），不做静默空操作。
#[test]
fn a_refused_reentry_leaves_a_receipt() {
    let root = temp_root("reentry-receipt");
    let env = env_with_one_profile(&root, "held");
    let mut host = CoreHost::new(env);
    let _held = begin_delete("held").expect("先占住");
    host.delete_instance("held");
    let events = host.drain_events();
    // M673：断言**稳定码 + 参数**（键化后 `text` 落码本身，不再含中文）。
    let refused = events.iter().any(|event| {
        matches!(
            event,
            AppEvent::Toast(toast)
                if toast.kind == ToastKind::Warn
                    && toast.key.as_deref() == Some(DELETING_IN_PROGRESS_CODE)
                    && toast.args.iter().any(|(name, value)| name == "id" && value == "held")
        )
    });
    assert!(refused, "重入被拒必须留一条回执：{events:?}");
}

// ------------------------------------------------------------ 删除的列表层面判据

/// 删完之后，**实例快照**里不再有它（抓「假删」），目录与档案也真的没了。
///
/// 快照由 host 的扫描线程回程给（`refresh_instances`），所以这里 poll `tick` + `drain_events`
/// 直到 `InstancesChanged` 里找不到它（最多 5 s）。只断言「目录不存在」证明不了用户看到的效果。
#[test]
fn deleting_an_instance_removes_it_from_the_snapshot() {
    let root = temp_root("delete-e2e");
    let env = env_with_one_profile(&root, "e2e");
    let mut host = CoreHost::new(env);

    // 先让首份快照落地（没有它，「删完不再出现」可能只是「从来没出现过」）。
    host.dispatch(AppCommand::RefreshAll);
    let first = wait_for_snapshot(&mut host, |list| {
        list.iter().any(|instance| instance.id == "e2e")
    });
    assert!(first, "删除之前这个实例必须在快照里");

    host.dispatch(AppCommand::DeleteInstance("e2e".to_string()));
    let events = host.drain_events();
    assert!(
        !root.join(".minecraft/versions/1.20.1").exists(),
        "版本目录必须被删掉：{events:?}"
    );
    let seen_again = wait_for_snapshot(&mut host, |list| {
        !list.iter().any(|instance| instance.id == "e2e")
    });
    assert!(seen_again, "删除后快照里不该再有它（否则就是假删）");
}

/// 复审 P2-1：目录已经不在了、档案还在 ⇒ 再点一次删除必须**清掉档案**（不是死胡同）。
///
/// 造的是「上次删目录成功、`write_profiles` 失败」的结局：版本目录不存在，`profiles.json` 里
/// 仍有 `abc`。旧实现在闸门「目录不存在」处直接 return，这条用例会红。
#[test]
fn a_leftover_profile_is_cleaned_when_the_version_directory_is_already_gone() {
    let root = temp_root("leftover-profile");
    let env = env_with_profile(&root, "leftover", false);
    let mut host = CoreHost::new(env);

    host.dispatch(AppCommand::DeleteInstance("leftover".to_string()));

    let events = host.drain_events();
    let cleaned = events.iter().any(|event| {
        matches!(
            event,
            AppEvent::Toast(toast)
                if toast.kind == ToastKind::Info
                    && toast.key.as_deref() == Some(DELETE_CLEANED_STALE_CODE)
        )
    });
    assert!(cleaned, "要回执「已清理残留清单项」：{events:?}");

    let reread = HostEnv::at_root(&root);
    assert!(
        read_profiles(&reread.layout)
            .expect("读清单")
            .profiles
            .is_empty(),
        "残留档案必须被清掉（否则删除按钮永远是死胡同）"
    );
    assert!(
        wait_for_snapshot(&mut host, |list| {
            !list.iter().any(|instance| instance.id == "leftover")
        }),
        "清理后快照里不该再有它"
    );
}

/// 复审 P3-4：**shared** 实例只删 `versions/<id>`，共享根上的 `saves/` / `mods/` / `config/`
/// 一个字节都不动（哨兵文件判据；将来有人「顺手清理运行目录」这里会红）。
#[test]
fn deleting_a_shared_instance_leaves_the_shared_game_directories_alone() {
    let root = temp_root("shared-sentinel");
    let env = env_with_one_profile(&root, "shared");
    super::super::settings::set(&env, "instances.mode", "shared").expect("切到 shared");

    let sentinels = [
        "saves/Sentinel/level.dat",
        "mods/sentinel.jar",
        "config/sentinel.toml",
    ];
    for name in sentinels {
        let path = root.join(".minecraft").join(name);
        std::fs::create_dir_all(path.parent().expect("父目录")).expect("目录");
        std::fs::write(&path, b"keep").expect("哨兵");
    }

    let mut host = CoreHost::new(env);
    host.dispatch(AppCommand::RefreshAll);
    assert!(
        wait_for_snapshot(&mut host, |list| {
            list.iter()
                .any(|instance| instance.id == "shared" && instance.isolation == "shared")
        }),
        "前置：这必须是一个 shared 实例"
    );

    host.dispatch(AppCommand::DeleteInstance("shared".to_string()));
    assert!(
        !root.join(".minecraft/versions/1.20.1").exists(),
        "shared 实例的版本目录仍要删（否则列表里会再出现）"
    );
    for name in sentinels {
        assert!(
            root.join(".minecraft").join(name).is_file(),
            "共享数据必须原样保留：{name}"
        );
    }
    assert!(wait_for_snapshot(&mut host, |list| {
        !list.iter().any(|instance| instance.id == "shared")
    }));
}

/// 「打开文件夹」打开的**就是版本目录**（路径层面的判据；真拉起文件管理器那一步在 core 的
/// `platform::opener`，它是平台分支不是本单的逻辑）。
#[test]
fn the_folder_that_gets_opened_is_the_version_directory() {
    let root = temp_root("open-path");
    let env = env_with_one_profile(&root, "open");
    let instance = find_instance(&env, "open").expect("实例");
    let via_helpers =
        version_dir_in(&game_of(&env, &instance), &instance.version_id).expect("解析版本目录");
    let expected = root
        .join(".minecraft/versions/1.20.1")
        .canonicalize()
        .expect("版本目录存在");
    assert_eq!(instance.version_id, "1.20.1");
    assert_eq!(
        via_helpers, expected,
        "打开的是实例自己的版本目录，不是共享游戏根"
    );
    // M636：命令本体走「已发布快照 + 单实例复核」，必须得到同一个目录。
    let snapshot = super::super::game::instances(&env);
    let via_command = super::resolve_instance_dir(&env, &snapshot, "open").expect("解析版本目录");
    assert_eq!(
        via_command, expected,
        "命令路径与判据路径必须指向同一个目录"
    );
}

/// poll 到某一份 `InstancesChanged` 满足 `done`（最多 5 s）。返回是否等到。
pub(super) fn wait_for_snapshot(
    host: &mut CoreHost,
    done: impl Fn(&[InstanceSummary]) -> bool,
) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        host.tick(Duration::from_millis(20));
        for event in host.drain_events() {
            if let AppEvent::Core(CoreEvent::InstancesChanged(list)) = event {
                if done(&list) {
                    return true;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}
