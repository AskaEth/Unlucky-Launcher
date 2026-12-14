//! 收尾与页面发起交接（M672 产品裁决③；r1 改法，从 `log_view.rs` 拆出守 400 行硬线）。
//!
//! 这里只回答一个问题：**当前实时场收尾时，页面要不要换一场**。答案分三种：
//!
//! | 页面状态 | 收尾的是当前实时场 | 另一场仍在跑 | 动作 |
//! |---|---|---|---|
//! | 实时 | 是 | 是 | 登记交接目标（最近启动的仍在跑场），由 app 派发 `OpenLogSession` |
//! | 实时 | 是 | 否 | 停在收尾场（正文与诊断继续可看） |
//! | 历史 / 正看着别的场 | — | — | 不登记（产品裁决③） |
//!
//! **为什么不在 host 侧读**：host 不知道页面在看哪一场；无条件 `reread` 兄弟场会把它的游标
//! 推到 EOF，而页面若不接这份正文就永久丢掉一拍行（r1 P1）。现在 host 只做自己的 drain，
//! 换场由页面通过既有 `OpenLogSession` 发起——那条路一定把整份正文送到页面。

use super::AppState;
use crate::dto::{LogSession, SessionId};

impl crate::state::LogView {
    /// 用 host 的会话列表同步在跑集合（M672）：`running` 位是唯一事实源。
    ///
    /// 只移除明确标成已收尾的，只追加新出现的运行中会话；列表里没提到的会话不动（别的
    /// 生产者可能根本不含运行中行）。
    pub(super) fn sync_running(&mut self, sessions: &[LogSession]) {
        self.live.retain(|id| {
            !sessions
                .iter()
                .any(|session| !session.running && &session.id == id)
        });
        let running: Vec<SessionId> = sessions
            .iter()
            .filter(|session| session.running)
            .map(|session| session.id.clone())
            .rev()
            .collect();
        for id in running {
            if !self.is_live(&id) {
                self.live.push(id);
            }
        }
        // 看历史时新起的场也要进挡位：产品裁决②说它不抢页，产品裁决④说它要能被
        // 「回到实时」选中——两件事都要求它在 `held` 里。
        if self.history {
            let live = self.live.clone();
            for session in &live {
                self.hold(session);
            }
        }
    }
}

impl AppState {
    /// `CoreEvent::LaunchFinished` 的**身份**部分（M459 / M644；M672 产品裁决③）。
    ///
    /// 历史视图期间不换身份：正文还是那一场历史（`open_session` 读回来的），把页头换成刚收尾
    /// 的这一场就是「身份跳回 live」的另一半。收尾的信号本身照旧（`launch_ends` +1，Toast 由
    /// app 层按 key 现求）。
    ///
    /// M644：只清**这一场**的实时身份。两实例并跑时，B 收尾不许把正在看 A 的页面清掉
    /// （旧实现无条件 `live_session = None` + `selected_session = B`，页头与正文会分叉）。
    ///
    /// M672 r1：如果收尾的**正是页面当前的实时场**、且另一场仍在跑，只**登记**最近启动的仍在
    /// 跑场；真正换场由 app 在 `launch_ends` 漏斗里取走并派发 `OpenLogSession`。看历史时不登记。
    pub(super) fn finish_log_session(&mut self, session: &str) {
        let was_watching = self.live_session.as_deref() == Some(session);
        // 从在跑集合退场；被挡住位照旧留着（尾巴行判据，M462）。
        self.log_view.observe(session, false);
        // 目标场先结束了（同一批事件里两场收尾）：清掉过期交接，正文不动。
        self.log_view.clear_handoff_if(session);
        if was_watching {
            self.live_session = None;
            if !self.log_view.in_history() {
                if let Some(next) = self.log_view.latest_live().map(str::to_owned) {
                    self.log_view.expect_handoff(next);
                }
            }
        }
        if !self.log_view.in_history()
            && self.live_session.is_none()
            && self
                .selected_session
                .as_deref()
                .is_none_or(|selected| selected == session)
        {
            self.selected_session = Some(session.to_string());
        }
    }

    /// app 的 `launch_ends` 漏斗取走交接目标（M672 r1；取过即清）。
    ///
    /// 目标若在 dispatch 前已经结束（`live` 里没有它），清掉并留一行 diag，返回 `None`——
    /// 正文保持现状，不出现「每次都重试」的寄存位。
    pub fn take_log_handoff(&mut self) -> Option<SessionId> {
        let target = self.log_view.take_handoff()?;
        if self.log_view.is_live(&target) {
            return Some(target);
        }
        eprintln!("[logs] handoff target {target} ended before dispatch; dropped");
        None
    }
}
