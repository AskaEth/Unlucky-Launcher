//! M605 的**判据**用例（PlanDoc/15 §5.2 / §5.5 / §5.6）：六条门槛、按钮两态、AI 关掉时
//! 崩溃页不动。提示词体积与「先问规则结论」在生产路径上的序列在 `prompt_tests.rs`（同一个
//! `#[path]` 模块树，夹具在 `tests_support.rs`）。
//!
//! ## 每条用例「抓得住什么 / 抓不住什么」
//!
//! | 用例 | 抓得住 | 抓不住 |
//! |---|---|---|
//! | `each_of_the_six_gates_is_required` | 六条里任何一条被短路成恒真 | 「门槛读的是不是正确的输入」（那由下面三条端到端用例盖） |
//! | `configured_inconclusive_crash_starts_one_turn_and_expands_the_rail` | ①③④⑤⑥ 的真路径 + 侧栏展开 | 真 provider 的网络行为（本条走脚本化 rig） |
//! | `a_conclusive_rule_does_not_start` | ④ 的反面（变异：`rule_is_conclusive` 恒 `false` ⇒ 红） | 79.5%~79.95% 那段四舍五入边界（DTO 只有百分比，见模块文档） |
//! | `setting_off_does_not_start` | ② | — |
//! | `a_busy_agent_does_not_start` | ⑤ | 「忙完之后会不会补跑」（⑥ 那条钉住不补） |
//! | `a_second_event_for_the_same_session_does_not_auto_again` | ⑥ 的去重键（变异：删掉 `crash_auto_attempted` 的查/写 ⇒ 红） | 「窗关掉再崩同场」（那是 `crash_opened`，M604 的用例管） |
//! | `the_button_two_states_only_switch_the_page_once` | ⑤ | 禁用态的像素外观（那一张是截图证据） |
//! | `unconfigured_disables_the_action` | ⑥（未配置 ⇒ 禁用 + 说明入口） | 说明句的排版 |

use unlucky_presenter::router::Route;

use crate::app::state::presenter::agent::SubmitOutcome;
use crate::app::state::presenter::transport::Script;
use crate::app::state::presenter::AgentHost;
use crate::app::Message;
use crate::shell::agent::RailState;

use super::tests_support::*;
use super::*;

/// 六条门槛**逐条**都是必要的（一条恒真就少一条判据）。
#[test]
fn each_of_the_six_gates_is_required() {
    let base = AutoGate {
        configured: true,
        setting_on: true,
        crash: true,
        inconclusive: true,
        agent_idle: true,
        not_attempted: true,
    };
    assert!(should_auto_analyze(base));
    let cases = [
        (
            "configured",
            AutoGate {
                configured: false,
                ..base
            },
        ),
        (
            "setting_on",
            AutoGate {
                setting_on: false,
                ..base
            },
        ),
        (
            "crash",
            AutoGate {
                crash: false,
                ..base
            },
        ),
        (
            "inconclusive",
            AutoGate {
                inconclusive: false,
                ..base
            },
        ),
        (
            "agent_idle",
            AutoGate {
                agent_idle: false,
                ..base
            },
        ),
        (
            "not_attempted",
            AutoGate {
                not_attempted: false,
                ..base
            },
        ),
    ];
    for (name, gate) in cases {
        assert!(!should_auto_analyze(gate), "{name} 为假时不许自动");
    }
}

/// ①：密钥为空**不算**配好（任务书原文；与「测试连接」的宽松判据刻意不同）。
#[test]
fn an_empty_key_is_not_configured() {
    let mut snapshot = configured(true);
    assert!(ai_configured(&snapshot));
    snapshot.key_chars = 0;
    assert!(!ai_configured(&snapshot), "密钥为空不许自动分析");
    snapshot.key_chars = 10;
    snapshot.model.clear();
    assert!(!ai_configured(&snapshot), "模型为空不算配好");
    snapshot.model = "m".to_string();
    snapshot.enabled = false;
    assert!(!ai_configured(&snapshot), "ai.enabled=false 不算配好");
    // OpenAI 兼容形态没有默认端点：base_url 空着就等于「没配好」（与「测试连接」同一条）。
    snapshot.enabled = true;
    snapshot.base_url.clear();
    assert!(!ai_configured(&snapshot), "空端点不许自动分析");
}

/// ①③④⑤⑥ 全真 ⇒ 自动起一轮、侧栏展开、提示词带齐事实；同一场再来事件不重复。
#[test]
fn configured_inconclusive_crash_starts_one_turn_and_expands_the_rail() {
    let mut app = app();
    app.ai_saved = configured(true);
    app.state.diagnosis = Some(diagnosis("s-1", "", 0));

    finish(&mut app, "s-1");

    assert_eq!(app.agent.rail, RailState::Expanded, "自动分析要展开侧栏");
    assert!(app.crash_analyzed.contains("s-1"), "这一场要记成已分析");
    let prompts = user_messages(&app);
    assert_eq!(prompts.len(), 1, "只许起一轮：{prompts:?}");
    let prompt = &prompts[0];
    for fact in ["session: s-1", "instance_id: i-1", "exit_code: 1"] {
        assert!(prompt.contains(fact), "提示词缺 {fact:?}：{prompt}");
    }
    assert!(prompt.len() <= MAX_PROMPT_BYTES);

    // ⑥：同一场再来一条收尾（诊断晚到等）不许再起一轮。
    finish(&mut app, "s-1");
    assert_eq!(user_messages(&app).len(), 1, "同一场不许自动第二次");
}

/// ④ 的反面：规则已有确定结论 ⇒ 不自动。
///
/// **变异**：`rule_is_conclusive` 改成恒 `false` ⇒ 本用例红（`confidence=90` 也会被自动分析）。
#[test]
fn a_conclusive_rule_does_not_start() {
    let mut app = app();
    app.ai_saved = configured(true);
    app.state.diagnosis = Some(diagnosis("s-1", "graphics.opengl_not_supported", 90));

    finish(&mut app, "s-1");

    assert!(!app.crash_analyzed.contains("s-1"), "确定结论要留给用户");
    assert_eq!(app.agent.rail, RailState::Collapsed, "不许展开侧栏");
    assert!(user_messages(&app).is_empty());
    assert!(rule_is_conclusive(
        app.state.diagnosis.as_ref().expect("诊断")
    ));
}

/// ⑤：助手正忙（上一轮还在流式）⇒ 不自动；这一场仍记为「判过」（⑥ 不会在闲下来后补跑）。
#[test]
fn a_busy_agent_does_not_start() {
    let mut app = app();
    app.agent_host = AgentHost::with_script(Script::Streaming);
    assert!(
        matches!(
            app.agent_host.submit("上一轮".to_string()),
            SubmitOutcome::Sent
        ),
        "夹具：先让助手忙起来"
    );
    assert!(app.agent_host.rail().busy);
    let before = user_messages(&app).len();

    app.ai_saved = configured(true);
    app.state.diagnosis = Some(diagnosis("s-1", "", 0));
    finish(&mut app, "s-1");

    assert_eq!(user_messages(&app).len(), before, "助手忙时不许插一轮");
    assert!(app.crash_auto_attempted.contains("s-1"));
}

/// ②：设置关掉 ⇒ 不自动（手动按钮仍可跑，见下一条）。
#[test]
fn setting_off_does_not_start() {
    let mut app = app();
    app.ai_saved = configured(false);
    app.state.diagnosis = Some(diagnosis("s-1", "", 0));
    finish(&mut app, "s-1");
    assert!(!app.crash_analyzed.contains("s-1"));
    assert!(user_messages(&app).is_empty());
}

/// ⑥ 的去重键是 `crash_auto_attempted`，**不是** `crash_opened`（那一个记的是「窗开过」）。
///
/// 造法：第一轮设置关着 ⇒ 门槛 ② 拦住、但⑥ 记下「这一场判过了」；随后把设置拨开并再判一次
/// （同一份诊断仍在）。没有 ⑥ 的话第二次六条全真、会起一轮。
///
/// **变异**：删掉 `crash_auto_attempted` 的查询 / 写入（或换成查 `crash_opened`）⇒ 本用例红。
#[test]
fn a_second_event_for_the_same_session_does_not_auto_again() {
    let mut app = app();
    app.ai_saved = configured(false);
    app.state.diagnosis = Some(diagnosis("s-1", "", 0));
    finish(&mut app, "s-1");
    assert!(app.crash_auto_attempted.contains("s-1"));
    assert!(user_messages(&app).is_empty(), "设置关着不许起回合");

    // 同一场：设置拨开之后不许补一次自动（⑥ 只给一次机会）。
    app.ai_saved.crash_auto_analyze = true;
    app.maybe_auto_analyze();
    assert!(
        user_messages(&app).is_empty(),
        "同一场已经判过 ⇒ 不许自动第二次"
    );
    assert!(
        !app.crash_opened.is_empty(),
        "夹具：`crash_opened` 是另一个集合（开窗过），不是 ⑥ 的键"
    );
}

/// ⑤ 按钮两态：未分析点一下起一轮；已分析再点**只切页**（消息条数不变）。
#[test]
fn the_button_two_states_only_switch_the_page_once() {
    let mut app = app();
    app.ai_saved = configured(true);
    // 没有诊断 ⇒ 自动判据不跑，手动路径才可判。
    finish(&mut app, "s-1");
    assert_eq!(app.crash_action_state(), ActionState::Analyze);

    let _ = app.update(Message::CrashAssistant);
    assert_eq!(
        app.crash_action_state(),
        ActionState::Open,
        "点过就是已分析"
    );
    let after_first = user_messages(&app).len();
    assert_eq!(after_first, 1);

    let route = app.state.route().clone();
    let _ = app.update(Message::CrashAssistant);
    assert_eq!(app.state.route(), &Route::Agent, "已分析 ⇒ 打开助手页");
    assert_ne!(route, Route::Agent, "夹具：点之前不在助手页");
    assert_eq!(user_messages(&app).len(), after_first, "只切页，不再起回合");
}

/// ⑥ 未配置：按钮禁用 + 说明去哪儿配；就算消息被直接塞进来也不起回合。
#[test]
fn unconfigured_disables_the_action() {
    let mut app = app();
    finish(&mut app, "s-1");
    assert_eq!(app.crash_action_state(), ActionState::Unconfigured);
    assert!(app.crash_action_bar().is_some(), "按钮恒在（只是禁用）");
    let _ = app.update(Message::CrashAssistant);
    assert!(!app.crash_analyzed.contains("s-1"));
    assert!(user_messages(&app).is_empty());
}
