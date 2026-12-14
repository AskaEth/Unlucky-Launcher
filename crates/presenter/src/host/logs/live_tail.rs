//! 实时尾随的接线层（M672）：多路 poll、收尾前 drain、会话列表的 `running` 位。
//!
//! 从 `host/handle.rs` 拆出（那边要留出空间做 M672 的接线，守 400 行硬线）。尾随器本身
//! （逐会话游标）在 [`super::tail`]；本文件只回答「什么时候把它的输出翻成哪条事件」。
//!
//! ## 事件与顺序
//!
//! | 时刻 | 事件 | 顺序要求 |
//! |---|---|---|
//! | `LaunchStarted` | 建游标；`LogSessionsChanged` 里这一场 `running=true` | 先入 `launches` 再发 |
//! | 每 `TAIL_POLL_TICKS` 拍 | 每场一条 `LogAppended`（`poll_all`，按启动顺序排） | 无 |
//! | `LaunchEnd` | 先 drain 这一场的最后一拍（`running=false`），再 detach | **必须在 `LaunchFinished` 之后** |
//! | 任何列表发布 | `LogSessionsChanged` 的 `running` 位只由这里按 `launches` 算 | 同一处事实源 |
//!
//! 产品裁决（M672）在状态层落地：看历史时新场不抢页（`state/live.rs`）；当前场收尾时只有
//! 实时视图才登记「页面发起交接」的目标，由 app 派发既有 `OpenLogSession`
//! （`state/log_view_handoff.rs::finish_log_session` → `take_log_handoff`）。host **不**主动读
//! 兄弟场：那会把它的游标推到 EOF，而页面不一定接收这份正文（r1 P1）。

use crate::dto::{CoreEvent, LiveLogBatch, LogSession, SessionId};

use super::super::{CoreHost, LiveLaunch};

impl CoreHost {
    /// 会话的事件流路径（与写入侧同一个落点约定）。
    fn live_log_path(&self, session: &str) -> std::path::PathBuf {
        self.env.layout.game_logs().join(format!("{session}.jsonl"))
    }

    /// 开始尾随一个会话；游标已存在时是 no-op（保留 offset）。
    pub(in crate::host) fn attach_live_tail(&mut self, session: &str) {
        self.tail.attach(session, self.live_log_path(session));
    }

    /// 收尾前**先 drain 最后一拍**，再拆游标。
    ///
    /// 最后 ≤600 ms 的行（含 `session_end` 前面的那几行）以前在 detach 时被直接丢掉；这一批
    /// 用 `running=false` 发出，offset 只推进到这一读，所以不会把已经送过的行再发一遍。
    pub(in crate::host) fn drain_live_tail(&mut self, session: &str) {
        if let Some((session, lines)) = self.tail.poll_one(session) {
            if !lines.is_empty() {
                self.send(CoreEvent::LogAppended(LiveLogBatch {
                    session,
                    lines,
                    running: false,
                }));
            }
        }
        self.tail.detach(session);
    }

    /// 尾随所有在跑会话（每 `TAIL_POLL_TICKS` 拍一次）。
    ///
    /// `poll_all` 按会话 id 升序返回；发事件前按 `launches` 的启动顺序稳定排序，于是「同一拍
    /// 两场都有新行」时，后启动的那场最后落地——实时视图里它接手页面（产品裁决②的「看实时
    /// 时新场首批次可以接手」）。不在启动表里的游标（只可能来自用例）排在最后。
    pub(in crate::host) fn poll_tail(&mut self) {
        let mut batches = self.tail.poll_all();
        batches.sort_by_key(|(session, _)| {
            self.launches
                .iter()
                .position(|live| &live.session == session)
                .unwrap_or(usize::MAX)
        });
        for (session, lines) in batches {
            if lines.is_empty() {
                continue;
            }
            let running = self.launches.iter().any(|live| live.session == session);
            self.send(CoreEvent::LogAppended(LiveLogBatch {
                session,
                lines,
                running,
            }));
        }
    }

    /// 运行中的会话行（新→旧；`when`/结局由展示层按「运行中」处理）。
    fn running_rows(&self) -> Vec<LogSession> {
        self.launches
            .iter()
            .rev()
            .map(|live| LogSession {
                id: live.session.clone(),
                instance: self.instance_name(live),
                when: String::new(),
                outcome: crate::dto::LogOutcome::Ok,
                stopped: false,
                terminated_externally: false,
                running: true,
                duration_secs: 0,
            })
            .collect()
    }

    /// 启动表里的实例 id → 界面上显示的实例名（快照里没有时退回 id）。
    fn instance_name(&self, live: &LiveLaunch) -> String {
        self.published
            .iter()
            .find(|instance| instance.id == live.instance)
            .map_or_else(|| live.instance.clone(), |instance| instance.name.clone())
    }

    /// 会话列表 + 运行中的行（顺序：运行中新→旧，然后索引里的已收尾会话）。
    pub(super) fn log_session_rows(&self) -> Vec<LogSession> {
        let running: Vec<(SessionId, String)> = self
            .launches
            .iter()
            .map(|live| (live.session.clone(), self.instance_name(live)))
            .collect();
        super::location::sessions_with_running(&self.env, &running)
    }

    /// 给一份**索引读出来的**列表补上运行中行与 `running` 位（启动段后台回程用）。
    pub(in crate::host) fn with_running(&self, mut sessions: Vec<LogSession>) -> Vec<LogSession> {
        let running = self.running_rows();
        let live: Vec<&str> = running.iter().map(|row| row.id.as_str()).collect();
        for row in &mut sessions {
            row.running = live.contains(&row.id.as_str());
        }
        let mut rows = running;
        rows.retain(|row| !sessions.iter().any(|session| session.id == row.id));
        rows.extend(sessions);
        rows
    }

    /// 发一份**带 `running` 位**的会话列表（所有 `LogSessionsChanged` 的唯一出口）。
    pub(in crate::host) fn publish_log_sessions(&mut self) {
        let rows = self.log_session_rows();
        self.send(CoreEvent::LogSessionsChanged(rows));
    }
}
