//! M629：共用版本目录的删除判据（从 `tests.rs` 拆出守 400 行）。
//!
//! | 用例 | 抓得住 |
//! |---|---|
//! | `deleting_an_instance_keeps_a_version_dir_another_profile_still_uses` | 同根共用版本 ⇒ 只移档案、文件与另一个实例都还在、回执说「只移除本条」并给手动清理入口 |
//! | `deleting_a_discovered_instance_ignores_a_same_version_profile_in_another_root` | 跨根同名**不算**共用：删外部磁贴必须删外部根那份目录（M629 r1 P2-1） |
//! | `an_unreadable_profile_list_refuses_the_delete_instead_of_dropping_files` | 读清单失败 ⇒ fail-closed，拒绝删除且不动盘 |
//!
//! 反向（独占实例删完目录**确实**没了）在 `tests.rs` 的
//! `deleting_an_instance_removes_it_from_the_snapshot`：把判据写成「只要有任何档案就保留」会让它红。

use std::path::Path;
use std::time::{Duration, Instant};

use unlucky_core::game::install::instance::{read_profiles, write_profiles};
use unlucky_core::game::{InstanceProfile, ProfileId, ProfileList};

use crate::dto::{
    is_discovered_instance, AppCommand, AppEvent, Backend, CoreEvent, InstanceSummary,
    GATE_PROFILES_UNREADABLE_DELETE_CODE,
};
use crate::toast::{ToastKind, SHARED_REMOVED_CODE};

use super::super::env::HostEnv;
use super::tests::{env_with_profile, temp_root, wait_for_snapshot};
use super::CoreHost;

/// 两条不同名、同 `version_id` 的档案 + 盘上那份共用的版本目录（带哨兵）。
fn env_with_two_profiles_sharing_a_version(root: &Path) -> HostEnv {
    let env = HostEnv::at_root(root);
    std::fs::create_dir_all(root.join(".ULL/config")).expect("config");
    let version_dir = root.join(".minecraft/versions/1.20.1");
    std::fs::create_dir_all(version_dir.join("mods")).expect("版本目录");
    std::fs::write(version_dir.join("1.20.1.json"), "{}").expect("版本清单");
    std::fs::write(version_dir.join("mods/sentinel.jar"), b"keep").expect("哨兵");
    let mut list = ProfileList::default();
    for (id, name) in [("keep-a", "Alpha"), ("keep-b", "Beta")] {
        list.profiles.push(InstanceProfile {
            id: ProfileId::new(id),
            name: name.to_string(),
            version_id: "1.20.1".to_string(),
            ..InstanceProfile::default()
        });
    }
    write_profiles(&env.layout, &list).expect("写档案");
    env
}

/// 两条档案共用同一 `version_id`（不同名）：删 A ⇒ A 消失、B 仍在、共用文件不动、回执说「只移除本条」。
///
/// 反向护栏在 `tests.rs`（独占实例删完目录必须真的不在）：只保留不删的假修复会被那一条抓住。
#[test]
fn deleting_an_instance_keeps_a_version_dir_another_profile_still_uses() {
    let root = temp_root("shared-version");
    let env = env_with_two_profiles_sharing_a_version(&root);
    let mut host = CoreHost::new(env);
    host.dispatch(AppCommand::RefreshAll);
    assert!(
        wait_for_snapshot(&mut host, |list| {
            list.iter().any(|instance| instance.id == "keep-a")
                && list.iter().any(|instance| instance.id == "keep-b")
        }),
        "前置：两条档案都要在快照里"
    );

    host.dispatch(AppCommand::DeleteInstance("keep-a".to_string()));
    let events = host.drain_events();

    // M673：回执走稳定码 + 三个参数（`name` / `sharers` / `dir`）。句子里那句「只移除本条、
    // 文件已保留」由目录条目保证（i18n 金表钉住），这里钉住「码对、参数点得到名与目录」。
    let receipt = events
        .iter()
        .find_map(|event| match event {
            AppEvent::Toast(toast) if toast.kind == ToastKind::Warn => Some(toast),
            _ => None,
        })
        .unwrap_or_else(|| panic!("共用版本目录必须留一条 Warn 回执：{events:?}"));
    assert_eq!(
        receipt.key.as_deref(),
        Some(SHARED_REMOVED_CODE),
        "回执不能说「已删除」：{receipt:?}"
    );
    let arg = |name: &str| {
        receipt
            .args
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
            .unwrap_or_else(|| panic!("回执缺少参数 {name}：{:?}", receipt.args))
    };
    assert_eq!(arg("name"), "Alpha", "回执要点名被移除的那条档案");
    assert!(
        arg("sharers").contains("Beta"),
        "回执要点名还在共用它的实例：{receipt:?}"
    );
    assert!(
        arg("dir").contains("1.20.1"),
        "回执要给出共用的版本目录：{receipt:?}"
    );

    let version_dir = root.join(".minecraft/versions/1.20.1");
    let canonical = version_dir.canonicalize().expect("版本目录存在");
    let shown = super::pretty::pretty_path(&canonical, cfg!(windows));
    assert_eq!(
        arg("dir"),
        shown,
        "回执里的目录参数要是展示形态（「手动清理该目录」指的就是它）：{receipt:?}"
    );
    if cfg!(windows) {
        assert!(
            !arg("dir").contains(r"\\?\"),
            "回执里的路径不能带 Windows verbatim 前缀：{receipt:?}"
        );
    }
    assert!(
        version_dir.join("mods/sentinel.jar").is_file(),
        "另一个实例的数据必须原样保留（删掉就是数据丢失）"
    );

    let reread = HostEnv::at_root(&root);
    let list = read_profiles(&reread.layout).expect("读清单");
    assert_eq!(list.profiles.len(), 1, "只该剩下 B：{list:?}");
    assert_eq!(list.profiles[0].id.as_str(), "keep-b");

    assert!(
        wait_for_snapshot(&mut host, |list| {
            !list.iter().any(|instance| instance.id == "keep-a")
                && list.iter().any(|instance| instance.id == "keep-b")
        }),
        "A 要从快照消失，B 必须仍在"
    );
}

/// 配置根档案 `1.20.1` + `standard_game` 里同名版本：删**外部根**的磁贴必须删外部根那份目录。
///
/// 只比 `version_id` 的实现会把配置根的档案当成共用者 ⇒ 外部目录留下、回执谎称本地档案共用它、
/// 磁贴刷新后原地复活（外部实例没有档案，`remove_profile` 返回 `false`，整个删除是空操作）
/// ——M629 r1 P2-1 的现场。
#[test]
fn deleting_a_discovered_instance_ignores_a_same_version_profile_in_another_root() {
    let root = temp_root("cross-root");
    let mut env = env_with_profile(&root, "local", true);
    let official = root.join("official/.minecraft");
    let official_version = official.join("versions/1.20.1");
    std::fs::create_dir_all(&official_version).expect("官方根版本目录");
    std::fs::write(official_version.join("1.20.1.json"), r#"{"id":"1.20.1"}"#).expect("官方根清单");
    env.standard_game = Some(official.clone());
    let mut host = CoreHost::new(env);
    host.dispatch(AppCommand::RefreshAll);

    let external = wait_for_instance(&mut host, |instance| {
        instance.version_id == "1.20.1" && is_discovered_instance(&instance.id)
    })
    .expect("前置：官方根的同名版本要作为 ext- 实例出现");

    host.dispatch(AppCommand::DeleteInstance(external.id.clone()));
    let events = host.drain_events();
    assert!(
        !official_version.exists(),
        "外部根那份版本目录必须被删掉（它没有同根共用者）：{events:?}"
    );
    assert!(
        root.join(".minecraft/versions/1.20.1").exists(),
        "配置根的同名版本是两个实例，不许被连带删除"
    );
    assert!(
        !events.iter().any(|event| matches!(
            event,
            AppEvent::Toast(toast)
                if toast.kind == ToastKind::Warn
                    && toast.key.as_deref() == Some(SHARED_REMOVED_CODE)
        )),
        "没有同根共用者时不许回执「共用版本目录」：{events:?}"
    );
    assert!(
        read_profiles(&HostEnv::at_root(&root).layout)
            .expect("读清单")
            .profiles
            .iter()
            .any(|profile| profile.id.as_str() == "local"),
        "本地档案必须还在"
    );
    assert!(
        wait_for_snapshot(&mut host, |list| {
            !list.iter().any(|instance| instance.id == external.id)
                && list.iter().any(|instance| instance.id == "local")
        }),
        "外部磁贴要消失（不是原地复活），本地实例仍在"
    );
}

/// poll 到某条 `InstancesChanged` 里出现 `done` 的实例（最多 5 s），返回那一条。
fn wait_for_instance(
    host: &mut CoreHost,
    done: impl Fn(&InstanceSummary) -> bool,
) -> Option<InstanceSummary> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        host.tick(Duration::from_millis(20));
        for event in host.drain_events() {
            if let AppEvent::Core(CoreEvent::InstancesChanged(list)) = event {
                if let Some(found) = list.iter().find(|instance| done(instance)) {
                    return Some(found.clone());
                }
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}

/// 清单读不出来 ⇒ 判断不了引用关系 ⇒ **拒绝删除、一个字节都不动**（fail-closed）。
///
/// 造的是「`profiles.json` 坏了」：旧实现（以及把读失败当成空清单的写法）会继续往下删目录。
/// 用户看到的是「读实例清单失败，无法确认……已取消删除」这条 Error 回执。
#[test]
fn an_unreadable_profile_list_refuses_the_delete_instead_of_dropping_files() {
    let root = temp_root("unreadable-profiles");
    let env = env_with_profile(&root, "failclosed", true);
    let mut host = CoreHost::new(env);
    host.dispatch(AppCommand::RefreshAll);
    assert!(
        wait_for_snapshot(&mut host, |list| {
            list.iter().any(|instance| instance.id == "failclosed")
        }),
        "前置：实例要在快照里"
    );
    std::fs::write(root.join(".ULL/config/profiles.json"), b"not json").expect("破坏清单");

    host.dispatch(AppCommand::DeleteInstance("failclosed".to_string()));
    let events = host.drain_events();
    assert!(
        root.join(".minecraft/versions/1.20.1").exists(),
        "读不到引用关系时绝不能删文件：{events:?}"
    );
    let refused = events.iter().any(|event| {
        matches!(
            event,
            AppEvent::Toast(toast)
                if toast.kind == ToastKind::Error
                    && toast.key.as_deref() == Some(GATE_PROFILES_UNREADABLE_DELETE_CODE)
                    && toast.args.iter().any(|(name, value)| name == "reason" && !value.is_empty())
        )
    });
    assert!(
        refused,
        "要把读清单失败当成拒绝删除并回执，而不是当成「没有别人引用」：{events:?}"
    );
}
