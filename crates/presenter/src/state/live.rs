//! 实时日志的滚动窗口（从 `state.rs` 搬出，守 400 行硬线）。
//!
//! 常量与「换会话就清行」那条判据是搬移时原样保留的；M459 在它**前后**各加了一条历史视图
//! 判据（`state/log_view.rs`）。M644 给「换了一场在跑」补上**并跑**这一档：已经在跑的另一场
//! 再来行不抢页面（否则 A、B 的批次交替到达时正文被反复清空/顶替），只有**新起的一局**才换
//! 正文。`state.rs` 用 `pub use` 再导出 [`MAX_LIVE_LINES`]，老路径
//! `crate::state::MAX_LIVE_LINES` 继续可用。

use super::AppState;

/// 实时日志最多保留的行数（滚动窗口；更多行由日志页的筛选/历史会话承担）。
pub const MAX_LIVE_LINES: usize = 2_000;

impl AppState {
    /// 实时日志增量：只追加，封顶 [`MAX_LIVE_LINES`] 行（滚动窗口）。
    ///
    /// ## 多实例（M644）：页面一次只画一场
    ///
    /// 事件的 `session` 是**会话 id**（同一实例第二次启动是另一场）。这里先记在跑集合，再按
    /// 「页面当前那一场」（`live_session`，没有则 `selected_session`）决定这一批归不归页面：
    ///
    /// | 这一批从哪来 | 页面 | 结果 |
    /// |---|---|---|
    /// | 被历史视图挡住的那一场 | 历史正文 | 整批丢（M459） |
    /// | **已经在跑的**另一场 | 实时正文 | 整批丢（M644：A 的行不许进 B 的页） |
    /// | 新起的一局（第一次来行） | 任意 | 既有判据：换正文（M458 的清零点不动） |
    /// | 页面当前那一场 | 实时正文 | 追加 |
    pub(super) fn append_live_lines(&mut self, batch: &crate::dto::LiveLogBatch) {
        // 先看它是不是**已经在跑**：新一局的第一条行与并跑另一场的后续行要分开处理。
        let was_live = self.log_view.is_live(&batch.session);
        self.log_view.observe(&batch.session, batch.running);

        // M459：历史视图正在看**别的**那一场 ⇒ 这批实时行不进正文、也不动身份。
        if self.log_view.holds(&batch.session) {
            return;
        }
        if self.log_view.in_history() {
            // 进历史视图之后才起跑的那一场：既有语义（新一局换正文）。已经在跑的另一场不许
            // 把历史正文顶掉——它在 `enter` 那一刻就该被挡住，这里只是纵深防御。
            if was_live {
                return;
            }
            self.log_view.leave();
            self.log_lines.clear();
        } else if let Some(watching) = self.live_session.as_deref() {
            if watching != batch.session {
                // 并跑的另一场：页面归 `watching`，这一批不许进来（M644 的串台本体）。
                // 收尾尾巴行（`running=false`）同样不许：它在 `LaunchFinished` 之后到达时
                // `was_live` 已经是 false，只靠这一条才不会被当成「新一局」。
                if was_live || !batch.running {
                    return;
                }
                // 新起的一局：既有判据——清掉上一场的行。
                self.log_lines.clear();
            }
        } else if self
            .selected_session
            .as_deref()
            .is_some_and(|selected| selected != batch.session)
            && (was_live || !batch.running)
        {
            // 页面停在一场**已经收尾**的会话上，这一批来自另一场（在跑的/刚收尾的）：
            // 不许抢正文。
            return;
        }
        // M587：实时行交给正文 ⇒ 后台读取不再是这一页的「当前内容」。
        self.log_view.settle_loading();
        // M644：打开正在跑的会话时整份重读也走 `LogAppended`，身份由这一批自己落回来；
        // 上一拍留下的寄存位已经过期。
        self.log_view.settle_returning();
        self.live_session = batch.running.then(|| batch.session.clone());
        self.selected_session = Some(batch.session.clone());
        self.log_lines.extend(batch.lines.iter().cloned());
        if self.log_lines.len() > MAX_LIVE_LINES {
            let drop = self.log_lines.len() - MAX_LIVE_LINES;
            self.log_lines.drain(..drop);
        }
    }
}
