//! 内容库页的状态（M734：从 `dto/content.rs` 拆出，那个文件已贴 400 行硬线）。
//!
//! 拆法是最小搬移：`ContentState` 连同它的 `Default` 与五个方法原样搬到这里，
//! `dto/content.rs` 只保留 `mod state; pub use state::ContentState;`，对外路径不变。

use super::{ContentDetail, ContentFailure, ContentQuery, ContentResults};

/// 内容库页的状态（M109）：**检索条件 + 最近一批结果 + 请求态**。
///
/// 条件为什么也存在这里：页面层不持有业务状态是老纪律（同 `download_query`）；换页只挪游标、
/// 条件只有一份，才不会出现「筛选条说的是 A、列表画的是 B」。
#[derive(Debug, Clone, PartialEq)]
pub struct ContentState {
    /// 当前检索条件（游标也在里面：换页就是换一份 `query`）
    pub query: ContentQuery,
    /// 最近一批结果（`None` = 还没拉过）
    pub results: Option<ContentResults>,
    /// 有请求在飞（页面画加载态的依据；命中项只由事件写进来，不做乐观回显）
    pub pending: bool,
    /// 最近一次失败（`None` = 没失败）。M162 起带**大类**，「没联网」不再是普通失败。
    pub failed: Option<ContentFailure>,
    /// **最近一页**是否装满（`hits.len() >= limit`）。
    ///
    /// 为什么不是「累计条数够一页」：分页是**累加**到 `results.hits` 里的，累计值在第 2 页之后
    /// 必然 ≥ limit ⇒ 用累计判会得到「has_more 恒真」：加载更多永不消失、「没有更多了」在真实
    /// 翻页路径上不可达，而且每点一次白发一次网络请求（复审 P1-2）。所以这一位单独记。
    pub last_page_filled: bool,
    /// 选中项目的详情（M162：`LoadContentDetail` 的结果；`None` = 还没拉过）
    pub detail: Option<Box<ContentDetail>>,
    /// 详情请求在飞（哪个项目：迟到结果靠它判「还算不算当前这次」）
    pub detail_pending: bool,
    /// 在飞的那次详情请求的项目 id（`None` = 没有在飞）
    pub detail_requested: Option<String>,
    /// 最近一次详情请求的失败
    pub detail_failed: Option<ContentFailure>,
}

impl Default for ContentState {
    fn default() -> Self {
        Self {
            query: ContentQuery::first(crate::dto::ContentKind::Mod),
            results: None,
            pending: false,
            failed: None,
            last_page_filled: false,
            detail: None,
            detail_pending: false,
            detail_requested: None,
            detail_failed: None,
        }
    }
}

impl ContentState {
    /// 进「详情请求在飞」态并清掉上一条（换选中项时调）。
    pub fn request_detail(&mut self, project: &str) {
        if self
            .detail
            .as_ref()
            .is_some_and(|detail| detail.project != project)
        {
            self.detail = None;
        }
        self.detail_pending = true;
        self.detail_requested = Some(project.to_string());
        self.detail_failed = None;
    }

    /// 详情落地：**只接受当前这次请求的结果**（迟到的、别的项目的一律丢掉）。
    ///
    /// 场景：选中 A（请求发出）→ 立刻切到 B（又发一条）→ A 的结果后到。没有这道闸门的话，
    /// A 的版本列表会画在 B 的详情面板下，A 的失败也会被当成本次失败（r1 P2-3）。
    pub fn apply_detail(&mut self, project: &str, detail: ContentDetail) {
        if !self.accepts_detail(project) || detail.project != project {
            return;
        }
        self.detail_pending = false;
        self.detail_requested = None;
        self.detail_failed = None;
        self.detail = Some(Box::new(detail));
    }

    /// 详情失败：同样只看当前这次请求。
    pub fn fail_detail(&mut self, project: &str, failure: ContentFailure) {
        if !self.accepts_detail(project) {
            return;
        }
        self.detail_pending = false;
        self.detail_requested = None;
        self.detail_failed = Some(failure);
    }

    /// 这条详情结果还算当前这次吗（`false` = 迟到 / 用户已经换了选中项）。
    #[must_use]
    pub fn accepts_detail(&self, project: &str) -> bool {
        self.detail_requested.as_deref() == Some(project)
    }

    /// 这批结果还算当前条件吗（`false` = 迟到的事件，丢掉，不许覆盖新的筛选结果）。
    #[must_use]
    pub fn accepts(&self, results: &ContentResults) -> bool {
        results.query.same_filters(&self.query)
    }
}
