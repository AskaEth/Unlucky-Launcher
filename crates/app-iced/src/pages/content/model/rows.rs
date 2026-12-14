//! 内容库**结果行**的泵接线（M535）：哪一批结果、喂哪一个动词、退场行的数据从哪来。
//!
//! 从 `model.rs` 拆出来只为 400 行硬线（那个文件已贴着上限，拆法与 `items.rs` / `retry.rs` 同）。
//!
//! ## 三个分支，一处判据
//!
//! | 这一帧是什么 | 喂泵什么 | 用户看到 |
//! |---|---|---|
//! | 还没有任何一批结果（首屏 / 换条件后的加载态 / 失败态） | **不喂** | 那一屏画的是加载 / 空 / 失败面板，**不是行** |
//! | 批次身份变了 | [`motion::rows::reseed`] | 老行**当帧**消失，新行也当帧落到静息（一条腿都不建） |
//! | 批次身份没变、id 集合变了 | [`motion::rows::observe`] | 翻页追加走进场腿；少了一条走退场腿（钉原位） |
//!
//! ## 批次身份 = `ContentResults::query` **抹掉 `offset`**
//!
//! `ContentResults` 自带 `query`（「这份结果对应哪一份请求」，`presenter::dto::content.rs`），
//! 它就是「哪一批结果」的身份——它说的是**这批数据是怎么来的**，而 `AppState::content.query`
//! 说的是**正在要什么**（一提交就变，数据还没回来）。后者不能当判据，否则「刚点搜索、结果还没到」
//! 那一拍就会被判成新批次。
//!
//! `offset` 为什么**不**算身份：翻页是**累加**到同一个 `results.hits` 里的（`apply_content` 在
//! `offset > 0` 时 `extend`，并把 `current.query` 换成那一页的 query），所以第 2 页回来之后
//! 「同一批」的 `query.offset` 已经变成 20 了。把它算进身份，每点一次「加载更多」都会被判成
//! 「整批换掉」⇒ 追加的新行连进场腿都没有（而它正是判据①要看的那个动作）。抹掉之后，
//! 「同一份条件累计出来的那一条长列表」才是一个身份，翻页落在第三行那一档（id 集合变了）。
//!
//! ## 为什么需要一份线程局部的池子
//!
//! 退场腿还在跑的行**已经从模型里没了**（`results.hits` 是这一批的，浏览器不会留着上一批），
//! 而它还要被画出来 150 ms —— 数据得有人留着。`pages/download/model.rs` 的 `leaving` 从
//! `state.versions`（整份快照）里取回来；内容库没有那份「整份」，所以这里自己留一份
//! （与 `motion::content::PAINTED` 同一类线程局部：页面侧的「上一帧」记录，不跨线程也不跨进程）。
//!
//! 池子只认**泵这一帧还要画的 id**（`drawn`）：走完的行当场丢掉，不会越积越多。

use std::cell::RefCell;

use unlucky_presenter::dto::{ContentQuery, ContentResults};

use crate::app::components::motion;

use super::Hit;

thread_local! {
    /// 上一帧对过表的那一批（`None` = 还没对过表）。
    #[allow(clippy::missing_const_for_thread_local)]
    static LAST_BATCH: RefCell<Option<ContentQuery>> = const { RefCell::new(None) };
    /// 退场行的数据池：泵还在画、但已经不在这一批结果里的命中项（模块文档最后一段）。
    #[allow(clippy::missing_const_for_thread_local)]
    static POOL: RefCell<Vec<Hit>> = const { RefCell::new(Vec::new()) };
}

/// 一批结果的身份：`ContentResults::query` 抹掉 `offset`（理由见模块文档）。
fn batch_of(results: &ContentResults) -> ContentQuery {
    ContentQuery {
        offset: 0,
        ..results.query.clone()
    }
}

/// 把这一帧的结果喂给行轨道，返回**退场行**（泵还在画、这一批里已经没有的那些行）。
///
/// 三步：判批次 → 喂泵（`reseed` / `observe`）→ 退回场行并更新池子。
///
/// **幂等**：一帧内建两次模型（`pages/render.rs::render` 在换页过渡期会多画一棵退场幽灵）落到的状态逐位
/// 相同——`reseed` 是「空账 + 对表」、`observe` 有差分表、池子的重算只依赖 `drawn` 与这一批。
///
/// `results == None` = 这一屏没有行可画（加载 / 空 / 失败四态），**不动账**：不动账是刻意的，
/// 那一屏的列表根本没被画出来，此时喂一份空清单只会让泵排一堆看不见的退场腿（判据⑤要的
/// 「NONE 档零帧」与这里同一条口径：不该动的就不动）。
pub(super) fn leaving(results: Option<&ContentResults>, hits: &[Hit]) -> Vec<Hit> {
    let Some(results) = results else {
        return Vec::new();
    };
    let ids: Vec<&str> = hits.iter().map(|hit| hit.id.as_str()).collect();
    let batch = batch_of(results);
    let fresh = LAST_BATCH.with(|last| last.borrow().as_ref() != Some(&batch));
    if fresh {
        motion::rows::reseed(motion::rows::List::Results, &ids);
        LAST_BATCH.with(|last| *last.borrow_mut() = Some(batch));
    } else {
        motion::rows::observe(motion::rows::List::Results, &ids);
    }

    let drawn = motion::rows::drawn(motion::rows::List::Results);
    POOL.with(|pool| {
        let mut pool = pool.borrow_mut();
        // 这一批覆盖池子里的旧副本（同一个 id 以新数据为准），并把泵已经不要的行丢掉。
        pool.retain(|hit| !ids.contains(&hit.id.as_str()) && drawn.iter().any(|id| id == &hit.id));
        pool.extend(hits.iter().cloned());
        pool.iter()
            .filter(|hit| !ids.contains(&hit.id.as_str()))
            .cloned()
            .collect()
    })
}

/// 测试专用：把两条线程局部清回出厂态（`motion::reset` 管不到页面侧的记录）。
///
/// 用例之间共享线程（`libtest` 会复用），留着上一轮的批次身份会让「换了一批」与「同一批」两条
/// 判据互相串味——与 `motion::content::reset` 同一条理由。
#[cfg(test)]
pub(in crate::pages::content) fn reset() {
    LAST_BATCH.with(|last| *last.borrow_mut() = None);
    POOL.with(|pool| pool.borrow_mut().clear());
}
