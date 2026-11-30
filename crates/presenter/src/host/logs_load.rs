//! 历史会话的**后台读取**（M587）：把整份 JSONL 的读与解析搬离 UI 线程。
//!
//! ## 为什么要搬
//!
//! M580 复审的 finding #1：点开一场历史日志，`CoreHost::open_session` 在 UI 线程上同步
//! `read_to_string` + 逐行 `serde_json`，20 万行 / 24 MB 实测 3.7~4.3 s（`ULL_PERF_LOG` 口径的
//! `cmd OpenLogSession`）。那几秒里界面不响应，而这条读法本身是纯函数（`logs::open`）。
//!
//! ## 为什么选 `HostTask`
//!
//! 最贴近的是 [`HostTask::Instances`]（实例扫盘）：同样是「读盘的整份快照 + 回程带请求代次」，
//! 同样由 `tick` 的 `rx.try_recv` 收口、`handle` 翻成事件。安装 / 导入那几条带的是进度流与
//! 取消句柄，尾随器走的是增量读，都不合。线程仍由 [`super::job::spawn`] 起、经同一个
//! `JobSender` 回来——没有新的线程池，也没有新依赖。
//!
//! ## 事件顺序（与 M458 / M462 的契约一致）
//!
//! | 时刻 | 事件 | 为什么 |
//! |---|---|---|
//! | 派发那一拍 | `LogSessionOpened(真 id)` | 身份先发（M458）：页头 / 高亮立刻指向用户点的那一场 |
//! | 派发那一拍 | `LogSessionLoading(Some(真 id))` | 页面画加载态，并把**上一场的正文与结论作废** |
//! | 作业完成 | `LogLinesChanged` + `DiagnosisReady` | 正文与结论同一次读取发出，一次性换模型 |
//!
//! 身份为什么在 host 线程上解析（`logs::find`）而不是等作业回来再发：既有的「前缀 key 要发整条
//! id」「不在索引里的 id 不发身份」两条契约（`logs_open_tests`）都要求身份先于正文；索引解析读的
//! 是几十 KB 的索引，**整份 JSONL 的读与解析**才是那条 4 秒。
//!
//! ## 旧结果怎么丢（判据）
//!
//! 用**请求代次**而不是会话 id：同一个 id 连点两次也要把前一次读作废（第二下可能读到更多行），
//! 而 `AppCommand::OpenLogSession` 接受唯一前缀、发出去的是解析后的 id——按 id 判会在前缀与
//! 「连点同一场」两种情况下都漏。每次打开 +1，作业带回代次，回程对不上就整份丢掉
//! （与 `HostTask::Instances` 的代次同一种形状）。
//!
//! 作废旧作业时（新一场启动把尾随器挪走 / 导入崩溃日志顶掉正文）除了 +1 代次，还要发
//! `LogSessionLoading(None)`：否则页面的加载态没有人收，会一直转下去。
//!
//! ## 正在跑那一场（M462「回到实时」）为什么仍同步
//!
//! 尾随器的 `offset` 与正文必须**同刻**对齐（`Tail::reread` 读完就把偏移推到末尾），而 `poll`
//! 每 600 ms 在同一份状态上推进；把这次读搬到别的线程就得把 `Tail` 的状态也搬过去、或者在作业
//! 期间暂停尾随——两样都会改掉「回到实时」这条既有路径的时序。它读的是正在写的那一场（通常
//! 小得多），本 mission 的判据（历史大会话）不覆盖它；登记在报告里当后续。
//!
//! 另外会话索引只在**收尾时**追加，所以正在跑那一场根本不在索引里（`logs::find` 找不到它）：
//! 它只能由尾随器认出来（`tail.session() == id`），上面那条同步分支就是 M462 的那条路。

use crate::dto::{CoreEvent, DiagnosisReport, LogLine, SessionId};

use super::{job, logs, CoreHost, HostEnv, HostTask};

/// 后台读取回程的载荷（`HostTask::LogSession`）。
#[derive(Debug, Clone, PartialEq)]
pub struct LogLoad {
    /// 派发这次读取时的请求代次（`CoreHost::log_epoch`）。
    pub epoch: u64,
    /// 这一批行属于哪一场（索引里的真 id）。
    pub session: SessionId,
    /// 整份日志行。
    pub lines: Vec<LogLine>,
    /// 规则引擎结论（`None` = 没有结论，收口时补占位报告）。
    pub diagnosis: Option<DiagnosisReport>,
}

impl CoreHost {
    /// 打开一个会话：身份与加载态在**这一拍**发出，正文由后台读完再换（M587）。
    ///
    /// 不在索引里的 id（`ImportCrashLog` 的 `file:<文件名>`）没有文件可读，保持同步的
    /// 「空正文 + 占位结论」——那条路径本来就是 M458 定的「不发身份」。
    ///
    /// 正在尾随那一场（M462「回到实时」）仍同步重读，理由见模块文档最后一节。
    pub(super) fn open_session(&mut self, id: &str) {
        // 无论走哪一支，先把在飞的那次读取作废：这一拍之后只有这次请求说了算。
        self.log_epoch = self.log_epoch.wrapping_add(1);
        self.log_pending = false;
        if self.tail.session() == Some(id) {
            let lines = self.tail.reread().unwrap_or_default();
            self.send(CoreEvent::LogSessionOpened(id.to_string()));
            self.send(CoreEvent::LogLinesChanged(lines));
            self.send(CoreEvent::DiagnosisReady(super::no_conclusion(id)));
            return;
        }
        let Some(entry) = logs::find(&self.env, id) else {
            self.send(CoreEvent::LogLinesChanged(Vec::new()));
            self.send(CoreEvent::DiagnosisReady(super::no_conclusion(id)));
            return;
        };
        let session = entry.session_id;
        self.log_pending = true;
        self.send(CoreEvent::LogSessionOpened(session.clone()));
        self.send(CoreEvent::LogSessionLoading(Some(session.clone())));
        spawn_read(self.env.clone(), self.tx.clone(), self.log_epoch, session);
    }

    /// 作废在飞的读取（没有在飞就什么都不做；有就收起页面的加载态）。
    ///
    /// 调用点：新一场启动把尾随器挪走（`handle::LaunchStarted`）、导入崩溃日志顶掉正文
    /// （`dispatch::ImportCrashLog`）。两种情况都是「这一页的当前内容换了人」，旧作业的正文
    /// 若照常落地就会把用户刚做的那件事顶掉。
    pub(super) fn cancel_log_load(&mut self) {
        if !std::mem::take(&mut self.log_pending) {
            return;
        }
        self.log_epoch = self.log_epoch.wrapping_add(1);
        self.send(CoreEvent::LogSessionLoading(None));
    }

    /// 后台读取的回程（`handle` 的 `HostTask::LogSession` 分支）。
    ///
    /// 代次不符 ⇒ 整份丢（**不发任何事件**）：那份结果属于一次已被顶掉的打开请求，采纳它就会
    /// 把用户后来选的那一场换成旧那场。变异（删掉这一句 `return`）会让
    /// `logs_async_tests::a_late_result_from_the_previous_choice_is_dropped` 红。
    pub(super) fn apply_log_load(&mut self, load: LogLoad) {
        if load.epoch != self.log_epoch {
            return;
        }
        self.log_pending = false;
        self.send(CoreEvent::LogLinesChanged(load.lines));
        self.send(CoreEvent::DiagnosisReady(
            load.diagnosis
                .unwrap_or_else(|| super::no_conclusion(&load.session)),
        ));
    }
}

/// 崩溃会话的**只诊断**读取（M605）：后台线程里取规则引擎结论，回程只发 `DiagnosisReady`。
///
/// 为什么需要它：`LaunchFinished` 只带结局与退出码，**不带**规则结论。崩溃窗的自动判据
/// （PlanDoc/15 §5.2-④）要问「规则有没有确定结论」，而实时那一场的结论以前只在用户手动打开
/// 会话时才被读出来。这里的读法与 [`spawn_read`] 同一个 `logs::open`（结论优先取落盘那份），
/// 区别只在回程：不换正文、不换身份。
///
/// 会话不在索引里（收尾与索引落盘之间的竞态）⇒ `resolved` 为 `None`，用请求时的 id 回一条
/// 「没有结论」，调用方据此仍能判（当成「规则没把握」）。
pub(super) fn spawn_diagnosis(env: HostEnv, tx: job::JobSender, session: SessionId) {
    job::spawn("logs-diagnose", move || {
        let (resolved, _lines, diagnosis) = logs::open(&env, &session);
        let _ = tx.send(HostTask::Diagnosis {
            session: resolved.unwrap_or(session),
            report: diagnosis.map(Box::new),
        });
    });
}

/// 起一条后台读取：整份 JSONL 的读与解析全在线程里，回程走 `HostTask` 这条既有通道。
fn spawn_read(env: HostEnv, tx: job::JobSender, epoch: u64, session: SessionId) {
    job::spawn("logs-open", move || {
        let (resolved, lines, diagnosis) = logs::open(&env, &session);
        let load = LogLoad {
            epoch,
            session: resolved.unwrap_or(session),
            lines,
            diagnosis,
        };
        let _ = tx.send(HostTask::LogSession(Box::new(load)));
    });
}
