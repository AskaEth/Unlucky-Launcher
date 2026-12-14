//! M587：历史会话的**后台读取**与加载态的守门。
//!
//! 走的是真 seam：真的临时数据根、真的 `CoreHost::open_session`、真的 `HostTask` 回程
//! （作业在线程里跑），状态只用 `AppState::apply_core` 落地。`drain_once` 只抽事件、**不 tick**——
//! 所以「派发之后、作业收口之前」这一拍是确定可断言的：加载态在位、上一场的正文已经作废。
//!
//! 判据与变异说明见每条用例的文档。异步的墙钟取证（`ULL_PERF_LOG` 的 `cmd OpenLogSession`）
//! 不在单测里：那是真 app + 20 万行夹具的读数，见报告。

use std::time::{Duration, Instant};

use crate::dto::{Backend, CoreEvent, LogLevel, LogLine};
use crate::state::AppState;

use super::logs_load::LogLoad;
use super::logs_open_fixture::{drain_once, fixture_lines};
use super::{CoreHost, HostTask};

/// 一行日志（测试用）。
fn line(text: &str) -> LogLine {
    LogLine {
        text: text.to_string(),
        level: LogLevel::Info,
    }
}

/// 等后台作业收口：每 5 ms 推进一拍 + 抽干事件，直到判据成立（10 s 超时）。
fn pump_until(
    host: &mut CoreHost,
    state: &mut AppState,
    label: &str,
    want: impl Fn(&AppState) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        host.tick(Duration::from_millis(33));
        drain_once(host, state);
        if want(state) {
            return;
        }
        assert!(Instant::now() < deadline, "{label}：10 s 内没等到作业收口");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// **判据②**：作业收口前是加载态、收口后行数与夹具一致（正向断言，防「永远空页」）。
///
/// 抓得住：
///
/// - 正文在派发那一拍就被清掉（上一场的行不许冒充这一场）；
/// - 加载态位真的亮着，且收口后落下；
/// - `HostTask::LogSession` 的回程真的把整份行换进模型（行数 = 夹具）。
///
/// 抓不住：真 GUI 上这 3~4 秒看起来怎样（那是出图的事，报告里划为未验）。
#[test]
fn loading_hides_the_previous_body_until_the_new_one_arrives() {
    let (env, _root) = fixture_lines(
        "async-load",
        &[
            ("s-old", vec!["old-1".to_string(), "old-2".to_string()]),
            (
                "s-new",
                vec![
                    "new-1".to_string(),
                    "new-2".to_string(),
                    "new-3".to_string(),
                    "new-4".to_string(),
                    "new-5".to_string(),
                ],
            ),
        ],
    );
    let mut host = CoreHost::headless(env);
    let mut state = AppState::new();

    // 先把旧那一场真的读出来（异步路径也要能读出正文，不是「永远空页」）。
    host.open_session("s-old");
    pump_until(&mut host, &mut state, "旧那一场", |state| {
        state.log_lines.len() == 2
    });
    assert_eq!(state.log_lines.len(), 2, "旧那一场的行没读出来");

    // 点新那一场：作业还没收口（这一拍只抽事件、不 tick）。
    host.open_session("s-new");
    let events = drain_once(&mut host, &mut state);
    assert!(
        events
            .iter()
            .any(|event| matches!(event, CoreEvent::LogSessionOpened(id) if id == "s-new")),
        "身份要先发：{events:?}"
    );
    assert!(
        matches!(events.first(), Some(CoreEvent::LogSessionOpened(_))),
        "身份必须排在最前：{events:?}"
    );
    assert!(
        events
            .iter()
            .any(|event| matches!(event, CoreEvent::LogSessionLoading(Some(id)) if id == "s-new")),
        "加载态要亮：{events:?}"
    );
    assert!(
        state.log_lines.is_empty(),
        "上一场的行不许留在这一场下面：{:?}",
        state.log_lines
    );
    assert_eq!(
        state.log_view.loading(),
        Some("s-new"),
        "作业进行中必须是加载态"
    );
    assert_eq!(
        state.selected_session.as_deref(),
        Some("s-new"),
        "页头/高亮要跟着用户点的那一场走"
    );

    pump_until(&mut host, &mut state, "新那一场", |state| {
        state.log_lines.len() == 5
    });
    assert_eq!(state.log_view.loading(), None, "收口后加载态要落下");
    assert!(
        state.log_lines.iter().any(|line| line.text == "new-5"),
        "读出来的必须是新那一场：{:?}",
        state.log_lines
    );
}

/// **判据③ + ④**：两次打开、旧请求的结果**晚到**，最终显示的必须是最后一次选的那场。
///
/// 这里刻意不赌线程先后：直接按两条请求各自的 epoch 投递回程（形状与线上 `HostTask` 逐字一致），
/// 于是「先到旧、后到新」是确定的。
///
/// 变异（④）：把 `logs_load.rs::apply_log_load` 里的
///
/// ```ignore
/// if load.epoch != self.log_epoch { return; }
/// ```
///
/// 删掉 ⇒ 旧那份结果被采纳：`dropped` 不再为空、最终正文变成 A 的行、`selected` 也停在 A ⇒
/// 下面的三条断言全红。
#[test]
fn a_late_result_from_the_previous_choice_is_dropped() {
    let (env, _root) = fixture_lines(
        "async-stale",
        &[
            ("s-a", vec!["A 的那一行".to_string()]),
            ("s-b", vec!["B 的那一行".to_string()]),
        ],
    );
    let mut host = CoreHost::headless(env);
    let mut state = AppState::new();

    host.open_session("s-a");
    let epoch_a = host.log_epoch;
    host.open_session("s-b");
    let epoch_b = host.log_epoch;
    assert!(epoch_b > epoch_a, "每次打开都要换代次");
    drain_once(&mut host, &mut state);
    assert_eq!(state.selected_session.as_deref(), Some("s-b"));

    // A 的作业迟到了：代次已不是当代 ⇒ 整份丢掉，**一条事件都不许发**。
    host.handle(HostTask::LogSession(Box::new(LogLoad {
        epoch: epoch_a,
        session: "s-a".to_string(),
        lines: vec![line("A 迟到的行")],
        diagnosis: None,
    })));
    let dropped = drain_once(&mut host, &mut state);
    assert!(
        dropped.is_empty(),
        "旧代次的回程不许发任何事件：{dropped:?}"
    );
    assert!(
        state.log_lines.is_empty(),
        "旧结果不许落地：{:?}",
        state.log_lines
    );

    // B 的作业到了（当代次）：落地。
    host.handle(HostTask::LogSession(Box::new(LogLoad {
        epoch: epoch_b,
        session: "s-b".to_string(),
        lines: vec![line("B 的那一行")],
        diagnosis: None,
    })));
    drain_once(&mut host, &mut state);
    assert_eq!(state.log_lines.len(), 1, "最后一次选的必须落地");
    assert_eq!(state.log_lines[0].text, "B 的那一行");
    assert_eq!(state.selected_session.as_deref(), Some("s-b"));
    assert_eq!(state.log_view.loading(), None);
}

/// 作废在飞的读取 ⇒ 页面不再转圈；旧作业的结果到期也落不了地（代次已被 +1）。
///
/// 调用点是「导入崩溃日志顶掉正文」（M672 起新一场启动不再挪走游标）——那种情况下继续画
/// 加载态就是「点了没反应」的形状。
#[test]
fn cancelling_a_pending_read_clears_the_loading_flag() {
    let (env, _root) = fixture_lines("async-cancel", &[("s-a", vec!["A 的行".to_string()])]);
    let mut host = CoreHost::headless(env);
    let mut state = AppState::new();

    host.open_session("s-a");
    drain_once(&mut host, &mut state);
    assert_eq!(state.log_view.loading(), Some("s-a"), "夹具前提：作业在飞");

    host.cancel_log_load();
    let events = drain_once(&mut host, &mut state);
    assert!(
        matches!(events.as_slice(), [CoreEvent::LogSessionLoading(None)]),
        "作废只发一条「收起加载态」：{events:?}"
    );
    assert_eq!(state.log_view.loading(), None);
    assert!(
        state.log_lines.is_empty(),
        "作废不是「读完了」：正文仍是空的"
    );
}
