//! M648：启动刷新四段的判据（放 `logs/` 下：`host/mod.rs` 贴 400 线，本 mission 只开了 `logs/**`）。
//!
//! 五条覆盖：
//!
//! | 用例 | 抓得住 | 变异 |
//! |---|---|---|
//! | [`a_cold_start_requests_each_segment_exactly_once`] | 双跑：`build` 里重新加回 `refresh_all` ⇒ 账本变成 2/2/2/2 | `host/mod.rs` 的 `CoreHost::new` 里补一次 `refresh_all` |
//! | [`a_cold_start_returns_before_the_deferrable_segments`] | 某一段又改回同步 ⇒ 派发返回时它的事件已经躺在队列里 | `host/logs/refresh.rs` 的 `request_log_sessions` / `request_java` 改成同步 `send` |
//! | [`a_cold_start_fills_all_four_segments`] | 可延后段「永远不填」（后台作业没起 / 回执被丢） | 删 `tick` 里的 `settle_startup_replies` |
//! | [`a_sync_refresh_inside_the_startup_round_drops_the_stale_startup_replies`] | 同代次内插队（手动刷新 / 同步 Java 页）后旧回执覆盖新结果 | 去掉 `settle_startup_replies` 里 `sent` 的比较 |
//! | [`a_reply_from_the_previous_startup_round_is_dropped`] | 上一轮启动回执覆盖当代次 | 去掉 `settle_startup_replies` 里 `epoch` 的比较 |

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use unlucky_core::launch::session_index::{self, SessionIndexEntry};

use crate::dto::{AppCommand, AppEvent, Backend, CoreEvent, JavaPageView};
use crate::host::{accounts, HostEnv};

use super::*;

/// 临时数据根。
fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("ull-m648-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

/// 一个带**一场历史会话**的数据根：会话列表段不该靠空表过关。
fn env_with_one_session(root: &Path) -> HostEnv {
    let env = HostEnv::at_root(root);
    std::fs::create_dir_all(env.layout.config()).expect("config 目录");
    std::fs::create_dir_all(env.layout.auth_data()).expect("auth 目录");
    let entry = SessionIndexEntry {
        session_id: "m648-session".to_string(),
        instance_id: "m648-instance".to_string(),
        instance_name: "M648".to_string(),
        game_version: "1.20.1".to_string(),
        started_at: "2026-11-01T10:00:00.000Z".to_string(),
        ended_at: "2026-11-01T10:01:00.000Z".to_string(),
        duration_ms: 60_000,
        exit_code: Some(0),
        exit_type: Some("normal".to_string()),
        ..SessionIndexEntry::default()
    };
    let index = session_index::index_path(&env.sessions_root());
    if let Some(parent) = index.parent() {
        std::fs::create_dir_all(parent).expect("索引目录");
    }
    session_index::append(&index, &entry).expect("写会话索引");
    env
}

/// 冷启动的形状：**生产装配**（`CoreHost::new`，不自带刷新）+ 界面 `on_boot` 的那一条命令。
fn cold_start(env: HostEnv) -> CoreHost {
    let mut host = CoreHost::new(env);
    host.dispatch(AppCommand::RefreshAll);
    host
}

#[test]
fn a_cold_start_requests_each_segment_exactly_once() {
    let root = temp_root("once");
    let mut host = cold_start(env_with_one_session(&root));

    assert_eq!(
        host.startup_requests(),
        [1, 1, 1, 1],
        "冷启动（build + on_boot）里四段各只许被请求一次；双跑会让它变成 2"
    );

    // 反证：用户手动再刷新一次不该被「只一次」误伤（账本跟着涨）。
    host.dispatch(AppCommand::RefreshAll);
    assert_eq!(host.startup_requests(), [2, 2, 2, 2]);

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn a_cold_start_returns_before_the_deferrable_segments() {
    let root = temp_root("deferred");
    let mut host = cold_start(env_with_one_session(&root));

    // 派发返回 = `refresh_all` 已经跑完（还没有任何一拍 `tick`）。
    let events = host.drain_events();
    let has = |wanted: fn(&CoreEvent) -> bool| {
        events
            .iter()
            .any(|event| matches!(event, AppEvent::Core(core) if wanted(core)))
    };
    assert!(
        has(|event| matches!(event, CoreEvent::AccountsChanged(_))),
        "账户段必须同步到（导航轨头像位首帧就读它）"
    );
    assert!(
        has(|event| matches!(event, CoreEvent::SettingsChanged(_))),
        "设置组段必须同步到（设置屏首帧的输入）"
    );
    assert!(
        !has(|event| matches!(event, CoreEvent::LogSessionsChanged(_))),
        "会话列表段是可延后的：派发返回时它不该已经到了（那就说明它又跑在 UI 线程上了）"
    );
    assert!(
        !has(|event| matches!(event, CoreEvent::JavaChanged(_))),
        "Java 页段是可延后的：派发返回时它不该已经到了（`java -version` 探测还在后台）"
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn a_cold_start_fills_all_four_segments() {
    let root = temp_root("arrive");
    let env = env_with_one_session(&root);
    // 一个真账户：账户段不许靠「永远发空表」过关。
    accounts::add_offline(&env, "Steve").expect("写离线账户");
    let mut host = cold_start(env);

    let deadline = Instant::now() + Duration::from_secs(20);
    let (mut logs, mut accounts_ok, mut settings, mut java) = (false, false, false, false);
    while Instant::now() < deadline && !(logs && accounts_ok && settings && java) {
        host.tick(Duration::from_millis(20));
        for event in host.drain_events() {
            let AppEvent::Core(core) = event else {
                continue;
            };
            match core {
                CoreEvent::LogSessionsChanged(sessions) => {
                    assert!(
                        sessions.iter().any(|session| session.id == "m648-session"),
                        "会话列表段到了，但夹具那一场不在：{sessions:?}"
                    );
                    logs = true;
                }
                CoreEvent::AccountsChanged(list) => {
                    assert!(
                        list.iter().any(|account| account.name.contains("Steve")),
                        "账户段到了，但夹具账户不在：{list:?}"
                    );
                    accounts_ok = true;
                }
                CoreEvent::SettingsChanged(groups) => {
                    let ids: Vec<&str> = groups.iter().map(|group| group.id.as_str()).collect();
                    assert_eq!(
                        ids,
                        vec!["download", "mcp", "account"],
                        "设置组段到了，但分组不对（M697 追加了 account）"
                    );
                    settings = true;
                }
                CoreEvent::JavaChanged(page) => {
                    assert_eq!(page.vendors.len(), 4, "Java 页段到了，但发行版行不齐");
                    java = true;
                }
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    assert!(
        logs && accounts_ok && settings && java,
        "冷启动 20 s 内四段没有全部到达：logs={logs} accounts={accounts_ok} settings={settings} java={java}"
    );
    std::fs::remove_dir_all(&root).ok();
}

/// 同代次内的插队：启动段还没回来时，一条**更新**的同步事实先落地；之后那条「发车时快照」
/// 的启动回执必须被丢弃（`logs_sent` / `java_sent` 两道闸）。
///
/// 构造是确定性的，不靠线程赛跑：记下启动段发车那一刻的 `(epoch, sent)`，先走真实的用户动作
/// （`RefreshLogSessions` + 同步 `refresh_java`），再把旧回执塞回窄槽——这正是真线程迟到时
/// 携带的读数。变异（去掉 `sent` 比较）会让旧回执落地，本用例当场红。
#[test]
fn a_sync_refresh_inside_the_startup_round_drops_the_stale_startup_replies() {
    let root = temp_root("stale-sent");
    let mut host = cold_start(env_with_one_session(&root));

    let epoch = host.startup.epoch;
    let (old_logs_sent, old_java_sent) = (host.startup.logs_sent, host.startup.java_sent);

    // 更晚的同步事实插队：手动刷新会话 + 同步 Java 页刷新（`SetSetting` / `InstallJava` 走同一入口）。
    host.dispatch(AppCommand::RefreshLogSessions);
    host.refresh_java();
    let fresh = host.drain_events();
    let mut fresh_logs = fresh
        .iter()
        .find_map(|event| match event {
            AppEvent::Core(CoreEvent::LogSessionsChanged(sessions)) => Some(sessions.clone()),
            _ => None,
        })
        .expect("同步日志刷新必须发事件");
    assert!(
        fresh
            .iter()
            .any(|event| matches!(event, AppEvent::Core(CoreEvent::JavaChanged(_)))),
        "同步 Java 刷新必须发事件：{fresh:?}"
    );

    // 旧回执：代次仍相同，但 sent 停在发车那一刻（此后两类事件各发过一条）。
    let mut stale = fresh_logs.pop().expect("夹具里有一场会话");
    stale.id = "stale-startup".to_string();
    push(
        &host.startup.outbox,
        Reply::Logs {
            epoch,
            sent: old_logs_sent,
            sessions: vec![stale],
        },
    );
    push(
        &host.startup.outbox,
        Reply::Java {
            epoch,
            sent: old_java_sent,
            page: Box::new(JavaPageView {
                message: "stale-startup".to_string(),
                ..JavaPageView::new()
            }),
        },
    );

    host.tick(Duration::from_millis(20));
    let late = host.drain_events();
    assert!(
        !late.iter().any(|event| matches!(
            event,
            AppEvent::Core(CoreEvent::LogSessionsChanged(sessions))
                if sessions.iter().any(|session| session.id == "stale-startup")
        )),
        "过期的启动会话列表盖掉了更新的同步结果：{late:?}"
    );
    assert!(
        !late.iter().any(|event| matches!(
            event,
            AppEvent::Core(CoreEvent::JavaChanged(page)) if page.message == "stale-startup"
        )),
        "过期的启动 Java 页盖掉了更新的同步结果：{late:?}"
    );
    std::fs::remove_dir_all(&root).ok();
}

/// 上一轮启动刷新的回执：代次对不上整份丢（同代次插队由前一条用例守）。
///
/// 收据的 `sent` 故意取**当代次**的读数，让唯一能作废它的就是 `epoch`；变异（去掉代次比较）
/// 会让它落地，本用例红。
#[test]
fn a_reply_from_the_previous_startup_round_is_dropped() {
    let root = temp_root("stale-epoch");
    let mut host = cold_start(env_with_one_session(&root));
    let old_epoch = host.startup.epoch;

    // 第二轮刷新：代次 +1，旧轮的 job 全部过期。
    host.dispatch(AppCommand::RefreshAll);
    // 一条同步刷新把 sent 计数推起来（也给出一个可改 id 的会话夹具）。
    host.dispatch(AppCommand::RefreshLogSessions);
    let mut stale = host
        .drain_events()
        .iter()
        .find_map(|event| match event {
            AppEvent::Core(CoreEvent::LogSessionsChanged(sessions)) => sessions.first().cloned(),
            _ => None,
        })
        .expect("同步日志刷新必须发事件");
    stale.id = "stale-epoch".to_string();
    let sent = host.startup.logs_sent;
    push(
        &host.startup.outbox,
        Reply::Logs {
            epoch: old_epoch,
            sent,
            sessions: vec![stale],
        },
    );

    host.tick(Duration::from_millis(20));
    let late = host.drain_events();
    assert!(
        !late.iter().any(|event| matches!(
            event,
            AppEvent::Core(CoreEvent::LogSessionsChanged(sessions))
                if sessions.iter().any(|session| session.id == "stale-epoch")
        )),
        "上一轮启动刷新的回执不许覆盖当代次：{late:?}"
    );
    std::fs::remove_dir_all(&root).ok();
}
