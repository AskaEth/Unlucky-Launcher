//! M636：结构判据——一次点击在调用方线程上**不扫盘**。
//!
//! 判据是「当前线程的 `Found::scan` 计数」而不是墙钟：墙钟在 CI 上必抖，而「这次点击同步扫了
//! 几遍全部根」是确定性的。后台刷新的扫描跑在别的线程，不计入（那是设计要的，不是点击成本）。
//!
//! | 用例 | 抓得住 | 变异 |
//! |---|---|---|
//! | `open_resolution_does_not_rescan_the_roots` | 打开目录的解析段 0 次全根扫描；计数器本身能记到 `game::instances` 的 1 次 | `instance_in_snapshot` 改回 `find_instance`、`game_of_instance` 改回 `game_for`（计数 1 或 2） |
//! | `deleting_an_instance_does_not_rescan_the_roots` | 删除（含引用检查）0 次同步扫描，目录仍真被删、回执仍是成功 | 同上 |
//! | `deleting_a_discovered_instance_still_targets_its_own_root_without_rescanning` | 多根外部实例 0 次同步扫描，删的是外部根那份 | 根解析回落配置根（目录没删掉） |

use crate::dto::{is_discovered_instance, AppCommand, AppEvent, Backend};
use crate::toast::ToastKind;

use super::super::game;
use super::tests::{env_with_profile, temp_root, wait_for_snapshot};
use super::{resolve_instance_dir, CoreHost};

/// 先把首份快照等到（M636 的解析读的就是它）。
fn snapshot_ready(host: &mut CoreHost, id: &str) {
    host.dispatch(AppCommand::RefreshAll);
    assert!(
        wait_for_snapshot(host, |list| list.iter().any(|entry| entry.id == id)),
        "前置：{id} 要在已发布快照里"
    );
}

/// 计数器必须真的记账：先把 `game::instances` 记成 1 次，后面那个 0 才不是假绿。
fn assert_counter_works(host: &CoreHost) {
    game::reset_scan_counter(host.env());
    let _ = game::instances(host.env());
    assert_eq!(
        game::scans_on_current_thread(host.env()),
        1,
        "结构判据的计数器没记到 `game::instances` —— 后面的 0 会是假绿"
    );
}

#[test]
fn open_resolution_does_not_rescan_the_roots() {
    let root = temp_root("scanoff-open");
    let env = env_with_profile(&root, "scanoff-open", true);
    let mut host = CoreHost::new(env);
    snapshot_ready(&mut host, "scanoff-open");
    assert_counter_works(&host);

    game::reset_scan_counter(host.env());
    let dir = resolve_instance_dir(host.env(), &host.published, "scanoff-open").expect("解析");
    assert_eq!(
        game::scans_on_current_thread(host.env()),
        0,
        "一次点击的解析段不许重扫全部根（读已发布快照 + 单实例复核即可）"
    );

    let expected = root
        .join(".minecraft/versions/1.20.1")
        .canonicalize()
        .expect("版本目录存在");
    assert_eq!(dir, expected, "打开的还是实例自己的版本目录");
}

#[test]
fn deleting_an_instance_does_not_rescan_the_roots() {
    let root = temp_root("scanoff-delete");
    let env = env_with_profile(&root, "scanoff-delete", true);
    let mut host = CoreHost::new(env);
    snapshot_ready(&mut host, "scanoff-delete");

    game::reset_scan_counter(host.env());
    host.dispatch(AppCommand::DeleteInstance("scanoff-delete".to_string()));
    let events = host.drain_events();
    assert_eq!(
        game::scans_on_current_thread(host.env()),
        0,
        "删除（含引用检查）不许在点击拍里重扫全部根"
    );
    assert!(
        !root.join(".minecraft/versions/1.20.1").exists(),
        "版本目录仍要真被删掉：{events:?}"
    );
    assert!(
        events.iter().any(|event| matches!(
            event,
            AppEvent::Toast(toast) if toast.kind == ToastKind::Success
        )),
        "删除成功的回执不能丢：{events:?}"
    );
}

#[test]
fn deleting_a_discovered_instance_still_targets_its_own_root_without_rescanning() {
    let root = temp_root("scanoff-ext");
    let mut env = env_with_profile(&root, "local", true);
    let official = root.join("official/.minecraft");
    let official_version = official.join("versions/1.20.1");
    std::fs::create_dir_all(&official_version).expect("官方根版本目录");
    std::fs::write(official_version.join("1.20.1.json"), r#"{"id":"1.20.1"}"#).expect("官方根清单");
    env.standard_game = Some(official.clone());
    let mut host = CoreHost::new(env);
    snapshot_ready(&mut host, "local");

    let external = host
        .published
        .iter()
        .find(|instance| is_discovered_instance(&instance.id))
        .cloned()
        .expect("前置：官方根的同名版本要在快照里");

    game::reset_scan_counter(host.env());
    host.dispatch(AppCommand::DeleteInstance(external.id.clone()));
    let events = host.drain_events();
    assert_eq!(
        game::scans_on_current_thread(host.env()),
        0,
        "多根外部实例的根解析必须是哈希定位，不是全根扫描"
    );
    assert!(
        !official_version.exists(),
        "删的必须是外部根那份目录：{events:?}"
    );
    assert!(
        root.join(".minecraft/versions/1.20.1").exists(),
        "配置根的同名版本是两个实例，不许被连带删除"
    );
}
