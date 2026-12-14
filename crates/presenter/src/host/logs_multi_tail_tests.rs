//! M672：逐会话游标 + 运行中选择器的 host 侧守门（真 seam，不拉 GUI）。
//!
//! 覆盖任务书六条判据 + 塔台补充的 C2 收尾语义：两场各自 offset/条数、半行不阻塞别场、
//! `LaunchEnd` 前 drain 最后一拍且不重复、切回运行中场不重行、删文件只丢自己的游标、
//! 收尾后 `LogSession.running=false` 且 M671 的外部强杀语义不回退。

use std::io::Write;

use super::super::env::HostEnv;
use super::super::logs_open_fixture::{drain_into, drain_once, fixture_lines};
use super::super::{CoreHost, HostTask};
use crate::dto::{AppEvent, Backend, CoreEvent, LaunchFinished, LogOutcome, LogSession, SessionId};
use crate::state::AppState;

/// 一场正在跑的会话：事件流已在盘上（索引里没有它）。
fn running_file(env: &HostEnv, id: &str, texts: &[&str]) {
    let file = env.sessions_root().join(format!("game/{id}.jsonl"));
    std::fs::create_dir_all(file.parent().expect("父目录")).expect("建会话目录");
    let body: String = texts.iter().map(|text| event_line(text)).collect();
    std::fs::write(&file, body).expect("写事件流");
}

/// 往已有事件流追加若干完整行。
fn append_lines(env: &HostEnv, id: &str, texts: &[&str]) {
    let file = env.sessions_root().join(format!("game/{id}.jsonl"));
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(file)
        .expect("打开事件流");
    for text in texts {
        file.write_all(event_line(text).as_bytes()).expect("追加行");
    }
}

/// 往事件流追加**半行**（一条 JSON 还没写完；下一拍不能被当成完整行）。
fn append_half_line(env: &HostEnv, id: &str, text: &str) {
    let file = env.sessions_root().join(format!("game/{id}.jsonl"));
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(file)
        .expect("打开事件流");
    let prefix = format!("{{\"kind\":\"stdout\",\"payload\":{{\"line\":\"{text}");
    file.write_all(prefix.as_bytes()).expect("追加半行");
}

fn event_line(text: &str) -> String {
    format!(
        "{}\n",
        serde_json::json!({"kind": "stdout", "payload": {"line": text}})
    )
}

fn start(host: &mut CoreHost, instance: &str, session: &str, pid: u32) {
    host.handle(HostTask::LaunchStarted {
        id: instance.to_string(),
        session_id: session.to_string(),
        pid,
    });
}

fn end(host: &mut CoreHost, session: &str) {
    host.handle(HostTask::LaunchEnd(Box::new(LaunchFinished {
        id: "dev".to_string(),
        session: session.to_string(),
        outcome: LogOutcome::Ok,
        exit_code: Some(0),
        uptime_ms: 1_000,
        failure: None,
        killed: false,
        terminated_externally: false,
    })));
}

/// 抽干 host 事件并返回 core 部分（不落 state）。
fn events(host: &mut CoreHost) -> Vec<CoreEvent> {
    host.drain_events()
        .into_iter()
        .filter_map(|event| match event {
            AppEvent::Core(core) => Some(core),
            _ => None,
        })
        .collect()
}

/// `LogAppended` 的投影：`(会话, 文本, running)`。
fn appended(events: &[CoreEvent]) -> Vec<(SessionId, Vec<String>, bool)> {
    events
        .iter()
        .filter_map(|event| match event {
            CoreEvent::LogAppended(batch) => Some((
                batch.session.clone(),
                batch.lines.iter().map(|line| line.text.clone()).collect(),
                batch.running,
            )),
            _ => None,
        })
        .collect()
}

fn body(state: &AppState) -> Vec<String> {
    state
        .log_lines
        .iter()
        .map(|line| line.text.clone())
        .collect()
}

fn file_len(env: &HostEnv, id: &str) -> u64 {
    std::fs::metadata(env.sessions_root().join(format!("game/{id}.jsonl")))
        .expect("事件流存在")
        .len()
}

/// 判据①：两场各追加 1 行 ⇒ 2 条批次、不串、offset 各自推进。
#[test]
fn two_sessions_each_append_one_line_with_independent_offsets() {
    let (env, _root) = fixture_lines("m672-two", &[]);
    running_file(&env, "s-a", &["A one"]);
    running_file(&env, "s-b", &["B one"]);
    let mut host = CoreHost::headless(env);
    start(&mut host, "ia", "s-a", 1);
    start(&mut host, "ib", "s-b", 2);
    let _ = events(&mut host);

    host.poll_tail();
    let batches = appended(&events(&mut host));
    assert_eq!(batches.len(), 2, "两场都必须出批次：{batches:?}");
    let a = batches
        .iter()
        .find(|batch| batch.0 == "s-a")
        .expect("A 批次");
    let b = batches
        .iter()
        .find(|batch| batch.0 == "s-b")
        .expect("B 批次");
    assert_eq!(a.1, ["A one"]);
    assert_eq!(b.1, ["B one"]);
    assert!(
        !a.1.iter().any(|line| line.contains('B')),
        "A 不许串进 B：{a:?}"
    );
    assert!(
        !b.1.iter().any(|line| line.contains('A')),
        "B 不许串进 A：{b:?}"
    );
    assert_eq!(host.tail.offset_of("s-a"), Some(file_len(&host.env, "s-a")));
    assert_eq!(host.tail.offset_of("s-b"), Some(file_len(&host.env, "s-b")));
}

/// 判据②：A 再 2 行、B 1 行 ⇒ 各自条数正确（offset 不互踩）。
#[test]
fn each_session_keeps_its_own_line_count() {
    let (env, _root) = fixture_lines("m672-count", &[]);
    running_file(&env, "s-a", &["A one"]);
    running_file(&env, "s-b", &["B one"]);
    let mut host = CoreHost::headless(env);
    start(&mut host, "ia", "s-a", 1);
    start(&mut host, "ib", "s-b", 2);
    let _ = events(&mut host);
    host.poll_tail();
    let _ = events(&mut host);

    append_lines(&host.env, "s-a", &["A two", "A three"]);
    append_lines(&host.env, "s-b", &["B two"]);
    host.poll_tail();
    let batches = appended(&events(&mut host));
    let a = batches
        .iter()
        .find(|batch| batch.0 == "s-a")
        .expect("A 批次");
    let b = batches
        .iter()
        .find(|batch| batch.0 == "s-b")
        .expect("B 批次");
    assert_eq!(a.1, ["A two", "A three"]);
    assert_eq!(b.1, ["B two"]);
    assert_eq!(host.tail.offset_of("s-a"), Some(file_len(&host.env, "s-a")));
    assert_eq!(host.tail.offset_of("s-b"), Some(file_len(&host.env, "s-b")));
}

/// 判据③：A 写半行 ⇒ A 无批次、B 不受影响；补全后 A 恰 1 行。
#[test]
fn a_half_line_waits_and_does_not_block_the_other_session() {
    let (env, _root) = fixture_lines("m672-half", &[]);
    running_file(&env, "s-a", &["A one"]);
    running_file(&env, "s-b", &["B one"]);
    let mut host = CoreHost::headless(env);
    start(&mut host, "ia", "s-a", 1);
    start(&mut host, "ib", "s-b", 2);
    let _ = events(&mut host);
    host.poll_tail();
    let _ = events(&mut host);
    let offset_a = host.tail.offset_of("s-a").expect("A 有游标");

    append_half_line(&host.env, "s-a", "A half");
    append_lines(&host.env, "s-b", &["B two"]);
    host.poll_tail();
    let batches = appended(&events(&mut host));
    assert!(
        batches.iter().all(|batch| batch.0 != "s-a"),
        "半行不能产出批次：{batches:?}"
    );
    assert_eq!(
        batches
            .iter()
            .find(|batch| batch.0 == "s-b")
            .expect("B 批次")
            .1,
        ["B two"],
        "A 的半行不影响 B"
    );
    assert_eq!(
        host.tail.offset_of("s-a"),
        Some(offset_a),
        "半行不推进 offset"
    );

    // 补的是半截 JSON 的尾巴（不是一条新 JSON 对象）。
    let file = host.env.sessions_root().join("game/s-a.jsonl");
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(file)
        .expect("打开事件流");
    file.write_all(b" continued\"}}\n").expect("补全半行");
    host.poll_tail();
    let batches = appended(&events(&mut host));
    let a = batches
        .iter()
        .find(|batch| batch.0 == "s-a")
        .expect("补全后出批次");
    assert_eq!(a.1, ["A half continued"], "补全后恰好 1 行");
}

/// 判据④：`LaunchEnd(A)` 前追加一行 ⇒ A 的 `running=false` 批次含最后一行且不重复；之后 B 仍出批次。
#[test]
fn launch_end_drains_the_last_line_once_before_detaching() {
    let (env, _root) = fixture_lines("m672-drain", &[]);
    running_file(&env, "s-a", &["A one"]);
    running_file(&env, "s-b", &["B one"]);
    let mut host = CoreHost::headless(env);
    start(&mut host, "ia", "s-a", 1);
    start(&mut host, "ib", "s-b", 2);
    let _ = events(&mut host);
    host.poll_tail();
    let _ = events(&mut host);

    append_lines(&host.env, "s-a", &["A last"]);
    end(&mut host, "s-a");
    let batches = appended(&events(&mut host));
    let a: Vec<&(SessionId, Vec<String>, bool)> =
        batches.iter().filter(|batch| batch.0 == "s-a").collect();
    assert_eq!(a.len(), 1, "A 收尾只该出一条批次：{batches:?}");
    assert_eq!(a[0].1, ["A last"], "最后一行必须进正文且不重复");
    assert!(!a[0].2, "收尾批次 running=false");
    assert!(!host.tail.contains("s-a"), "收尾后 A 的游标必须被拆掉");

    append_lines(&host.env, "s-b", &["B two"]);
    host.poll_tail();
    let batches = appended(&events(&mut host));
    assert_eq!(
        batches
            .iter()
            .find(|batch| batch.0 == "s-b")
            .expect("B 仍出批次")
            .1,
        ["B two"],
        "关 A 不许影响 B 的尾随"
    );
}

/// 判据⑤：页面在 B 时打开仍在跑的 A ⇒ 正文 == A 全文且每行一次；下一拍只追加新行。
#[test]
fn opening_a_running_session_rereads_it_once_then_appends() {
    let (env, _root) = fixture_lines("m672-page", &[]);
    running_file(&env, "s-a", &["A one", "A two"]);
    running_file(&env, "s-b", &["B one"]);
    let mut host = CoreHost::headless(env);
    let mut state = AppState::new();
    start(&mut host, "ia", "s-a", 1);
    start(&mut host, "ib", "s-b", 2);
    drain_once(&mut host, &mut state);
    host.poll_tail();
    drain_once(&mut host, &mut state);
    assert_eq!(body(&state), ["B one"], "夹具前提：页面在 B");

    host.open_session("s-a");
    let events = drain_into(&mut host, &mut state);
    assert!(
        matches!(events.first(), Some(CoreEvent::LogSessionOpened(id)) if id == "s-a"),
        "身份先发：{events:?}"
    );
    assert_eq!(body(&state), ["A one", "A two"], "正文 == A 全文，每行一次");
    assert_eq!(state.selected_session.as_deref(), Some("s-a"));

    append_lines(&host.env, "s-a", &["A three"]);
    host.poll_tail();
    drain_into(&mut host, &mut state);
    assert_eq!(
        body(&state),
        ["A one", "A two", "A three"],
        "下一拍只追加新行，不重读旧行"
    );
}

/// 判据⑥：删除 A 的日志文件 ⇒ 不 panic、A 游标被丢、B 继续。
#[test]
fn a_vanished_log_file_drops_only_its_cursor() {
    let (env, _root) = fixture_lines("m672-gone", &[]);
    running_file(&env, "s-a", &["A one"]);
    running_file(&env, "s-b", &["B one"]);
    let mut host = CoreHost::headless(env);
    start(&mut host, "ia", "s-a", 1);
    start(&mut host, "ib", "s-b", 2);
    let _ = events(&mut host);
    host.poll_tail();
    let _ = events(&mut host);

    std::fs::remove_file(host.env.sessions_root().join("game/s-a.jsonl")).expect("删除 A 的日志");
    for _ in 0..3 {
        host.poll_tail();
    }
    let _ = events(&mut host);
    assert!(!host.tail.contains("s-a"), "连续打不开必须丢 A 的游标");
    assert!(host.tail.contains("s-b"), "B 的游标不受影响");

    append_lines(&host.env, "s-b", &["B two"]);
    host.poll_tail();
    let batches = appended(&events(&mut host));
    assert_eq!(
        batches
            .iter()
            .find(|batch| batch.0 == "s-b")
            .expect("B 仍出批次")
            .1,
        ["B two"]
    );
}

/// C2（塔台补充）：A 收尾后 `running=false`，且 M671 的外部强杀语义不回退。
#[test]
fn a_finished_external_kill_is_not_running_and_stays_terminated() {
    let (env, _root) = fixture_lines("m672-c2", &[]);
    running_file(&env, "s-a", &["A one"]);
    let mut host = CoreHost::headless(env);
    start(&mut host, "ia", "s-a", 1);
    let _ = events(&mut host);

    // 收尾那一刻的真实盘面：索引追加（exit_type=killed）+ 尾行 session_end.reason=exit。
    let entry = unlucky_core::launch::session_index::SessionIndexEntry {
        session_id: "s-a".to_string(),
        instance_id: "ia".to_string(),
        instance_name: "开发测试".to_string(),
        started_at: "2026-11-02T18:40:00.000Z".to_string(),
        ended_at: "2026-11-02T18:41:00.000Z".to_string(),
        duration_ms: 60_000,
        exit_code: Some(1),
        exit_type: Some("killed".to_string()),
        log_path: "game/s-a.jsonl".to_string(),
        ..Default::default()
    };
    let index = unlucky_core::launch::session_index::index_path(&host.env.sessions_root());
    unlucky_core::launch::session_index::append(&index, &entry).expect("写索引");
    let file = host.env.sessions_root().join("game/s-a.jsonl");
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(file)
        .expect("打开事件流");
    file.write_all(b"{\"kind\":\"session_end\",\"payload\":{\"reason\":\"exit\"}}\n")
        .expect("写 session_end");

    host.handle(HostTask::LaunchEnd(Box::new(LaunchFinished {
        id: "ia".to_string(),
        session: "s-a".to_string(),
        outcome: LogOutcome::Crashed,
        exit_code: Some(1),
        uptime_ms: 60_000,
        failure: None,
        killed: false,
        terminated_externally: true,
    })));
    let events = events(&mut host);
    let rows: Vec<LogSession> = events
        .iter()
        .filter_map(|event| match event {
            CoreEvent::LogSessionsChanged(rows) => Some(rows.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    let row = rows
        .iter()
        .find(|row| row.id == "s-a")
        .expect("收尾后 A 在会话列表里");
    assert!(!row.running, "收尾后 running 必须翻回 false");
    assert!(!row.stopped, "外部强杀不是用户停止");
    assert!(
        row.terminated_externally,
        "M671 的「被外部结束」不许被运行中/停止覆盖"
    );
}
