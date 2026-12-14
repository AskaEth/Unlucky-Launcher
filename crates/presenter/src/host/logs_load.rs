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
//! M644：**正在跑的那一场**（`launches` 里按会话 id 查得到）走另一对——`LogSessionOpened` +
//! `LogAppended { running: true }`。M672 起所有在跑会话都有自己的游标，所以「打开一场」不再
//! 挪走别的场的游标：只保证这一场有游标，再整份重读它自己的盘。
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
//! 作废旧作业时（导入崩溃日志顶掉正文；M672 起新一场启动不再挪走任何游标）除了 +1 代次，
//! 还要发 `LogSessionLoading(None)`：否则页面的加载态没有人收，会一直转下去。
//!
//! ## 正在跑那一场（M462「回到实时」）为什么仍同步
//!
//! 尾随器的 `offset` 与正文必须**同刻**对齐（`Tail::reread` 读完就把偏移推到末尾），而 `poll`
//! 每 600 ms 在同一份状态上推进；把这次读搬到别的线程就得把 `Tail` 的状态也搬过去、或者在作业
//! 期间暂停尾随——两样都会改掉「回到实时」这条既有路径的时序。它读的是正在写的那一场（通常
//! 小得多），本 mission 的判据（历史大会话）不覆盖它；登记在报告里当后续。
//!
//! 另外会话索引只在**收尾时**追加，所以正在跑那一场根本不在索引里（`logs::find` 找不到它）：
//! 它只能由尾随器或 host 的启动表（`launches`，M644）认出来。M644 之后「正在跑」按**会话 id**
//! 从启动表查——并跑的每一场都有自己的游标；打开某场只整份 reread 它自己，不挪走别人的游标。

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
    /// ## 正在跑的那一场（M644）
    ///
    /// 会话索引只在**收尾时**追加，所以并跑的几场都不在索引里。M644 之前只有尾随器挂着的那一场
    /// 认得出来（那时的同步兜底分支），另一场点开就是空正文 + 没有身份。现在按 host 自己的
    /// 启动表（`launches`，**按会话 id**）认：点开哪一场，就整份重读它的 JSONL（M672 起所有
    /// 在跑会话各有自己的游标，不需要也不应该挪走别的场）。事件是 `LogSessionOpened` +
    /// `LogAppended(running=true)`——后者自带 `session`，reducer 据此把这一场认成「仍在跑」
    /// （`state/live.rs` 的多槽键化靠它），正文也因此整份换掉（`open_log_session` 已先清空）。
    ///
    /// 旧的「尾随器挂着但不是 `launches` 里那场」兜底分支**已删**（M644 r1 复审 P2-2）：它不可达
    /// ——`LaunchEnd` 先从启动表移除（retain）、发 `LaunchFinished`，随后才 drain/detach，所以
    /// 「有游标」必然蕴含 `launches` 里有这一场（M672 起 `contains(id)` 是判据）。
    ///
    /// 不在索引里的 id（`ImportCrashLog` 的 `file:<文件名>`）没有文件可读，保持同步的
    /// 「空正文 + 占位结论」——那条路径本来就是 M458 定的「不发身份」。
    pub(super) fn open_session(&mut self, id: &str) {
        // 无论走哪一支，先把在飞的那次读取作废：这一拍之后只有这次请求说了算。
        self.log_epoch = self.log_epoch.wrapping_add(1);
        self.log_pending = false;
        if self.launches.iter().any(|live| live.session == id) {
            // M644 / M672：正在跑的那一场。逐会话游标下「打开哪一场」不再等于「尾随哪一场」：
            // 所有在跑会话都已经有自己的游标；这里只保证这一场有游标，然后整份重读它自己的盘。
            if !self.tail.contains(id) {
                self.tail
                    .attach(id, self.env.layout.game_logs().join(format!("{id}.jsonl")));
            }
            // `reread` 同时把偏移推到末尾：下一拍 `poll_one` 只补新增行（M462 判据不变）。
            let lines = self.tail.reread(id).unwrap_or_default();
            self.send(CoreEvent::LogSessionOpened(id.to_string()));
            self.send(CoreEvent::LogAppended(crate::dto::LiveLogBatch {
                session: id.to_string(),
                lines,
                running: true,
            }));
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
    /// 调用点：导入崩溃日志顶掉正文（`dispatch::ImportCrashLog`）。这是「这一页的当前内容换了
    /// 人」，旧作业的正文若照常落地就会把用户刚做的那件事顶掉。（M672 之前 `LaunchStarted`
    /// 也调它，新场挪尾随器时才需要；逐会话游标之后那个调用点已删。）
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

/// 一场会话的**整份只读快照**（M645）：索引解析出的真 id + 整份展示行 + 规则结论。
///
/// 为什么不是 `LogLoad`：那一份带请求代次与「要落进共享 `log_lines`」的语义；这里是崩溃窗
/// 专用的一次性只读结果，**没有任何共享身份/缓冲的副作用**。
#[derive(Debug, Clone)]
pub struct SessionSnapshot {
    /// 索引里解析出的真 id（`None` = 这一场不在索引里：`ImportCrashLog` 的 `file:<名>` 一类）。
    pub session: Option<SessionId>,
    /// 整份事件流的展示行（文件顺序）。
    pub lines: Vec<LogLine>,
    /// 规则引擎结论（落盘那份优先；老会话在脱敏行上重跑）。`None` = 没有结论。
    pub diagnosis: Option<DiagnosisReport>,
}

/// [`CoreHost::spawn_session_snapshot`] 的回程载荷：`(真 id, 行, 结论)`。
///
/// 用**元组**而不是 [`SessionSnapshot`]：接收端在 app 侧，而本类型所在的 `host::logs_load`
/// 是私有模块——元组里的三个类型（`SessionId` / `LogLine` / `DiagnosisReport`）都是公开 DTO，
/// 调用方不必给一个私有模块里的结构体起名字。
pub type SessionSnapshotResult = (Option<SessionId>, Vec<LogLine>, Option<DiagnosisReport>);

impl CoreHost {
    /// 崩溃窗的**异步**按会话读盘（M645）：起一条后台作业，结果从返回的通道里取。
    ///
    /// ## 为什么是「一条请求一条通道」而不是落进事件流
    ///
    /// 崩溃窗不是主窗的日志页：读回来的行**不能**落进共享 `log_lines`（那会把页面当前那一场
    /// 顶掉），也不该改 `selected_session`。它是一条旁路：请求方拿到独立接收端，读完整份后
    /// 只交给自己。每次请求一条新通道，旧请求的结果**从构造上**就到不了新请求的接收端——
    /// 这比 `LogLoad` 的请求代次更强（代次是用来在共享缓冲上「谁说了算」的，这里没有共享）。
    ///
    /// ## 线程与 UI
    ///
    /// 读盘在 `job::spawn` 起的后台线程里（与 M587 的 `spawn_read` 同一个 `logs::open`），
    /// 调用方线程只做 `Receiver::try_recv`：M587 实测 24 MB / 20 万行整份读取 3.7~4.3 s，
    /// 不能压在崩溃收尾那一刻的 UI 线程上。同步原语 [`Self::session_snapshot`] 保留给后台
    /// 线程与用例；UI 线程的生产路径只走本函数。
    #[must_use]
    pub fn spawn_session_snapshot(
        env: HostEnv,
        session: SessionId,
    ) -> std::sync::mpsc::Receiver<SessionSnapshotResult> {
        let (tx, rx) = std::sync::mpsc::channel();
        job::spawn("logs-crash", move || {
            let snapshot = Self::session_snapshot(&env, &session);
            let _ = tx.send((snapshot.session, snapshot.lines, snapshot.diagnosis));
        });
        rx
    }

    /// 崩溃窗的「**按会话读它自己的盘**」（M645）。
    ///
    /// ## 为什么需要这条只读门
    ///
    /// `AppState` 只有**一份** `log_lines` 缓冲，M644 之后它跟着页面当前那一场。非当前页那一场
    /// 崩溃时，它的行从未进过这份缓冲——崩溃窗若照旧从共享身份取，正文就是空的（旧行为更糟：
    /// 把当前页那一场的行挂到这一场崩的页头上）。这里按会话 id 直接读盘，**不经过**共享缓冲。
    ///
    /// ## 与 `open_session` 的分工
    ///
    /// 这里**不发事件、不清正文、不动 `selected_session`、不挪尾随器、不占请求代次**：一次纯读，
    /// 结果只交给调用方自己用。它不做第二条读取实现——`logs::open` 已经覆盖「索引解析 + 整份
    /// 读取 + 规则引擎」（`host::logs` 是私有模块，所以这扇门开在这里）。
    ///
    /// ## 只当同步原语用
    ///
    /// 这是一次**调用方线程上的同步读**：整份 JSONL 的读与解析、规则引擎都在当前线程跑完。
    /// 生产路径**不许**在 UI 线程上调它——崩溃窗走 [`Self::spawn_session_snapshot`]（后台
    /// 作业 + 一条独立回程通道）。这里保留同步形态，是给那条后台线程与 presenter 自己的用例
    /// 一个「读一次、拿结果」的原语（M587 之后，UI 线程上的整份日志读取只有一个入口：
    /// 后台作业）。
    #[must_use]
    pub fn session_snapshot(env: &HostEnv, session: &str) -> SessionSnapshot {
        let (resolved, lines, diagnosis) = logs::open(env, session);
        SessionSnapshot {
            session: resolved,
            lines,
            diagnosis,
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::logs_open_fixture::fixture_lines;

    /// **M645**：入口按**会话 id** 读盘——与「页面当前看的那一场」无关。
    ///
    /// 抓得住：把入口改成读共享缓冲（或按「最近一场」取），`texts` 里会出现 `[A]`；
    /// 把「不在索引里」当成「读别人的」，第二条断言会红。
    #[test]
    fn a_snapshot_belongs_to_the_session_it_names() {
        let (env, _root) = fixture_lines(
            "m645-snapshot",
            &[
                ("s-a", vec!["[A] 页面正在看的那一场".to_string()]),
                (
                    "s-b",
                    vec!["[B] 崩溃的那一场".to_string(), "[B] 第二行".to_string()],
                ),
            ],
        );
        let b = CoreHost::session_snapshot(&env, "s-b");
        assert_eq!(b.session.as_deref(), Some("s-b"));
        let texts: Vec<&str> = b.lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, vec!["[B] 崩溃的那一场", "[B] 第二行"]);
        assert!(
            !texts.iter().any(|text| text.contains("[A]")),
            "按会话读不许串到别的会话：{texts:?}"
        );

        // 不在索引里的 id（`ImportCrashLog` 的 `file:<名>`）：空快照，不是「拿别人的」。
        let missing = CoreHost::session_snapshot(&env, "file:not-indexed");
        assert!(missing.session.is_none());
        assert!(missing.lines.is_empty());
        assert!(missing.diagnosis.is_none());
    }

    /// **M645 r2**：异步入口在**后台线程**读，结果走返回的那条通道。
    ///
    /// 抓得住：把 `spawn_session_snapshot` 改成「当场同步读完再塞通道」（`job::spawn` 被删）——
    /// 本用例仍绿，但 app 侧的「先出壳 + 加载态」用例（A）会红；这里钉住的是回程形状与内容。
    #[test]
    fn the_async_job_hands_the_snapshot_back_on_its_channel() {
        let (env, _root) = fixture_lines(
            "m645-async",
            &[("s-b", vec!["[B] 异步读回来的".to_string()])],
        );
        let rx = CoreHost::spawn_session_snapshot(env, "s-b".to_string());
        let (resolved, lines, _diagnosis) = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("后台作业 10 s 内必须回程");
        assert_eq!(resolved.as_deref(), Some("s-b"));
        let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(texts, vec!["[B] 异步读回来的"]);
    }
}
