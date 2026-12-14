//! 多实例并跑的 host 侧守门（M644）。
//!
//! 两条判据，都走**真 seam**（真的临时数据根、真的 `CoreHost::open_session`、真的
//! `AppState::apply_core`）：
//!
//! 1. 两场同时「在跑」（`launches` 按会话 id 记录、事件流已在盘上但**不在索引里**）时，
//!    各自 `open_session` 拿到的是自己那一份正文，交叉为 0；M672 起两场各有自己的游标。`
//! 2. 停止归属：`dispatch.rs` 的 `StopInstance(id)` 走 `running_pid(id)`（M304 的按实例
//!    启动表）。对 B 的会话 → 实例 → pid 必须一路落到 B，A 收尾不许改变这个目标。
//!
//! 不在单测里真的 `kill` 进程：`running_pid` 就是 `dispatch` 那一行分支的全部输入，这里钉
//! 的是「它解析到谁」。

use crate::dto::{CoreEvent, LiveLogBatch, LogLevel, LogLine};
use crate::state::AppState;

use super::env::HostEnv;
use super::logs::Tail;
use super::logs_open_fixture::{drain_into, drain_once, fixture};
use super::{CoreHost, HostTask, LiveLaunch};

/// 一场正在跑、但**不在会话索引里**的会话：事件流已在盘上。
fn running_file(env: &HostEnv, id: &str, texts: &[&str]) {
    let file = env.sessions_root().join(format!("game/{id}.jsonl"));
    std::fs::create_dir_all(file.parent().expect("父目录")).expect("建会话目录");
    let body: String = texts
        .iter()
        .map(|text| format!("{{\"kind\":\"stdout\",\"payload\":{{\"line\":\"{text}\"}}}}\n"))
        .collect();
    std::fs::write(&file, body).expect("写事件流");
}

fn launch(host: &mut CoreHost, instance: &str, session: &str, pid: u32) {
    host.launches.push(LiveLaunch {
        instance: instance.to_string(),
        session: session.to_string(),
        pid,
    });
}

fn texts(state: &AppState) -> Vec<String> {
    state
        .log_lines
        .iter()
        .map(|line| line.text.clone())
        .collect()
}

/// **判据①**：两场并跑时各自 `OpenLogSession` 拿到的正文不串台（交叉 = 0）。
///
/// 抓得住：`open_session` 只认尾随器挂着的那一场（并跑的第二场走索引 ⇒ 不在索引 ⇒ 空正文），
/// 或者 reducer 用单槽 `live_session`（渲染层的事件序列把 B 的行接进 A 的正文）。
/// 抓不住：真进程同时写两个 JSONL 的时序（这里的事件流是静态夹具）。
#[test]
fn each_running_session_opens_its_own_body() {
    let (env, _root) = fixture("m644-slots", &[]);
    running_file(&env, "s-a", &["[20:01] A one"]);
    running_file(&env, "s-b", &["[21:01] B one"]);
    let mut host = CoreHost::headless(env);
    launch(&mut host, "ia", "s-a", 111);
    launch(&mut host, "ib", "s-b", 222);
    let mut state = AppState::new();

    host.open_session("s-a");
    let events = drain_into(&mut host, &mut state);
    assert!(
        matches!(events.first(), Some(CoreEvent::LogSessionOpened(id)) if id == "s-a"),
        "身份要先发：{events:?}"
    );
    assert_eq!(texts(&state), ["[20:01] A one"]);
    assert_eq!(state.selected_session.as_deref(), Some("s-a"));
    assert_eq!(
        state.live_session.as_deref(),
        Some("s-a"),
        "打开一场在跑的会话必须把它认成实时（否则下一拍就被当成历史顶掉）"
    );
    assert!(host.tail.contains("s-a"), "打开 A 后 A 的游标在（M672）");

    host.open_session("s-b");
    drain_into(&mut host, &mut state);
    assert_eq!(texts(&state), ["[21:01] B one"], "B 的页不许带 A 的行");
    assert_eq!(state.selected_session.as_deref(), Some("s-b"));
    assert_eq!(state.live_session.as_deref(), Some("s-b"));
    assert!(
        host.tail.contains("s-b") && host.tail.contains("s-a"),
        "两场都有自己的游标（M672）"
    );

    // 页面在 B：A（仍在跑）的迟到批次不许进来。
    state.apply_core(CoreEvent::LogAppended(LiveLogBatch {
        session: "s-a".to_string(),
        lines: vec![LogLine {
            text: "[20:02] A late".to_string(),
            level: LogLevel::Info,
        }],
        running: true,
    }));
    assert_eq!(texts(&state), ["[21:01] B one"], "交叉必须为 0");
    assert_eq!(state.selected_session.as_deref(), Some("s-b"));

    // 再点回 A：整份重读它自己的盘，B 的行一个不许带。
    host.open_session("s-a");
    drain_into(&mut host, &mut state);
    assert_eq!(texts(&state), ["[20:01] A one"]);
    assert!(
        texts(&state).iter().all(|text| !text.contains('B')),
        "切回 A 之后正文仍是 A 的：{:?}",
        texts(&state)
    );
    assert!(host.tail.contains("s-a"), "打开 A 后 A 的游标在（M672）");
}

/// **P1（M672 r1）**：页面跟 B、B 有未读行、A 收尾 ⇒ B 的未读行仍在正文且只出现一次。
///
/// 抓得住：host 在 `LaunchEnd` 里无条件 `reread` 兄弟场（B 的 offset 被推到 EOF，页面又不收
/// 交接 ⇒ 下一拍无批次，B mid 永久丢失）。
#[test]
fn a_brother_session_end_does_not_swallow_the_pages_unread_line() {
    use crate::dto::LaunchFinished;
    use crate::dto::LogOutcome;

    let (env, _root) = fixture("m672-r1-brother", &[]);
    running_file(&env, "s-a", &["[20:01] A one"]);
    running_file(&env, "s-b", &["[21:01] B one"]);
    let mut host = CoreHost::headless(env);
    let mut state = AppState::new();
    for (instance, session, pid) in [("ia", "s-a", 1), ("ib", "s-b", 2)] {
        host.handle(HostTask::LaunchStarted {
            id: instance.to_string(),
            session_id: session.to_string(),
            pid,
        });
        drain_once(&mut host, &mut state);
    }
    host.poll_tail();
    drain_once(&mut host, &mut state);
    assert_eq!(texts(&state), ["[21:01] B one"], "夹具前提：页面在 B");

    // B 在上一拍之后写了一行，还没被 poll 读到。
    running_file(&host.env, "s-b", &["[21:01] B one", "[21:02] B mid"]);
    host.handle(HostTask::LaunchEnd(Box::new(LaunchFinished {
        id: "ia".to_string(),
        session: "s-a".to_string(),
        outcome: LogOutcome::Ok,
        exit_code: Some(0),
        uptime_ms: 1_000,
        failure: None,
        killed: false,
        terminated_externally: false,
    })));
    drain_once(&mut host, &mut state);
    assert_eq!(texts(&state), ["[21:01] B one"], "A 收尾不许动 B 的正文");
    assert_eq!(state.take_log_handoff(), None, "页面看的是 B，不登记交接");

    host.poll_tail();
    drain_once(&mut host, &mut state);
    assert_eq!(
        texts(&state),
        ["[21:01] B one", "[21:02] B mid"],
        "B 的未读行必须仍在正文且只出现一次"
    );
    assert_eq!(
        texts(&state)
            .iter()
            .filter(|line| line.as_str() == "[21:02] B mid")
            .count(),
        1,
        "B mid 只能出现一次"
    );
}
///
/// `dispatch.rs` 的 `StopInstance(id)` 唯一动作是 `running_pid(id)` + `launch::stop(pid)`；
/// 这里钉住前半段（后半段真的杀进程，不在单测里做）：
///
/// - 页面当前那一场（`s-b`）→ 启动表里它的实例 `ib` → `running_pid("ib") == 222`；
/// - A 收尾（从启动表移除）之后 B 的目标仍是 222，A 变成 `None`。
///
/// 抓得住：把 `running_pid` 退回「最后一场 / 唯一在跑的那一场」单槽（B 会拿到 A 的 111，或
/// A 收尾后 B 变成 `None`）。
/// 抓不住：`kill_tree` 真的发给了哪个 pid（那是 core 的进程测试）。
#[test]
fn stopping_b_resolves_the_pid_of_b_not_a() {
    let (env, _root) = fixture("m644-stop", &[]);
    let mut host = CoreHost::headless(env);
    launch(&mut host, "ia", "s-a", 111);
    launch(&mut host, "ib", "s-b", 222);

    let owner = host
        .launches
        .iter()
        .find(|live| live.session == "s-b")
        .expect("B 在启动表里");
    assert_eq!(owner.instance, "ib");
    assert_eq!(
        host.running_pid(&owner.instance),
        Some(222),
        "页面那一场是 B ⇒ 停止目标只能是 B 的 pid"
    );
    assert_eq!(host.running_pid("ia"), Some(111));
    assert_ne!(
        host.running_pid("ib"),
        host.running_pid("ia"),
        "两实例的停止目标不许共用一个槽"
    );

    // A 收尾之后 B 仍是 B（旧单槽实现会让「最后一场」决定停止目标）。
    host.launches.retain(|live| live.instance != "ia");
    let owner = host
        .launches
        .iter()
        .find(|live| live.session == "s-b")
        .expect("B 还在跑");
    assert_eq!(
        host.running_pid(&owner.instance),
        Some(222),
        "A 收尾不许动 B 的停止目标"
    );
    assert_eq!(host.running_pid("ia"), None);
}

/// 截断 / 重建（`len < offset`）：偏移重置为 0 并继续读，不许静默卡死。
///
/// 抓得住：`read_new` 里把 `len <= offset` 当成「没有新增」直接返回 ⇒ 重建后的行永远读不到。
#[test]
fn a_truncated_event_file_resets_the_offset_and_keeps_reading() {
    let dir = std::env::temp_dir().join(format!("ull-host-tail-trunc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("目录");
    let path = dir.join("s.jsonl");
    std::fs::write(
        &path,
        "{\"kind\":\"stdout\",\"payload\":{\"line\":\"one\"}}\n\
         {\"kind\":\"stdout\",\"payload\":{\"line\":\"two\"}}\n",
    )
    .expect("写");
    let mut tail = Tail::default();
    tail.attach("s", path.clone());
    assert_eq!(tail.poll_one("s").expect("首拍").1.len(), 2);
    let before = tail.offset_of("s").expect("有游标");

    // 重建：文件比旧 offset 短（len < offset）。
    let rebuilt = "{\"kind\":\"stdout\",\"payload\":{\"line\":\"reset\"}}\n";
    std::fs::write(&path, rebuilt).expect("截断重建");
    assert!(u64::try_from(rebuilt.len()).expect("长度") < before);
    let (_, lines) = tail.poll_one("s").expect("截断后必须重新读到");
    assert_eq!(lines[0].text, "reset");
    assert_eq!(
        tail.offset_of("s"),
        Some(u64::try_from(rebuilt.len()).expect("长度"))
    );
    assert!(tail.poll_one("s").is_none(), "重读之后回到正常增量");
    std::fs::remove_dir_all(&dir).ok();
}
