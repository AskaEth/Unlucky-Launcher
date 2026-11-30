//! 崩溃页的**AI 分析入口**（M605 / PlanDoc/15 §5）：自动判据、按钮两态、失败提示。
//!
//! ## 这个文件为什么独立
//!
//! `app/crash_window.rs` 已经贴着 400 行硬线，而本单加的是一整条判定链：
//!
//! ```text
//! LaunchFinished（崩溃类） ──► 开崩溃窗（M604）
//!                                  │
//!                                  ├─ ① AI 已配置？ ──┐
//!                                  ├─ ② 新键为真？    │
//!                                  ├─ ③ 崩溃类？      ├─ 六条全真 ⇒ 自动起一轮
//!                                  ├─ ④ 规则没把握？  │
//!                                  ├─ ⑤ 助手空闲？    │
//!                                  └─ ⑥ 这一场没自动过┘
//! ```
//!
//! 两个子模块只为了行数：`prompt.rs` 是提示词与 32 KiB 截断，`bar.rs` 是页脚那颗按钮与
//! 可展开的失败提示。判据（本文件）不依赖它们。
//!
//! ## 规则结论从哪来（④ 号门槛）
//!
//! 崩溃窗的 `findings` 由 presenter 的 `CoreEvent::DiagnosisReady` 投影而来。**实时崩溃**的
//! 结论以前不会自动到达（`LaunchFinished` 只带结局与退出码），所以本文件在除 ④ 以外的门槛先成立时
//! 派发一次 `AppCommand::DiagnoseSession`：host 在**后台**读这一场的规则结论，回程只发
//! `DiagnosisReady`（不碰日志正文/身份）。它是「等诊断到了再判」的那条输入。
//!
//! **诊断没到之前不判**：空 findings 既可能是「规则没命中」，也可能是「还没读完」，拿它当
//! 「没有确定结论」会在 ② 号门槛上撒谎。也正因为这条读取只在「AI 已配置 + 设置开 + 空闲」
//! 时才发生，**AI 关着时崩溃页拿到的仍是 M604 那一份输出**（规则引擎自身一行没改）。
//!
//! ## 判据用 `CONCLUSIVE_CONFIDENCE`，不另发明阈值
//!
//! presenter 的 DTO 把 core 的 `f32` 置信度压成了 `u8` 百分比（`confidence_percent` 四舍五入）。
//! 这里用 `(CONCLUSIVE_CONFIDENCE * 100.0) as u8` 得到同一个门槛（`0.8 ⇒ 80`）。边界诚实：
//! `79.5%~79.95%` 会被四舍五入成 80，从而**按确定结论处理**——那一边宁可少自动一次（假阴性），
//! 也不在规则已有把握时去打扰用户。

use unlucky_core::diagnose::engine::CONCLUSIVE_CONFIDENCE;
use unlucky_i18n::catalog::{Catalog, Key};
use unlucky_presenter::dto::{AppCommand, DiagnosisReport};
use unlucky_presenter::router::Route;

use crate::pages;

use super::diag::diag;
use super::message::Message;
use super::state::presenter::agent::SubmitOutcome;
use super::state::presenter::AgentFailure;
use super::state::App;

mod bar;
mod prompt;

use prompt::build_prompt;
// 上限常量只在用例里被直接断言；生产代码通过 `build_prompt` 的返回长度间接使用它。
#[cfg(test)]
pub(super) use prompt::MAX_PROMPT_BYTES;

/// core 的「结论足够确定」门槛在百分比口径下的同值（`0.8 ⇒ 80`）。
pub(super) const CONCLUSIVE_PERCENT: u8 = (CONCLUSIVE_CONFIDENCE * 100.0) as u8;

/// 六条门槛的**纯输入**（自动判据本身是纯函数，用例直接构造它）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct AutoGate {
    /// ① `ai.enabled` 且 provider / model / **非空密钥**齐全。
    pub(super) configured: bool,
    /// ② `ai.crash_auto_analyze`。
    pub(super) setting_on: bool,
    /// ③ 结局是崩溃类（调用点只在崩溃窗里，留这一位是为了让判据自己说全）。
    pub(super) crash: bool,
    /// ④ 规则引擎没有确定结论（未命中或置信度 < [`CONCLUSIVE_PERCENT`]）。
    pub(super) inconclusive: bool,
    /// ⑤ 当前没有在跑的 agent 回合。
    pub(super) agent_idle: bool,
    /// ⑥ 这一场还没自动分析过。
    pub(super) not_attempted: bool,
}

/// 六条**全真**才自动（PlanDoc/15 §5.2）。
///
/// 抓得住：任何一条被改写 / 短路（例如把 ④ 改成恒 `true`，或把 ⑥ 的集合查反）都会让
/// `crash_analysis::tests` 里对应那一条红。
pub(super) fn should_auto_analyze(gate: AutoGate) -> bool {
    gate.configured
        && gate.setting_on
        && gate.crash
        && gate.inconclusive
        && gate.agent_idle
        && gate.not_attempted
}

/// 「AI 配好了」的判据（①）：**密钥为空不算配好**（任务书原文）。
///
/// 与「测试连接」的 `to_config()` 刻意不同：后者允许本地 llama.cpp / Ollama 不要密钥。自动分析
/// 是**无人确认**的一次网络往返，任务书要求密钥非空，这里照办；手动按钮也只受这一条约束。
pub(super) fn ai_configured(saved: &pages::settings::ai::Snapshot) -> bool {
    // 端点与「测试连接」同一条口径：空 = 用该形态的默认端点（OpenAI 兼容没有默认 ⇒ 必须填）。
    let endpoint = if saved.base_url.trim().is_empty() {
        saved.provider.default_base_url()
    } else {
        saved.base_url.trim()
    };
    saved.enabled
        && saved.provider != pages::settings::ai::ProviderId::Disabled
        && !endpoint.is_empty()
        && !saved.model.trim().is_empty()
        && saved.key_chars > 0
}

/// 规则引擎这一场有没有**确定结论**（④ 的反面）。
///
/// 没命中任何规则（`rule` 为空）也算「没有确定结论」——那正是最该交给 AI 的情形。
pub(super) fn rule_is_conclusive(report: &DiagnosisReport) -> bool {
    !report.diagnosis.rule.is_empty() && report.diagnosis.confidence >= CONCLUSIVE_PERCENT
}

/// 崩溃页分析**没能开始**的那一条（可展开；不把崩溃页变成错误页）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CrashNotice {
    /// 后端具名失败（横幅文案与助手栏同源，见 [`AgentFailure::body_key`]）。
    Failed(AgentFailure),
    /// presenter 拒收：上一轮还在跑（手动按钮不受 ②④⑤⑥ 限制，但物理上排不上队）。
    Busy,
}

impl CrashNotice {
    /// 这一条给用户看的那句话（走目录，不拼句子）。
    pub(super) fn text(self, catalog: Catalog) -> &'static str {
        match self {
            Self::Failed(failure) => catalog.text(failure.body_key()),
            Self::Busy => catalog.text(Key::CrashAiFailureBusy),
        }
    }
}

/// 一扇崩溃窗里的 AI 分析状态（跟着会话走；换一场就重建）。
#[derive(Debug, Clone, Default)]
pub(super) struct CrashAnalysis {
    /// 这一场是否已经起过一轮（自动或手动）。
    pub(super) started: bool,
    /// 起的那一轮是不是自动的（日志用）。
    pub(super) automatic: bool,
    /// 没能开始的原因（`None` = 没失败或已经清掉）。
    pub(super) notice: Option<CrashNotice>,
    /// 失败提示是否展开。
    pub(super) notice_open: bool,
}

/// 按钮两态（加上未配置那一档）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ActionState {
    /// 未配置：按钮禁用 + 一句「去哪儿配」。
    Unconfigured,
    /// 未分析：主动作「用 AI 分析」。
    Analyze,
    /// 已分析：「打开助手」——**只切页，不再起回合**。
    Open,
}

impl App {
    /// 这一次崩溃的按钮该长什么样。
    pub(super) fn crash_action_state(&self) -> ActionState {
        let configured = ai_configured(&self.ai_saved);
        let analyzed = self
            .crash
            .as_ref()
            .is_some_and(|crash| self.crash_analyzed.contains(&crash.session));
        if !configured {
            ActionState::Unconfigured
        } else if analyzed {
            ActionState::Open
        } else {
            ActionState::Analyze
        }
    }

    /// 展开 / 收起「分析没能开始」的那一行提示。
    pub(super) fn on_crash_toggle_failure(&mut self) {
        if let Some(crash) = self.crash.as_mut() {
            crash.analysis.notice_open = !crash.analysis.notice_open;
        }
        self.view_dirty = true;
    }

    /// 按钮落点：未分析 ⇒ 手动起一轮；已分析 ⇒ **只切到助手页**。
    ///
    /// 手动按钮不受 ②（设置）/ ④（规则已有结论）/ ⑤（助手忙）/ ⑥（自动去过）限制，只受
    /// ①（AI 已配置）限制；未配置时按钮根本不可点（[`ActionState::Unconfigured`]）。
    ///
    /// ⑤ 的物理边界：presenter 的 `agent_submit` 不允许并发轮次，所以助手忙时手动点击会得到
    /// 一条「上一句还在回答」的失败提示（不是静默空操作）。
    pub(super) fn on_crash_assistant(&mut self) -> iced::Task<Message> {
        let Some(session) = self.crash.as_ref().map(|crash| crash.session.clone()) else {
            return iced::Task::none();
        };
        if self.crash_analyzed.contains(&session) {
            diag!("[crash] 按钮：session={session} 已分析 ⇒ 打开助手页（不再起回合）");
            self.state.navigate(Route::Agent);
            self.view_dirty = true;
            self.refresh_view();
            return iced::Task::none();
        }
        diag!("[crash] 按钮：session={session} 手动分析");
        self.start_crash_analysis(false);
        self.view_dirty = true;
        self.refresh_view();
        iced::Task::none()
    }

    /// 诊断到了之后判一次「要不要自动」。
    ///
    /// 调用点：`note_launch_end`（诊断可能已经到了，单测也走这条）与 `refresh_view` 的尾部
    /// （生产路径：本文件派发的 `DiagnoseSession` 回程 `DiagnosisReady` 从那里进来）。
    ///
    /// 只判**一次**：诊断一到位就把会话记进 `crash_auto_attempted`（不论结论是起还是不起），
    /// 于是同一场再来事件不会重判。诊断没到 ⇒ 直接返回，等下一次。
    pub(super) fn maybe_auto_analyze(&mut self) {
        let Some(crash) = self.crash.as_ref() else {
            return;
        };
        let session = crash.session.clone();
        if self.crash_auto_attempted.contains(&session) {
            return;
        }
        // 手动已经起过一轮 ⇒ ⑥ 的「自动过一次」不再适用（否则会在手动成功后再判一次空）。
        if self.crash_analyzed.contains(&session) {
            return;
        }
        // 除 ④ 以外能**先判**的四条（④ 要等规则结论）：不成立就一次性记「判过」，也不再问规则。
        // 这一句也是「AI 关着时崩溃页与 M604 逐字段相同」的落点：不问诊断 ⇒ 崩溃页拿到的东西
        // 与合并前一模一样。
        let pre = AutoGate {
            configured: ai_configured(&self.ai_saved),
            setting_on: self.ai_saved.crash_auto_analyze,
            crash: true,
            inconclusive: true,
            agent_idle: !self.agent_host.rail().busy,
            not_attempted: true,
        };
        if !(pre.configured && pre.setting_on && pre.crash && pre.agent_idle) {
            self.crash_auto_attempted.insert(session.clone());
            diag!(
                "[crash] auto skip session={session} configured={} setting={} idle={}",
                pre.configured,
                pre.setting_on,
                pre.agent_idle
            );
            return;
        }
        let Some(report) = self
            .state
            .diagnosis
            .as_ref()
            .filter(|report| report.session == session)
        else {
            // 诊断还没到：问一次（后台、只发 DiagnosisReady）。问过就不再重复派发。
            if self.crash_diagnosis_requested.insert(session.clone()) {
                diag!("[crash] auto gate: 先取规则结论 session={session}");
                self.dispatch(AppCommand::DiagnoseSession(session));
            }
            return;
        };
        let gate = AutoGate {
            configured: true,
            setting_on: true,
            crash: true,
            inconclusive: !rule_is_conclusive(report),
            agent_idle: true,
            not_attempted: true,
        };
        // ⑥：诊断一到位就落记录，**此后这一场不再自动判第二次**（失败也不重试）。
        self.crash_auto_attempted.insert(session.clone());
        if !should_auto_analyze(gate) {
            diag!(
                "[crash] auto skip session={session} configured={} setting={} conclusive={} idle={}",
                gate.configured,
                gate.setting_on,
                !gate.inconclusive,
                gate.agent_idle
            );
            return;
        }
        diag!("[crash] auto start session={session}（六条门槛全真）");
        if !self.start_crash_analysis(true) {
            diag!("[crash] auto start session={session} 未能发出（见崩溃页的失败提示）");
        }
    }

    /// 真正起一轮：构造提示词 → 提交 → 成功才展开侧栏。
    ///
    /// 顺序为什么不是「先展开再提交」：提交被后端拒收（未配置 / 忙 / presenter 闸门）时，
    /// 展开一个空侧栏再弹一条失败提示，比什么都不动更扰人。用户能看见的因果是
    /// 「分析起来了 ⇒ 侧栏也展开了」。
    ///
    /// 返回是否**真的发出去了**。
    pub(super) fn start_crash_analysis(&mut self, automatic: bool) -> bool {
        let Some(crash) = self.crash.as_ref() else {
            return false;
        };
        let session = crash.session.clone();
        if self.crash_analyzed.contains(&session) {
            return false;
        }
        // ① 的硬闸：未配置时连「绕过禁用按钮直接塞消息」也不发请求（AI 是 Port，不是必选服务）。
        if !ai_configured(&self.ai_saved) {
            diag!("[crash] analysis session={session} 被拒：AI 未配置");
            self.set_crash_notice(session, CrashNotice::Failed(AgentFailure::NotConfigured));
            return false;
        }
        let prompt = build_prompt(self.lang(), &crash.finished, &crash.logs);
        let bytes = prompt.len();
        match self.agent_host.submit(prompt) {
            SubmitOutcome::Sent => {
                self.crash_analyzed.insert(session.clone());
                if let Some(crash) = self.crash.as_mut() {
                    crash.analysis.started = true;
                    crash.analysis.automatic = automatic;
                    crash.analysis.notice = None;
                    crash.analysis.notice_open = false;
                }
                // §5.3：展开侧边栏（`ui.ai.collapsed = false` 的 UI 端真源是 `AgentUi` 的档位）。
                self.agent.expand();
                self.agent_host.mark_read();
                self.persist_ai_rail();
                self.sync_agent_presenter();
                // 与 `submit_agent` 同一条收尾：队列里那条 user 消息当场落地（异步后端在
                // 「提交成功 → 第一个事件到达」之间有空窗；不抽就会晚一拍才在栏里出现）。
                self.drain_agent();
                // 侧栏宽度变了 ⇒ 页面模型要按新宽度重建（下一次 `refresh_view` 会做）。
                self.view_dirty = true;
                diag!(
                    "[crash] analysis={} session={session} prompt_bytes={bytes} rail=expanded",
                    if automatic { "auto" } else { "manual" }
                );
                true
            }
            SubmitOutcome::Failed(failure) => {
                diag!(
                    "[crash] analysis={} session={session} failed={}",
                    if automatic { "auto" } else { "manual" },
                    failure.code()
                );
                self.set_crash_notice(session, CrashNotice::Failed(failure));
                false
            }
            SubmitOutcome::Rejected => {
                diag!(
                    "[crash] analysis={} session={session} rejected（上一轮还在跑 / 空文本）",
                    if automatic { "auto" } else { "manual" }
                );
                self.set_crash_notice(session, CrashNotice::Busy);
                false
            }
        }
    }

    fn set_crash_notice(&mut self, session: String, notice: CrashNotice) {
        if let Some(crash) = self.crash.as_mut().filter(|crash| crash.session == session) {
            crash.analysis.notice = Some(notice);
            crash.analysis.notice_open = false;
        }
        // 崩溃窗每帧直接从 `self.crash` 读；重画由 `view_dirty` 门控，不清这一位就可能停在
        // 「没有失败提示」的那一帧上。
        self.view_dirty = true;
    }
}

#[cfg(test)]
#[path = "crash_analysis/prompt_tests.rs"]
mod prompt_tests;
#[cfg(test)]
#[path = "crash_analysis/tests.rs"]
mod tests;
#[cfg(test)]
#[path = "crash_analysis/tests_support.rs"]
mod tests_support;
