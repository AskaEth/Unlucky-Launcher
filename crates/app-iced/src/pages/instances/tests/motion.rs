//! 实例列表增删动效的**页面侧**判据（M313）：只影响变化项、退场行还在列里、接线没被悄悄摘掉。
//!
//! 动效的算术（差分 / 时钟 / 错位 / 到期）在 `components/motion/tests/{rows,theme,content}.rs`；这里管的是
//! **页面怎么把采样结果接到树上**——那正是「动效把重排成本乘上帧数」这个风险所在。
//!
//! ## 变异账（T41：只改一处 ⇒ 期望红在哪条用例哪句断言）
//!
//! | 变异（只改这一处） | 期望红在哪 |
//! |---|---|
//! | `pages/instances/list.rs` 把 `keyed::Column` 换回 `Column`（按**下标**比对） | `inserting_a_row_keeps_every_unchanged_rows_node`（a/b/c 的树节点会全换一遍） |
//! | `pages/instances/list.rs` 把 `motion::rows::key(id)` 改成常量 `0`（key 恒等） | 同一条用例（新行会顶掉 a 的节点） |
//! | `pages/instances/list.rs` 里不再按 `motion::rows::drawn(List::Instances)` 取行（改回遍历 `blocks.rows`） | `the_list_is_fed_by_the_pump_and_the_page_observes_it` 的源码断言 + `a_removed_row_is_still_in_the_column_while_it_fades`（退场行当拍消失） |
//! | `pages/instances/list.rs` 的遮罩底色从 `MaterialLayer::Card` 改成 `Canvas` | `the_list_is_fed_by_the_pump_and_the_page_observes_it` 的遮罩底色断言 |
//! | `app/view.rs::model` 里删掉 `motion::rows::observe(List::Instances, …)`（默认模板） | `app/state/refresh/tests.rs::deleting_an_instance_keeps_its_row_alive_through_refresh_view`（真 `refresh_view → view::model`；泵不再认下新清单 ⇒ `drawn` 里没有 `gone`。M649 起这条不再按源码字面量守——`model()` 搬进子模块也不误红） |
//!
//! ## M468 的正文幕布也在这里（页头不进幕布那条分界线）
//!
//! | 变异（只改这一处） | 期望红在哪 |
//! |---|---|
//! | `pages/instances.rs` 的 `frame::page(.., veiled body)` 改回裸 `body`，幕布搬到 `pages/mod.rs::render` 套整页（= M463 的形状） | `the_curtain_wraps_the_body_argument_and_nothing_else`（instances 里找不到那一句 + `pages/mod.rs` 里**不许**出现幕布） |
//! | `pages/instances.rs` 把 `sample` 挪到 `let body = …` 之后 | 同一条（顺序：格子要读同一帧的 `covering`） |
//! | `pages/instances/grid.rs` 或 `list.rs` 的 `content::row_frame` 改回 `motion::rows::frame` | `the_per_cell_curtain_is_switched_off_by_structure`（两层幕布同时画 = 透明度相乘） |
//! | `pages/frame.rs` 把页头塞进 `body` 那一层（`container(column![bar, body])`） | `the_header_is_a_sibling_of_the_body` |
//! | `pages/instances/grid.rs::View::layout_key` 两个视图都返回同一档 | `the_page_maps_both_views_to_distinct_layouts`（切视图判不出来） |

use std::any::Any;

use iced::advanced::widget::{tree, Tree};
use iced::Element;
use unlucky_design::color::SchemeFlavor;
use unlucky_design::motion::MotionScale;
use unlucky_design::typography::Platform;

use crate::app::components::motion;
use crate::pages::instances::list;
use crate::pages::instances::search;
use crate::pages::model::{Instances, Row, ScanPhase};
use crate::theme::{Families, Ui};

/// 与本页其余用例同一个配色口径（浅色 + Windows 字体栈）。
fn ui() -> Ui {
    Ui::with_platform(
        SchemeFlavor::Light,
        Platform::Windows,
        Families {
            text: "Segoe UI",
            display: "Segoe UI",
            mono: "Consolas",
        },
    )
}

fn row(id: &str) -> Row {
    Row {
        id: id.to_string(),
        name: format!("实例 {id}"),
        supporting: "1.20.4 · Fabric 0.16.5".to_string(),
        overline: None,
        source: unlucky_presenter::dto::InstanceSource::Configured,
    }
}

fn model(ids: &[&str]) -> Instances {
    Instances {
        rows: ids.iter().map(|id| row(id)).collect(),
        detail: None,
        scan: ScanPhase::Ready,
        rescan_pending: false,
        leaving: Vec::new(),
    }
}

/// 一行子树的**状态盒指针**（复用 = 同一个 `Box`，重建 = 换一个）——与下载页同一条可观测形态。
fn identity(tree: &Tree) -> Option<*const dyn Any> {
    match &tree.state {
        tree::State::Some(state) => Some(state.as_ref() as *const dyn Any),
        tree::State::None => tree.children.iter().find_map(identity),
    }
}

/// 按当前泵状态构建**键控列**（与页面走同一个函数）。
fn column_of<'a>(ui: &'a Ui, block: &'a Instances) -> Element<'a, crate::pages::Message> {
    // M519：行源现在由调用方 build 一次递进来（页面里是 `column.rs::list_column` 那一处）。
    let filter = search::Filter::new("");
    let drawn = list::Drawn::new(ui, block, &filter);
    list::column(ui, block, &drawn, None)
}

/// **插一行在前头，a/b/c 的树节点一个都不许重建**（=「未变行是同一个状态盒」）。
///
/// 抓得住：键控列换成普通 `Column`（按下标比对 ⇒ a 会去对新建那一行的状态）；或 key 不再由
/// id 决定（新行顶掉别人的状态盒）。
/// 抓不住：帧内的布局成本（逐行重排一次是 iced 自己的布局算法，不在这条用例范围）。
#[test]
fn inserting_a_row_keeps_every_unchanged_rows_node() {
    motion::reset();
    motion::configure_for_test(MotionScale::STANDARD, None);
    let ui = ui();

    motion::rows::observe(motion::rows::List::Instances, &["a", "b", "c"]);
    let before = model(&["a", "b", "c"]);
    let mut live = Tree::new(column_of(&ui, &before).as_widget());
    let states: Vec<_> = live.children.iter().filter_map(identity).collect();
    assert_eq!(states.len(), 3, "前提：三行三个状态盒");

    assert!(motion::rows::observe(
        motion::rows::List::Instances,
        &["x", "a", "b", "c"]
    ));
    let after = model(&["x", "a", "b", "c"]);
    assert_eq!(
        motion::rows::drawn(motion::rows::List::Instances),
        vec!["x", "a", "b", "c"],
        "新行必须落在它该在的位置（不是追加到末尾）"
    );
    live.diff(column_of(&ui, &after).as_widget());
    let states_after: Vec<_> = live.children.iter().filter_map(identity).collect();
    assert_eq!(states_after.len(), 4);

    for (offset, id) in ["a", "b", "c"].iter().enumerate() {
        assert!(
            std::ptr::eq(states_after[offset + 1], states[offset]),
            "{id} 的树节点被重建了：键控列没生效（下标比对会让整表都换一遍）"
        );
    }
    assert!(
        !states
            .iter()
            .any(|state| std::ptr::eq(*state, states_after[0])),
        "新行的节点不该复用任何旧行的状态盒"
    );
    motion::reset();
}

/// 删一行时，**退场那一行还在列里**（淡出没走完），且它占的是原来的位置。
///
/// 抓得住：把「画哪些行」改回遍历 `block.rows`（退场行当拍消失 = 闪跳）；或把 `leaving`
/// 数据池摘掉（那一行只剩空壳，节点数量对不上）。
/// 抓不住：淡出**看起来**怎么样（那要出图）；也**不在这里**跑时间轴——「退场走完才真移除」
/// 是泵的算术，判据在 `components/motion/tests/rows.rs`（页面层不许碰时长 / 时间轴，
/// 见 `app/subscription.rs::pages_cannot_reach_for_a_duration`）。
#[test]
fn a_removed_row_is_still_in_the_column_while_it_fades() {
    motion::reset();
    motion::configure_for_test(MotionScale::STANDARD, None);
    let ui = ui();

    motion::rows::observe(motion::rows::List::Instances, &["a", "b", "c"]);
    let before = model(&["a", "b", "c"]);
    let mut live = Tree::new(column_of(&ui, &before).as_widget());
    assert_eq!(live.children.len(), 3);

    // 删掉 b：模型里它没了，退场池里还有它（`app/view.rs::model` 就是这么填的）。
    assert!(motion::rows::observe(
        motion::rows::List::Instances,
        &["a", "c"]
    ));
    let mut after = model(&["a", "c"]);
    after.leaving = vec![row("b")];
    assert_eq!(
        motion::rows::drawn(motion::rows::List::Instances),
        vec!["a", "b", "c"],
        "退场行必须钉在原位"
    );
    live.diff(column_of(&ui, &after).as_widget());
    assert_eq!(
        live.children.len(),
        3,
        "淡出没走完时这一行还在（不是当拍消失）"
    );
    motion::reset();
}

/// **接线**：行序来自泵、列是键控列、一层裁切 + Card 色的收尾遮罩；页面在 update 侧观察清单。
///
/// 抓得住：把上面任何一处摘掉（改回遍历模型 / 换普通列 / 去掉 `revealed` / 底色取成画布）——
/// `pages/instances/list.rs` 里那一段就不在了。
/// 抓不住：这些接线**画出来**对不对（行为由上面两条 + 出图守）。
///
/// **M649**：`app/view.rs::model` 的观察点不再用 `include_str!` + 字面量扫源码。那条断言只认得
/// 「`observe` / `drawn` 恰好写在哪个文件」，`model()` 一拆子模块就误红；它守的接线（观察点就在
/// 产品唯一的「快照 → 视图模型」转换里）现在由 `app/state/refresh/tests.rs` 的
/// `deleting_an_instance_keeps_its_row_alive_through_refresh_view` **从行为上**接住：跑真
/// `refresh_view`，删一条实例后泵里必须还有它（`observe` 被摘 ⇒ `drawn` 里没有它，当场红）。
/// 抓不住的增量：`model()` 里那次 `rows::drawn` 的**过滤**（搜索把某行藏起来时的退场池）没有
/// 独立行为用例；删掉它只有上面那条用例的「删实例」路径会由 `carry_leaving_rows` 兜住。
#[test]
fn the_list_is_fed_by_the_pump_and_the_page_observes_it() {
    let page = include_str!("../list.rs");
    for needle in [
        "motion::rows::drawn(motion::rows::List::Instances)",
        // M468：逐格采样改走 `content::row_frame`（唯一采样口：整块幕布盖着时给静息）。
        "motion::content::row_frame(motion::rows::List::Instances",
        "motion::rows::key(id)",
        "keyed::Column::new()",
        "motion::revealed(",
        "block.leaving",
        // 实例行坐在 `MaterialLayer::Card` 的卡里（遮罩底色必须与脚下那层同色）
        "ui.layer(MaterialLayer::Card)",
    ] {
        assert!(
            page.contains(needle),
            "`pages/instances/list.rs` 里少了 `{needle}`：列表动效接线被摘掉了"
        );
    }
}

// ---------------------------------------------------------------- M468：正文幕布只包正文

/// 幕布包的是 `body` 形参，而且**只**包它（页头不进那棵树）。
///
/// 抓得住：M463 的形状（幕布套在 `pages/render.rs::render` 的整页上 ⇒ 用户刚点的 chip 自己消失一帧）。
/// 抓不住：画出来对不对——那是 `DevDocs/artifacts/m468/` 的逐帧像素比对（页头带差别像素 = 0）。
///
/// **M530 的指向**：整页建树（`render` / `body`）从 `pages/mod.rs` 搬去了 `pages/render.rs`，
/// 这条反向断言的 subject 跟着搬家——留在 `mod.rs` 的话那边已经一行实现都没有，`!contains(..)`
/// 会变成**恒真**（真出事时一声不响）。断言条件与两个 needle 一字未改。
#[test]
fn the_curtain_wraps_the_body_argument_and_nothing_else() {
    let page = include_str!("../../instances.rs");
    for needle in [
        // ①采样口在页面里（每帧一次，且在建正文**之前**：格子读同一帧的 `covering`）。
        "let veil = motion::content::sample(view.layout_key());",
        // ②幕布包的是 `body` 实参，页头 `header` 是另一个实参。
        "frame::page(ui, metrics, header, motion::content::veil(ui, body, veil))",
    ] {
        assert!(
            page.contains(needle),
            "`pages/instances.rs` 里少了 `{needle}`：正文幕布只包正文这条结构没了"
        );
    }
    let sampled = page.find("motion::content::sample").expect("采样口");
    let built = page.find("let body = match view.mode").expect("正文建树");
    assert!(
        sampled < built,
        "采样必须在建正文之前：格子（`grid.rs` / `list.rs`）要读同一帧的 `covering` 位"
    );

    // 反向：整页建树那一层**不许**碰幕布（M463 就是在这里把页头也包进去的）。
    let render = include_str!("../../render.rs");
    for forbidden in ["content::veil", "content::sample"] {
        assert!(
            !render.contains(forbidden),
            "`pages/render.rs` 里出现了 `{forbidden}`：幕布又被套到整页上了（页头会跟着消失一帧）"
        );
    }
}

/// 页头与正文在 `frame::page` 里是**兄弟节点**（这是「页头进不了幕布」的结构原因）。
///
/// 抓得住：有人把页头塞进正文那一层（`container(column![bar, body])`），页面这边再想「只包正文」
/// 就没得包了。抓不住：页头的**几何**（高度由 `metrics` 说，不由这里说）。
#[test]
fn the_header_is_a_sibling_of_the_body() {
    let frame = include_str!("../../frame.rs");
    for needle in [
        "let bar = header_bar(ui, metrics, header);",
        "column![bar, content]",
    ] {
        assert!(
            frame.contains(needle),
            "`pages/frame.rs` 里少了 `{needle}`：页头与正文不再是兄弟节点"
        );
    }
}

/// 逐格幕布由**结构**让位（不是两个参数碰巧配成一样）：整块盖着时 `row_frame` 给静息。
///
/// 抓得住：两个画格子的文件里有一处改回 `motion::rows::frame`（同一格会被两层幕布叠住 ⇒
/// 内容透明度变成两个进度的乘积，中途掉到 25%）。抓不住：`row_frame` 自己的判据（那是
/// `components/motion/tests/content.rs` 的 `one_curtain_only_the_block_silences_the_cell_track`）。
#[test]
fn the_per_cell_curtain_is_switched_off_by_structure() {
    for (name, source) in [
        ("grid.rs", include_str!("../grid.rs")),
        ("list.rs", include_str!("../list.rs")),
    ] {
        assert!(
            source.contains("motion::content::row_frame(motion::rows::List::Instances"),
            "`pages/instances/{name}` 里没走 `content::row_frame`：两层幕布会同时画"
        );
        assert!(
            !source.contains("motion::rows::frame(motion::rows::List::Instances"),
            "`pages/instances/{name}` 里还有一处直连 `motion::rows::frame`：绕过了「一层幕布」的判据"
        );
    }
}

/// 两个视图必须映射到**两个不同的档**（同档 ⇒ 「切视图」判不出来，幕布永不出现）。
#[test]
fn the_page_maps_both_views_to_distinct_layouts() {
    use unlucky_presenter::prefs::{InstanceView, TileSize};

    let of = |mode| crate::pages::instances::ViewMode {
        mode,
        tile_size: TileSize::Medium,
        query: "",
        source: None,
        isolation: None,
        busy: false,
        notices: &[],
    };
    assert_eq!(
        of(InstanceView::List).layout_key(),
        motion::content::Layout::List
    );
    assert_eq!(
        of(InstanceView::Tiles).layout_key(),
        motion::content::Layout::Tiles
    );
    assert_ne!(
        of(InstanceView::List).layout_key(),
        of(InstanceView::Tiles).layout_key(),
        "两个视图必须是两个档：同档 ⇒ 切视图判不出来"
    );
}
