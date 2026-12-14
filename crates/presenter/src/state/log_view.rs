//! 日志页正文的**视图归属**（M459）：正文是「历史视图」还是跟着实时尾随走。
//!
//! ## 这条位修的是什么
//!
//! 实时一场在跑时打开历史会话（`host::open_session` → `LogSessionOpened` + `LogLinesChanged`），
//! 正文换成那一场的整份读取，`live_session` 照旧清成 `None`。于是 `state/live.rs` 里那条
//! 「换会话就清行」的判据（`live_session.as_deref().is_some_and(...)`）在下一拍**什么也不做**
//! ——它看到的是 `None`——而 `append_live_lines` 照样追加、照样写 `selected_session`。
//! 下一拍尾随一到：实时行续写进历史正文，身份跳回 live（复现见本文件的 `tests` 第一条）。
//!
//! ## 为什么不改那条清行判据
//!
//! 它是**正常启动路径**的清零点（换了一场在跑 ⇒ 上一场的行作废）。把它改成「`None` 也算换了
//! 会话」会在**刚启动那一刻**触发：`live_session` 初始是 `None`，第一次 `LogAppended` 就会把
//! 宿主已经拼好的行再清一遍——而那正是既有用例与 M458 覆盖的路径。清行判据一行都没动。
//!
//! ## 现在的机制
//!
//! 多一位「历史视图」归属（[`LogView`]），只由历史路径写、只由实时路径清：
//!
//! | 事件 | 对 [`LogView`] 的作用 |
//! |---|---|
//! | `LogSessionOpened(id)` | 进历史视图；**把正在跑的那一场挪进「被挡住」位**（`live_session` 同时清空）。打开的就是正在跑那一场 ⇒ 不进（切回实时） |
//! | `LogSessionLoading(Some(id))` / `(None)` | M587：后台读取的加载态位（`Some` 置位并作废旧正文，`None` 收起）。它不参与归属判据，旧结果丢不丢由 host 的请求代次管 |
//! | `LogAppended(batch)` | batch 属于「被挡住」那一场 ⇒ 整批丢掉（正文、身份都不动）；属于**并跑的另一场**（`running=true` 且已在跑）⇒ 也丢掉（页面归当前那一场）；新起的一局 ⇒ 退历史视图、历史正文作废 |
//! | `LaunchFinished` | 历史视图期间**不换身份**（用户看的正文还是那一场历史）；不在历史视图时只清掉**这一场**的实时身份，别的在跑会话的页面不受影响 |
//!
//! ## 回实时那一场（M462）
//!
//! M459 只修了「历史视图不接实时行」，却没给退出它的路：会话索引只在**收尾时**追加
//! （`core::launch::session::SessionWriter::finish` → `session_index::append`），所以正在跑那一场
//! 在选择器里没有行，而「被挡住那一场收尾」与「换了一场在跑」这两个退出条件在游戏一直跑时都
//! 不发生——用户点了一条历史会话就再也回不去。
//!
//! 现在「回到实时」的判据是 `held ∩ live`：`LogView::held` 记着被挡住的几场，`LogView::live`
//! 记着仍在跑的会话；两者相交非空 ⇒ 页面在历史视图里画出「回到实时」入口。点下去走本文件的
//! `open_log_session` 切回分支（host 那一侧由 `CoreHost::open_session` 按启动表认得正在跑的
//! 那一场——它不在索引里，`host::logs::open` 找不到它；M672 起它有自己的游标，整份重读即可）。收尾只从 `live` 退场：`held` 仍然留着（M459 的尾巴行判据要用），相交变空 ⇒
//! **再也回不去了**，入口必须消失——一个点了没用的控件比没有更坏。
//!
//! 被挡住那一场的行是**丢掉、不是缓存**：盘上的事件流才是真相，`host::logs::open` 整份重读，
//! 用户切回那一场时一行都不少——所以「丢掉」不必付缓冲的账。
//!
//! ## 多实例并发（M644）
//!
//! 以前两个槽都是单槽：`live_session` 只认最后一条 `LogAppended`，`held` 只记一场。两实例
//! 并跑时 A、B 的批次交替到达 ⇒ 正文被反复顶替/清空（A 的行出现在 B 的页上），历史视图也
//! 只挡得住一场。现在**按会话 id 键化**（不是实例 id）：
//!
//! | 槽 | 形状 | 为什么键是会话 |
//! |---|---|---|
//! | 在跑集合（`live`） | `Vec<SessionId>`（启动顺序，旧→新） | 一次启动 = 一场会话；M672 起顺序用来回答「最近启动的是哪一场」（产品裁决③④） |
//! | 被挡住集合（`held`） | `Vec<SessionId>`（watching 排最前，其余按启动顺序） | 挡的是「正在写行的那几场」；收尾后仍要挡尾巴行，所以不随收尾清 |
//! | 页面当前那一场 | `AppState::live_session`（单值） | 页面一次只画一场；只有这一场的批次能进正文 |
//!
//! 页面当前那一场由用户选择（`OpenLogSession`）或该场第一次来行时确定；并跑的另一场再来行
//! 不再抢页面、也不清正文。`held()` 仍返回**一场**（进历史时正在看的那一场排最前），因为
//! 页面侧的结论过滤是单值判据（多会话报告的过滤是 app 侧的事，登记在 M644 报告里）。
//!
//! ## M672 多路尾随的产品裁决（不再问用户）
//!
//! ①不做分栏（单页切换）；②看历史时新场不抢页，看实时时新场首批次可接手；③当前实时场收尾
//! 而另一场仍在跑：只有实时视图才自动切到最近启动的仍在跑场，看历史不切；④「回到实时」多场
//! 可选时回最近启动的仍在跑场（入口文案写明规则）。

use super::AppState;
use crate::dto::{LogLine, SessionId};

/// 日志正文的视图归属（M459；M644 起多实例按会话 id 键化）。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LogView {
    /// 正文是不是「历史视图」（`open_session` 整份读回来的内容）。
    pub(super) history: bool,
    /// 进历史视图那一刻正在跑的那几场：它们的实时行被挡在门外。
    ///
    /// **正在看的那一场（`enter` 的 `watching`）排最前，其余按启动顺序（旧→新）**（[`held`](Self::held)
    /// 返回第一个）。某一场收尾后它**仍然留着**：那一场最后几拍尾巴行（`running=false` 的批次）
    /// 同样不许进历史正文（`Tail` 的最后一读常常晚于收尾）。写入者是 [`enter`](Self::enter) /
    /// [`release`](Self::release) / [`leave`](Self::leave) / [`sync_running`](Self::sync_running) /
    /// [`block`](Self::block)。
    held: Vec<SessionId>,
    /// 此刻**仍在跑**的会话（M644；M672 起按**启动顺序**保存：旧→新）。
    ///
    /// `LogAppended(running=true)` 进场，`LaunchFinished` 退场；`LogSessionsChanged` 带着
    /// host 算好的 `running` 位时以它为准（顺序取启动表的顺序）。它只回答「谁在跑 / 谁该被挡 /
    /// 哪一场是最近启动的」，不决定页面显示哪一场（那是 `AppState::live_session`）。
    /// 键是**会话 id**：同一实例第二次启动是另一场，两场各有自己的槽。
    pub(super) live: Vec<SessionId>,
    /// 「页面发起交接」的目标（M672 产品裁决③；r1 改法）。
    ///
    /// `finish_log_session` 只在「当时正在看这场 + 实时视图」时写入（目标 = 最近启动的仍在跑
    /// 场）；`app` 在 `launch_ends` 漏斗里 [`take_handoff`](Self::take_handoff) 取走并派发既有
    /// `OpenLogSession(target)`。host **不**主动读兄弟场（那会把它的游标推到 EOF 而事件又被丢）。
    /// 看历史 / 正看着别的场时不写；进入历史视图时清掉，绝不让过期目标把历史正文拽走。
    handoff: Option<SessionId>,
    /// 已经**给页面送过批次**的会话（M672）。`live` 可能被 `LogSessionsChanged` 提前填好，
    /// 「这是不是一场新局的首批行」只能看这里；判错会让早就在跑的场抢掉用户正看的页面。
    seen: Vec<SessionId>,
    /// 「紧接着的那一次整份重读就是回到实时那一次」的寄存位（M462）。
    ///
    /// `LogSessionOpened` 之后紧跟一条整份正文：历史路径是 `LogLinesChanged`（它把
    /// `live_session` 清成 `None`，这是历史路径的既有清零点）；M644 打开正在跑的会话是
    /// `LogAppended`（自带 `session`，会清掉这个寄存位、自己把身份落回来）。所以切回实时时
    /// 身份寄存在这儿，由紧随的那一次正文收走；取过即清，只有紧随其后的那一次生效。
    returning: Option<SessionId>,
    /// 正在后台读取的那一场（M587；`None` = 没有读取作业在跑）。
    ///
    /// 它只是**页面判据**（加载态画不画），不是「谁说了算」的判据：旧请求的结果该不该丢由
    /// host 的请求代次管（`host/logs_load.rs`）。写入口是 `LogSessionLoading`，清零点有三处：
    /// 正文到达（`LogLinesChanged`）、作业被作废（`LogSessionLoading(None)`）、实时行接管
    /// （`LogAppended` —— 见 `state/live.rs`）。
    loading: Option<SessionId>,
}

impl LogView {
    /// 正文现在是不是历史视图（`open_session` 读回来的那一场）。
    #[must_use]
    pub fn in_history(&self) -> bool {
        self.history
    }

    /// 被历史视图挡住的那一场（`None` = 没有会话在跑，或根本不在历史视图）。
    ///
    /// 多实例时返回挡位的**第一个**：进历史那一刻页面正在看的那一场（若当时有）；没有 watching
    /// 时就是启动最早的被挡场（`held` 的其余项按启动顺序追加）。页面用它把「实时那一场的结论」
    /// 挡在历史页外（见 `app/view/logs.rs` 的归属判据）。想判任意一场是否被挡用
    /// `LogView::holds`——那才是多槽语义。
    #[must_use]
    pub fn held(&self) -> Option<&str> {
        self.held.first().map(String::as_str)
    }

    /// 这一批实时行是不是必须挡在门外（属于被挡住的某一场）。
    pub(super) fn holds(&self, session: &str) -> bool {
        self.held.iter().any(|held| held.as_str() == session)
    }

    /// 这一场此刻是不是仍在跑（M644：按会话 id 键化，不按实例、也不按「最后一场」）。
    #[must_use]
    pub(super) fn is_live(&self, session: &str) -> bool {
        self.live.iter().any(|live| live == session)
    }

    /// 记下这一场在跑 / 收尾（M644）。
    ///
    /// 收尾只从**在跑集合**里退场：被挡住位照旧留着（尾巴行判据，见 [`held`](Self::held)）。
    /// 进场按首次见到它的顺序追加 → `live` 天然是**启动顺序**（旧→新）。
    pub(super) fn observe(&mut self, session: &str, running: bool) {
        if running {
            if !self.is_live(session) {
                self.live.push(session.to_string());
            }
        } else {
            self.live.retain(|live| live != session);
            self.seen.retain(|seen| seen != session);
        }
    }

    /// 这一场有没有给页面送过批次（M672：判「新局首批行」用）。
    #[must_use]
    pub(super) fn has_seen(&self, session: &str) -> bool {
        self.seen.iter().any(|seen| seen == session)
    }

    /// 记下这一场已经给页面送过批次。
    pub(super) fn mark_seen(&mut self, session: &str) {
        if !self.has_seen(session) {
            self.seen.push(session.to_string());
        }
    }

    /// 最近启动的仍在跑场（`launches` 顺序 = 启动顺序；M672 产品裁决③④）。
    #[must_use]
    pub(super) fn latest_live(&self) -> Option<&str> {
        self.live.last().map(String::as_str)
    }

    /// 把一场仍在跑的会话放进挡位（产品裁决②：看历史时新起的场也不许抢页）。
    pub(super) fn block(&mut self, session: &str) {
        self.hold(session);
    }

    /// 「回到实时那一场」的落点（M462 / M672）：被挡住的几场里**最近启动**且仍在跑的一场。
    ///
    /// 页面拿它当入口的**唯一**判据（`app/view/logs.rs` → `pages::Logs::back_to_live`）：`None`
    /// 就一个控件都不画。多场可选时按产品裁决④回**最近启动**的仍在跑场（`live` 是启动顺序）：
    /// 从后往前找第一场同时在 `held` 里的。所有被挡会话都收尾之后 [`held`](Self::held) 还留着、
    /// 这一位是 `None`，于是「点了没用」的入口不可能出现在界面上。
    #[must_use]
    pub fn live_return(&self) -> Option<&str> {
        if !self.history {
            return None;
        }
        self.live
            .iter()
            .rev()
            .find(|session| self.held.iter().any(|held| held == *session))
            .map(String::as_str)
    }

    /// 正在后台读取的那一场（M587；`None` = 页面该画正文，不该画加载态）。
    #[must_use]
    pub fn loading(&self) -> Option<&str> {
        self.loading.as_deref()
    }

    /// 记下「这一场的正文正在后台读」（M587）。
    fn note_loading(&mut self, session: SessionId) {
        self.loading = Some(session);
    }

    /// 读取作业落定（正文到达 / 被作废 / 实时行接管）：收起加载态。
    pub(super) fn settle_loading(&mut self) {
        self.loading = None;
    }

    /// 进历史视图：`watching` = 这一刻页面正在看的那一场（可能已经在 `live` 里）。
    ///
    /// 把**所有**在跑的会话挡进来（M644：以前只挡得了一场）：先 push `watching`，其余按
    /// `live` 的**启动顺序**（旧→新）。`held` 的顺序不再决定「回到实时」去哪一场——M672 起
    /// 那一位由 `live_return` 按最近启动的仍在跑场算。
    /// 已有的挡位**不清**：切到另一场历史会话时，正在跑的几场已经记在这儿了（忘了它们 = 下一拍
    /// 又把实时行续写进来）。
    fn enter(&mut self, watching: Option<&str>) {
        self.history = true;
        self.returning = None;
        // M672 r1：过期交接不许把页面从历史正文里拽走（P2-1）。
        self.handoff = None;
        if let Some(watching) = watching {
            self.hold(watching);
        }
        // 先拷一份 key：`hold` 要 `&mut self`，不能边迭代 `self.live` 边改 `self.held`。
        let live: Vec<SessionId> = self.live.clone();
        for session in &live {
            self.hold(session);
        }
    }

    /// 把一场**仍在跑**的会话放进挡位（已在挡位里就不重复）。
    pub(super) fn hold(&mut self, session: &str) {
        if self.is_live(session) && !self.holds(session) {
            self.held.push(session.to_string());
        }
    }

    /// 把一场收尾了的会话从挡位里放出来（用户点开它的整份正文时用；在跑集合不动）。
    fn release(&mut self, session: &str) {
        self.held.retain(|held| held.as_str() != session);
    }

    /// 记下「紧接着的那一次整份重读就是回到实时那一次」（M462）。
    ///
    /// 为什么不直接把 `live_session` 写好：`LogSessionOpened` 之后紧跟一条整份正文
    /// （历史路径是 `LogLinesChanged`，M644 的「打开正在跑的会话」是 `LogAppended`），
    /// 而 `LogLinesChanged` 的清零点（`live_session = None`）是历史路径的既有行为，动不得。
    /// 所以把身份**寄存**在这一位里，由那一次整份重读把它补回来——顺序对了，连点两下也是幂等的。
    pub(super) fn mark_returning(&mut self, session: SessionId) {
        self.returning = Some(session);
    }

    /// 取出寄存的身份（`LogLinesChanged` 用；取过就没了，所以只有紧随的那一次生效）。
    pub(super) fn take_returning(&mut self) -> Option<SessionId> {
        self.returning.take()
    }

    /// 寄存位过期（M644）：整份重读走 `LogAppended` 时身份由那一批自己落回来，寄存位不再需要。
    pub(super) fn settle_returning(&mut self) {
        self.returning = None;
    }

    /// 记下「页面发起交接的目标」（M672 产品裁决③）：只有实时视图收到收尾时才写。
    pub(super) fn expect_handoff(&mut self, session: SessionId) {
        self.handoff = Some(session);
    }

    /// 取走交接目标（取过即清；app 拿到后派发 `OpenLogSession`）。
    pub(super) fn take_handoff(&mut self) -> Option<SessionId> {
        self.handoff.take()
    }

    /// 单测用：看一眼寄存目标（不取走）。
    #[cfg(test)]
    pub(super) fn handoff_target(&self) -> Option<&str> {
        self.handoff.as_deref()
    }

    /// 目标场先结束了：把过期目标清掉，别让下一次 refresh 还去开它。
    pub(super) fn clear_handoff_if(&mut self, session: &str) {
        if self.handoff.as_deref() == Some(session) {
            self.handoff = None;
        }
    }

    /// 回实时视图（`true` = 刚才在历史视图里，调用方要把历史正文作废）。
    pub(super) fn leave(&mut self) -> bool {
        let was = self.history;
        self.history = false;
        self.held.clear();
        self.handoff = None;
        was
    }
}

impl AppState {
    /// `CoreEvent::LogSessionOpened`：会话的身份（M458）+ 视图归属（M459 / M644）。
    ///
    /// 打开的就是**正在跑那一场**时不算历史视图：它还在往自己身上写行，用户点回那一场等于
    /// 回实时视图——挡住它的行会把那一页冻在打开那一刻的快照上，再也长不出一行。
    /// M644：判断依据是**按会话 id 键化的在跑集合**，所以并跑的另一场（不是当前页、也不是被
    /// 挡住的那一场）同样认得出来，切过去就是它的实时正文，不会被当成历史会话。
    ///
    /// ## 身份当场落回去（M462）
    ///
    /// 以前这里只是 `leave()`，`live_session` 留给下一拍 `LogAppended` 补。加了「回到实时」入口
    /// 之后那条路要能**连点**：第二下的事件对到达时 `live_session` 若还是 `None`、`held` 已经清掉，
    /// 它就会被当成「又打开了一场历史会话」——`enter()` 重新置位历史视图，紧随的整份重读把正文
    /// 铺好，下一拍尾随却按「退历史视图」清行，用户看到正文突然只剩一行。
    /// 所以切回实时时把身份**寄存**给紧随的那一次整份重读（`mark_returning` → `replace_log_lines`
    /// / 打开在跑会话时的 `LogAppended`），第二下就走上面那条「已经是它」分支，幂等。
    pub(super) fn open_log_session(&mut self, session: SessionId) {
        let watching = self.live_session.take();
        if self.log_view.is_live(&session) {
            // 这一场仍在跑（当前页那一场 / 被挡住那一场 / 并跑的另一场）：切到它的实时正文。
            // 旧正文先作废——紧随的整份重读会立刻补上（M644：host 对未尾随的在跑会话发
            // `LogAppended`，正文可能与旧页面完全无关）。
            self.log_view.leave();
            self.log_view.mark_returning(session.clone());
            self.log_lines.clear();
        } else if self.log_view.holds(&session) {
            // 被挡住、但**已经收尾**的那一场：尾巴行仍留在挡位里，用户现在要看它的整份正文。
            // 只把它自己放出来；其他仍在跑的被挡会话继续挡（它们的「回到实时」入口还在）。
            self.log_view.release(&session);
        } else {
            // 历史会话：把**所有**在跑的会话挡进来（M644：以前只挡一场）。
            self.log_view.enter(watching.as_deref());
        }
        self.selected_session = Some(session);
    }

    /// `CoreEvent::LogLinesChanged`：正文整份换成历史读取的结果。
    ///
    /// 前两行与 M458 之前**逐字相同**（历史视图的保护不靠 `live_session`：`open_log_session`
    /// 已经把正在跑的那一场挪进 [`LogView`] 了）。既有的 mock 路径与用例依赖这条清零点。
    ///
    /// M462 只在其后**补**一句：这一次整份重读如果是「回到实时」那一次（`returning` 有值），
    /// 身份当场落回正在尾随那一场——清零点本身一行没动。
    ///
    /// M587：正文到达 = 后台读取落定，加载态收起（`LogSessionLoading(None)` 只收加载态、不动正文）。
    pub(super) fn replace_log_lines(&mut self, lines: Vec<LogLine>) {
        self.log_lines = lines;
        self.live_session = None;
        self.log_view.settle_loading();
        if let Some(session) = self.log_view.take_returning() {
            self.live_session = Some(session);
        }
    }

    /// `CoreEvent::LogSessionLoading`：后台读取的加载态（M587）。
    ///
    /// `Some(id)` 不只记一位标记：上一场的正文与结论**当场作废**。不这么做的话，那 3~4 秒里
    /// 页面会拿上一场的行冒充这一场（也正是 M580 复审报的那一屏）。结论一起清，是因为
    /// `DiagnosisReady` 与正文同一次读取发出——留着旧结论就是「新会话配旧诊断」。
    pub(super) fn log_loading(&mut self, session: Option<SessionId>) {
        match session {
            Some(session) => {
                self.log_lines.clear();
                self.diagnosis = None;
                self.log_view.note_loading(session);
            }
            None => self.log_view.settle_loading(),
        }
    }
}

#[cfg(test)]
#[path = "log_view_tests.rs"]
mod tests;
// M644：多实例并跑的槽位用例（拆文件守 400 行硬线）。
#[cfg(test)]
#[path = "log_view_slots_tests.rs"]
mod slots_tests;
