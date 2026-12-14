//! 多实例并跑的槽位用例（M644）。
//!
//! 与 `log_view_tests.rs` 同一套事件序列（`AppState::apply_core` 是唯一入口），但钉的是
//! **两场同时**在跑时的归属：
//!
//! 1. 各自打开自己的页 ⇒ 正文只属于自己，交叉为 0；
//! 2. 一场收尾不释放另一场的挡位 / 不让另一场的行进来；
//! 3. 停 B 不许把正在看 A 的页面顶掉（页面侧「停止归属」的状态半边）。
//!
//! 键是**会话 id**（同一实例第二次启动 = 另一场），所以下面两场用两个不同的 id。

use crate::dto::{CoreEvent, LaunchFinished, LiveLogBatch, LogLevel, LogLine, LogOutcome};
use crate::state::AppState;

/// 并跑的第一场。
const A: &str = "s-1101-2201";
/// 并跑的第二场。
const B: &str = "s-1101-2202";
/// 历史视图第一场。
const H1: &str = "s-1101-1801";
/// 历史视图第二场。
const H2: &str = "s-1101-1802";

fn line(text: &str) -> LogLine {
    LogLine {
        text: text.to_string(),
        level: LogLevel::Info,
    }
}

fn batch(session: &str, texts: &[&str], running: bool) -> CoreEvent {
    CoreEvent::LogAppended(LiveLogBatch {
        session: session.to_string(),
        lines: texts.iter().map(|text| line(text)).collect(),
        running,
    })
}

/// 历史路径的两条事件（`host::open_session` 的发出顺序）。
fn open(state: &mut AppState, id: &str, body: &[&str]) {
    state.apply_core(CoreEvent::LogSessionOpened(id.to_string()));
    state.apply_core(CoreEvent::LogLinesChanged(
        body.iter().map(|text| line(text)).collect(),
    ));
}

fn finished(session: &str) -> CoreEvent {
    CoreEvent::LaunchFinished(LaunchFinished {
        killed: false,
        terminated_externally: false,
        id: "dev".to_string(),
        session: session.to_string(),
        outcome: LogOutcome::Ok,
        exit_code: Some(0),
        uptime_ms: 5_000,
        failure: None,
    })
}

fn texts(state: &AppState) -> Vec<String> {
    state
        .log_lines
        .iter()
        .map(|line| line.text.clone())
        .collect()
}

/// 两场都在跑。
fn both_running() -> AppState {
    let mut state = AppState::new();
    state.apply_core(batch(A, &["[20:01] A one"], true));
    state.apply_core(batch(B, &["[21:01] B one"], true));
    assert_eq!(
        state.live_session.as_deref(),
        Some(B),
        "夹具前提：页面最后落在 B"
    );
    state
}

/// **判据①**：两场并跑时各自打开自己的页，正文只属于自己；另一场的后续行不许进来。
///
/// 抓得住：`state/live.rs` 把「另一场已在跑」当成「换了一场在跑」——清行 + 顶页，或
/// `state/log_view.rs` 把在跑集合退回单槽（只有 `live_session`）——打开 A 时会把 B 当成
/// 历史会话，B 的下一拍就把 A 的正文顶掉。
/// 抓不住：host 真的同时尾随两场（那由 `host/logs_slots_tests.rs` 钉）。
#[test]
fn two_live_sessions_keep_their_own_body() {
    let mut state = both_running();

    // 用户点开 A 那一场（host 整份重读回来）
    open(&mut state, A, &["[20:01] A one"]);
    state.apply_core(batch(B, &["[21:02] B late"], true));
    state.apply_core(batch(A, &["[20:02] A two"], true));
    assert_eq!(
        texts(&state),
        ["[20:01] A one", "[20:02] A two"],
        "看 A 的页时，B 的行一行都不许进来；A 自己的新行照常追加"
    );
    assert_eq!(state.selected_session.as_deref(), Some(A));
    assert_eq!(state.live_session.as_deref(), Some(A));

    // 用户点开 B 那一场
    open(&mut state, B, &["[21:01] B one", "[21:02] B late"]);
    state.apply_core(batch(A, &["[20:03] A three"], true));
    assert_eq!(
        texts(&state),
        ["[21:01] B one", "[21:02] B late"],
        "看 B 的页时，A 的行一行都不许进来"
    );
    assert!(
        texts(&state).iter().all(|text| !text.contains('A')),
        "交叉必须为 0：{:?}",
        texts(&state)
    );
    assert_eq!(state.selected_session.as_deref(), Some(B));
}

/// **判据②**：一场还活着时关另一场（收尾）不释放前一槽；两场都被历史正文挡住。
///
/// 抓得住：`LogView::held` 退回单槽（关掉的恰好是后进挡位的那一场 ⇒ 前一场的挡位跟着消失），
/// 或 `finish_log_session` 收尾时清掉全部挡位（M459 的尾巴行又会漏进历史正文）。
/// 抓不住：页面画不画「回到实时」（那是 `app-iced` 的用例）。
#[test]
fn closing_one_live_session_keeps_the_other_slot_blocked() {
    let mut state = both_running();
    open(&mut state, A, &["[20:01] A one"]);
    open(&mut state, H1, &["[18:01] history one"]);
    assert!(state.log_view.in_history(), "夹具前提：进了历史视图");
    assert_eq!(
        state.log_view.held(),
        Some(A),
        "挡位的第一场是进历史时正在看的那一场"
    );
    assert!(
        state.log_view.holds(A) && state.log_view.holds(B),
        "两场在跑的都必须被挡住"
    );

    // B 收尾：A 仍在跑 ⇒ A 的挡位不许被释放（第②条）。
    state.apply_core(finished(B));
    assert!(state.log_view.holds(A), "关 B 不许释放 A 的挡位");
    assert_eq!(
        state.log_view.live_return(),
        Some(A),
        "回实时的落点仍指向仍在跑的 A"
    );
    state.apply_core(batch(A, &["[20:02] A late"], true));
    state.apply_core(batch(B, &["[21:02] B tail"], false));
    assert_eq!(
        texts(&state),
        ["[18:01] history one"],
        "A 的行与 B 的尾巴行都不许进历史正文"
    );

    // 换另一场历史：A 的挡位照旧（切历史不清挡位）。
    open(&mut state, H2, &["[18:02] history two"]);
    assert!(state.log_view.holds(A), "切到另一场历史不许释放在跑的 A");
    state.apply_core(batch(A, &["[20:03] A late again"], true));
    assert_eq!(texts(&state), ["[18:02] history two"]);

    // A 也收尾：行还要继续挡（尾巴行），但「回到实时」的入口必须落下。
    state.apply_core(finished(A));
    assert_eq!(state.log_view.live_return(), None);
    assert!(
        state.log_view.holds(A),
        "收尾之后挡位仍留着（尾巴行判据，M462）"
    );
    state.apply_core(batch(A, &["[20:04] A tail"], false));
    assert_eq!(texts(&state), ["[18:02] history two"]);
}

/// **产品裁决③（M672 r1）**：实时看 B、B 收尾、A 仍在跑 ⇒ 只**登记**最近启动的 A；
/// 由 app 取走并派发 `OpenLogSession(A)`，正文才换成 A（整份，一次）。
///
/// 抓得住：presenter 自己切场（应由 app 发起）；或目标不是最近启动的那场。
#[test]
fn a_finishing_live_session_registers_the_most_recent_run_for_the_page() {
    let mut state = both_running();
    assert_eq!(state.live_session.as_deref(), Some(B), "夹具前提：页面在 B");

    state.apply_core(finished(B));
    assert_eq!(
        texts(&state),
        ["[21:01] B one"],
        "登记阶段不动正文（切场由 app 派发）"
    );
    assert_eq!(
        state.take_log_handoff().as_deref(),
        Some(A),
        "目标必须是最近启动的仍在跑场"
    );
    assert_eq!(state.take_log_handoff(), None, "取走语义：只交接一次");

    // app 派发的 `OpenLogSession(A)` 走 host 的运行中路径（身份 + 整份正文）。
    state.apply_core(CoreEvent::LogSessionOpened(A.to_string()));
    state.apply_core(batch(A, &["[20:01] A one"], true));
    assert_eq!(
        texts(&state),
        ["[20:01] A one"],
        "交接之后 A 的正文恰好一次"
    );
    assert_eq!(state.live_session.as_deref(), Some(A));
}

/// **产品裁决③（M672 r1）**：看历史时当前实时场收尾 ⇒ **不登记**、不切。
#[test]
fn a_finishing_live_session_does_not_register_while_history_is_shown() {
    let mut state = both_running();
    open(&mut state, A, &["[20:01] A one"]);
    open(&mut state, H1, &["[18:01] history one"]);

    state.apply_core(finished(B));

    assert!(state.log_view.in_history(), "仍在历史视图");
    assert_eq!(state.selected_session.as_deref(), Some(H1));
    assert_eq!(texts(&state), ["[18:01] history one"]);
    assert_eq!(state.take_log_handoff(), None, "看历史不登记交接");
    assert!(
        state.log_view.live_return().is_some_and(|id| id == A),
        "仍在跑的 A 才是「回到实时」的落点"
    );
}

/// **P1（M672 r1）**：页面在看 B、A 收尾 ⇒ 不登记 B（B 的未读行必须留给下一拍）。
#[test]
fn a_brother_session_ending_does_not_register_a_handoff_for_the_page() {
    let mut state = both_running();

    state.apply_core(finished(A));

    assert_eq!(state.take_log_handoff(), None, "页面看的是 B，不许登记交接");
    assert_eq!(state.live_session.as_deref(), Some(B), "页面仍是 B");
    assert_eq!(texts(&state), ["[21:01] B one"]);
}

/// **塔台要求③（M672 r1）**：交接目标在 dispatch 前结束 ⇒ pending 清掉、正文不动。
#[test]
fn a_handoff_target_that_ends_before_dispatch_is_dropped() {
    let mut state = both_running();
    state.apply_core(finished(B));
    assert_eq!(state.log_view.handoff_target(), Some(A));

    // 目标 A 在 app 派发之前也结束：清掉过期目标，正文仍是 B 的。
    state.apply_core(finished(A));
    assert_eq!(
        state.log_view.handoff_target(),
        None,
        "clear_handoff_if 必须单独把过期目标清掉（不能只靠 take 的 is_live 预检）"
    );
    assert_eq!(state.take_log_handoff(), None, "过期目标必须被清掉");
    assert_eq!(texts(&state), ["[21:01] B one"], "正文不动");
}

/// **P2-1（M672 r1）**：进入历史视图时清掉过期的交接目标，迟到的目标不许把正文拽走。
#[test]
fn entering_history_drops_a_pending_handoff() {
    let mut state = both_running();
    state.apply_core(finished(B));
    assert_eq!(
        state.log_view.handoff_target(),
        Some(A),
        "夹具前提：已登记 A"
    );

    open(&mut state, H1, &["[18:01] history one"]);

    assert!(state.log_view.in_history());
    assert_eq!(
        state.log_view.handoff_target(),
        None,
        "enter 必须清掉过期目标"
    );
    assert_eq!(state.take_log_handoff(), None);
    assert_eq!(texts(&state), ["[18:01] history one"]);
}

/// **产品裁决④（M672）**：「回到实时」多场可选时回**最近启动**的仍在跑场。
#[test]
fn back_to_live_returns_the_most_recently_started_run() {
    let mut state = both_running();
    open(&mut state, A, &["[20:01] A one"]);
    open(&mut state, H1, &["[18:01] history one"]);
    assert!(state.log_view.in_history(), "夹具前提");
    assert_eq!(
        state.log_view.live_return(),
        Some(B),
        "最近启动的 B 排在 A 之后，回实时必须选 B"
    );
}
///
/// 抓得住：`finish_log_session` 无条件 `live_session = None` + `selected_session = B`——
/// 页头变成 B、正文还是 A（「点停止停错」的页面表现）。
/// 抓不住：host 真的把信号发给哪个 pid（`host/logs_slots_tests.rs` 钉 `running_pid`，
/// 真杀进程不在单测里做）。
#[test]
fn stopping_b_does_not_take_over_the_page_of_a() {
    let mut state = both_running();
    open(&mut state, A, &["[20:01] A one"]);

    state.apply_core(finished(B));

    assert_eq!(
        state.selected_session.as_deref(),
        Some(A),
        "B 收尾不许把页头从 A 上抢走"
    );
    assert_eq!(state.live_session.as_deref(), Some(A), "A 的实时身份仍在");
    assert_eq!(texts(&state), ["[20:01] A one"], "正文仍是 A 的");
    assert!(!state.log_view.is_live(B), "B 已从在跑集合退场");
    assert!(state.log_view.is_live(A), "A 仍在跑");

    state.apply_core(batch(A, &["[20:02] A two"], true));
    assert_eq!(texts(&state), ["[20:01] A one", "[20:02] A two"]);

    // B 收尾之后迟到的尾巴行（`running=false`）同样不许落进 A 的正文。
    state.apply_core(batch(B, &["[21:02] B tail"], false));
    assert_eq!(
        texts(&state),
        ["[20:01] A one", "[20:02] A two"],
        "别的会话的尾巴行也不许抢正文"
    );
    assert_eq!(state.selected_session.as_deref(), Some(A));
}
