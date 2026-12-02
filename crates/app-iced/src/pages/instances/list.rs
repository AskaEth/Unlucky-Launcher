//! 实例列表的**行序**与**增删动效**（M313）：键控列 + 逐行淡入淡出 / 高度收放 / 错位浮入。
//!
//! ## 这一层不写动效逻辑
//!
//! 「退场行钉原位 / 行高收到 0 / 进出一条时钟 / 未变行同一个状态盒」那四件事是 M305 做成的
//! **唯一入口**（`components/motion/rows.rs` + `motion/{reveal,fade}.rs` + `pump/rows.rs`）。
//! 本文件只做「泵给的这一帧怎么落到树上」，与下载页的 `pages/download/rows/list.rs` 同一条形状：
//!
//! | 要求 | 落点 |
//! |---|---|
//! | 删除项**淡出后**才真正移除 | 行序由泵给（`motion::rows::drawn(List::Instances)`），退场行还在序里 |
//! | **不许整表瞬间重排闪跳** | ①行序不动（退场行钉在原位）②高度逐帧收到 0（同行随之上滑） |
//! | 增删**只影响变化项** | 列是 `keyed::Column`（按 id 做连续匹配），没变的行 `Tree` 节点原样复用 |
//!
//! ## 一行为什么要套两层（与下载页同一条理由）
//!
//! 1. [`motion::revealed`]：裁切框高 = 行高 × 可见度，**内容仍按原行高排版**（否则半行高会让
//!    行内文字重排「沸腾」——`motion/reveal.rs` 的模块文档记的正是这条）；
//! 2. 收尾遮罩：一层与**行脚下那层**同色的 quad（`α = 1 − 可见度`）。实例列表坐在
//!    `MaterialLayer::Card` 的卡里（`list_column` 的 style），所以底色是 Card——取成 Canvas
//!    会让遮罩比卡面暗一档（下载页反过来：它的行坐在页画布上，见 M305 r1 P2-2）。
//!
//! 两层**恒定存在**（静息时裁切高 = 行高、遮罩不画），所以动画起止不会换掉树的形状。
//!
//! ## M519：一帧只算一遍（[`Drawn`]）
//!
//! 行源（泵序 + 过滤）与量行用的几何曾经在**同一帧里各算 2~3 次**：列头计数一次、画行一次、
//! 量滚动视口一次。200 行待机时那是每帧多出来的 ≈400 次 `String` 分配与 ≈120k 次字符比较
//! （M493 的口径）。现在两者都收进 [`Drawn`]：由 `instances/column.rs::list_column`（列表档）与
//! `instances.rs::tiles_body`（磁贴档）**每帧建一次**，再把它当参数往下传。
//! 判据：`instances/list/tests.rs::one_frame_builds_the_row_source_exactly_once`（计数器）。
//!
//! ## 行高从哪来（M519 起不再为量高造 `ListItem`）
//!
//! 行高仍是 `ListItem` 自己的几何（44 / 60 / 76），但**行数不再靠 `ListItem::lines()` 现数**：
//! 那一支要为 200 行造 200 个 `ListItem`（每个都带一次 `Route::Detail(id.clone())`）只为读回一个
//! 2 或 3。现在由 [`lines_of`] 从 `Row.overline.is_some()` 直接推，两者的对应关系由
//! `instances/list/tests.rs::the_derived_line_count_is_what_the_row_widget_says` 拿**真的**
//! `row_item(...).lines()` 逐项钉死。

use iced::widget::keyed;
use iced::{Element, Length};

use unlucky_design::elevation::MaterialLayer;

use crate::app::components::interaction::Interaction;
use crate::app::components::motion;
use crate::app::components::navigation::geometry::ListItemGeometry;
use crate::app::components::navigation::list_item::list_item;
use crate::theme::Ui;

use super::super::frame;
use super::super::model::{Instances, Row};
use super::super::Message;
use super::{is_selected, row_item, search};

#[cfg(test)]
mod tests;

/// 这一帧画哪些行 + 量行用的尺子（M519）：**一次构建、多处共用**。
///
/// 为什么是一个值而不是两个函数：行源与几何在「列头计数 / 搜索行命中数 / 画行 / 量视口」几处
/// 必须**逐位相同**（否则计数能对不上画出来的行、裁切线能切在字中间），而几处各自现算正是
/// M493 量到的每帧重复劳动。合成一个值之后，「这一帧的行」在整页里只有一份。
pub(super) struct Drawn<'a> {
    rows: Vec<&'a Row>,
    geometry: ListItemGeometry,
}

impl<'a> Drawn<'a> {
    /// 唯一的构建口：泵给的序 → 过滤 → 量行用的几何（**每帧一次**）。
    pub(super) fn new(ui: &Ui, block: &'a Instances, filter: &search::Filter) -> Self {
        Self {
            rows: drawn(block, filter),
            geometry: ListItemGeometry::of(ui),
        }
    }

    /// 这一帧画出来的行数（列头计数 / 命中数 / 视口预算都读它）。
    pub(super) fn len(&self) -> usize {
        self.rows.len()
    }

    /// 这一帧的行（泵给的序，已按关键词筛过）。两种摆放（键控列 / 网格）都从这里取。
    pub(super) fn rows(&self) -> &[&'a Row] {
        &self.rows
    }

    /// 量行用的几何（`ListItem` 的 44 / 60 / 76 三档）。
    pub(super) fn geometry(&self) -> ListItemGeometry {
        self.geometry
    }

    /// 这一行画出来的高度 = 组件几何 × 它自己的行数。
    fn height(&self, row: &Row) -> f32 {
        self.geometry.height(lines_of(row))
    }

    /// 按关键词**现建一份**：只给单测那条「拿一份行源量视口」用。
    ///
    /// 页面里没有这个形状——行源每帧只建一次，由 `column.rs::list_column` /
    /// `instances.rs::tiles_body` 建好递下来（那正是 M519 要的「一帧一遍」）。
    #[cfg(test)]
    pub(super) fn of(ui: &Ui, block: &'a Instances, query: &str) -> Self {
        Self::new(ui, block, &search::Filter::new(query))
    }
}

/// 行容器（键控列）：画哪些行、什么序，由 [`Drawn`] 说了算。
pub(super) fn column<'a>(
    ui: &'a Ui,
    block: &'a Instances,
    drawn: &Drawn<'a>,
    forced: Option<Interaction>,
) -> Element<'a, Message> {
    let mut cells = keyed::Column::new().width(Length::Fill);
    for &row in drawn.rows() {
        let id = row.id.as_str();
        let item = row_item(row, is_selected(block, row), forced);
        // 行高**只从组件自己的几何来**（行数由 `lines_of` 从 `Row.overline` 推：M519 之前这里要造
        // 一个 `ListItem` 才数得出来，一帧 200 个）。
        let height = drawn.height(row);
        // M468：切视图那一拍正文整块幕布在盖着 ⇒ 行采样给静息（两层幕布不许同时存在，
        // 判据只有 `motion::content::row_frame` 一处）。高度与偏移跟着一起归位：
        // 那一段里的淡入由整块幕布负责，行不该再自己收高 / 上滑。
        let sample = motion::content::row_frame(motion::rows::List::Instances, id);
        let visibility = sample.visibility.clamp(0.0, 1.0);
        // 收尾遮罩：与卡片同色的 quad，α = 1 − 可见度。静息（1.0）时**不画**（`None`），
        // 于是末帧与静息逐像素相同（见模块文档「一行为什么要套两层」）。
        let veil = (visibility < 1.0).then(|| {
            let under = ui.layer(MaterialLayer::Card);
            iced::Color {
                a: (1.0 - visibility).clamp(0.0, 1.0),
                ..under
            }
        });
        cells = cells.push(
            motion::rows::key(id),
            motion::revealed(
                list_item(ui, item),
                height * visibility,
                height,
                sample.offset,
                veil,
            ),
        );
    }
    // 取样口（M455 的「画了几行」/ M457 的「筛过之后还剩几行」）**不在这里**：M457 起改由
    // `column.rs::list_column` 记——那一处每次都被调用，而本函数在「一个都不命中」时
    // 根本不进树（空态替掉了整列），取样会停在上一次渲染的值上（假绿）。
    cells.into()
}

/// 列表滚动视口的**定高**（M357 / P2-2）：正文可用高 − 卡片内距 − 列头 − 卡片底部内缩，
/// 再按整行取整。
///
/// 列头 = 上内边距 `Space::X3` + 标签行（`LabelMedium` 行高）+ 下 `Space::X1`（见
/// `column.rs::list_column` 里那个 `head` 容器）。**改列头结构要同步 [`HEAD_HEIGHT`]。**
///
/// M594：卡片的上/左/右内距从 0 改成 `card_padding`（16，见 `column.rs::list_column` 的
/// `container`）。上内距要在这里扣掉，否则定高的滚动区会把卡片底边顶出去 16px——代价是
/// 可视区少一行（1180×900 上 9 → 8 行，880×560 上仍是 3 行：192 / 60 还是整三行）。
pub(super) fn viewport_height(ui: &Ui, drawn: &Drawn<'_>, body_height: f32) -> f32 {
    // M457：卡里多了一条搜索行（`search::row_height` = 56 + 4 = 60），可视区也跟着少一行。
    // 减在这里而不是在调用方：`body_height` 仍是「卡片拿到的高度」这一个口径，且行节奏
    // 60 与 `ListItem` 两行档同值 ⇒ 少一层整行，裁切线不落在字中间。
    let room = body_height
        - ui.metrics().card_padding
        - HEAD_HEIGHT
        - ui.space(super::LIST_BOTTOM_INSET)
        - super::search::row_height(ui);
    whole_rows_height(ui, drawn, room)
}

/// 列表列头（`All instances` 那行）的高度：12 + 16（`LabelMedium` 行高）+ 4 = **32**。
const HEAD_HEIGHT: f32 = 32.0;

/// 这一帧画出来的行，按**真实行高**累加、装进 `room` 的整行高度之和（M357 / P2-2）。
///
/// 与 [`column`](fn@column) 读同一份 [`Drawn`]（同一份行序、同一个 `ListItemGeometry`）：
/// 调用方拿这个数当滚动视口的**定高**（`Length::Fixed`），于是裁切线永远落在两行之间，
/// 不会切在某一行的字中间。行距是 `ROW_SPACING`（当前 `None` = 0），所以节距就是行高本身，
/// 不另加一项。
///
/// 为什么不是「一条常数节距取整」（版本管理页那种 `ROW_PITCH`）：这里的行高随行数分 44 / 60 / 76
/// 三档（`ListItemGeometry`），用 60 取整会把一条 76 的行切掉 16px。
fn whole_rows_height(ui: &Ui, drawn: &Drawn<'_>, room: f32) -> f32 {
    let spacing = super::ROW_SPACING.map_or(0.0, |space| ui.space(space));
    let heights = drawn
        .rows()
        .iter()
        .flat_map(|&row| [drawn.height(row), spacing]);

    frame::whole_rows_by(room, heights)
}

/// 这一行的 `ListItem` 会画几行：**主文本 + 副文案**恒有（`row_item` 的 `.supporting(…)`），
/// 只差 overline（`Row.overline` 有值时多一行——M656 起它装来源角标，空闲的非本启动器行也占）。
///
/// M519：几何要的这个数不再靠造一个 `ListItem` 来读 `lines()`（见模块文档「行高从哪来」）。
/// 它与 `ListItem::lines()` 的对应关系由 `instances/list/tests.rs` 的
/// `the_derived_line_count_is_what_the_row_widget_says` 钉着——改 `row_item` 的槽位要一起看这条。
fn lines_of(row: &Row) -> usize {
    2 + usize::from(row.overline.is_some())
}

/// 这一帧要画的行（泵给的序；泵没被喂过清单时退回模型自己的顺序，理由见 [`column`](fn@column) 的旧注释：
/// 演示模型 / 单测 / 将来某个新入口忘了接线时，泵一条都给不出，列表会整块空掉）。
///
/// M455 起也是网格（`instances/grid.rs`）的行源：两种摆放**同一份序**，于是「切视图」不会换一批行。
///
/// **M519：只由 [`Drawn::new`] 调，一帧一次**。改前它被「列头计数 / 画行 / 量视口」各调一次，
/// 每调一次都要把泵给的 200 个 id 重新克隆一遍、把 200 个名字重新降一遍小写。
pub(super) fn drawn<'a>(block: &'a Instances, filter: &search::Filter) -> Vec<&'a Row> {
    #[cfg(test)]
    note_call();
    let pumped = motion::rows::drawn(motion::rows::List::Instances);
    let ids: Vec<String> = if pumped.is_empty() {
        block.rows.iter().map(|row| row.id.clone()).collect()
    } else {
        pumped
    };

    // 数据池 = 在册 + 退场。找不到就跳过（快照里连这条实例都没了：没有数据可画）。
    ids.iter()
        .filter_map(|id| {
            block
                .rows
                .iter()
                .chain(block.leaving.iter())
                .find(|row| &row.id == id)
        })
        // **M457：过滤就在这一处**。两种摆放（本文件的键控列、`grid.rs` 的网格）都从
        // `drawn` 取行，所以「列表生效、磁贴没生效」在结构上不可能——除非有人绕开它另取行源。
        // M519：needle 的 `trim` + `to_lowercase` 只做一次（`search::Filter`），每行只查一次。
        // M646：`hit` 同时看名字与来源（两个条件 AND），所以「按来源筛」也只有这一处判据。
        //
        // 注：被筛掉的行**不进**增删动效（它们不是被删了，只是暂时不显示）；退场行也一样
        // 跟着条件走，否则「搜了词还飘着一条正在淡出的行」会让人以为过滤没生效。
        .filter(|row| filter.hit(row))
        .collect()
}

// ---------------------------------------------------------------- 判据取样口（M519）

// 这一帧 [`drawn`] 被调了几次。**线程局部**：用例并行跑（`grid.rs` 的 `LAST` 是同一个教训）。
#[cfg(test)]
thread_local! {
    static CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn note_call() {
    CALLS.with(|cell| cell.set(cell.get() + 1));
}

/// 把计数清零（用例在**这次渲染之前**调）。
#[cfg(test)]
pub fn forget_calls() {
    CALLS.with(|cell| cell.set(0));
}

/// 自上次 [`forget_calls`] 以来 [`drawn`] 跑了几次（一次列表构建必须恰好 **1**）。
#[cfg(test)]
#[must_use]
pub fn calls() -> usize {
    CALLS.with(std::cell::Cell::get)
}
