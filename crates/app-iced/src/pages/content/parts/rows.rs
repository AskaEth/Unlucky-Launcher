//! 结果行的**行序**与**增删动效**（M535）：键控列 + 逐行淡入淡出 / 高度收放 / 错位浮入。
//!
//! 从 `parts.rs` 拆出来只为 400 行硬线（那个文件已贴着上限）。
//!
//! ## 三条要求与落点（与下载页 `pages/download/rows/list.rs` 同一套，一字不改地照抄形状）
//!
//! | 要求 | 落点 |
//! |---|---|
//! | 删除项**淡出后**才真正移除 | 行序由泵给（[`motion::rows::drawn`]），退场行还在序里、可见度一路走 0 |
//! | **不许整表瞬间重排闪跳** | ①行序不动（退场行钉在原位）②高度逐帧收到 0，下面那些行是滑上来的 |
//! | 增删**只影响变化项** | 列是 `keyed::Column`（按 id 做连续匹配），没变的行 `Tree` 节点原样复用 |
//!
//! ## 为什么是键控列
//!
//! iced 的 `Column` 按**下标**比对子节点：在第 3 行前面插一行，第 3 行起的子树全部错位重对一遍
//! （hover / 焦点 / 滚动锚点都跟着串台）。`keyed::Column` 用 key（= 项目 id，[`motion::rows::key`]）
//! 做连续匹配，没变的 id 直接命中同一个 `Tree` 节点 —— 这才谈得上「只影响变化项」。
//!
//! ## 一行为什么套一层 `revealed`
//!
//! 裁切框高 = `行高 × 可见度`，内容仍按 `行高` 排版（否则半行高会让行内文字重排「沸腾」，
//! `motion/clip.rs` 与 `motion/reveal.rs` 的模块文档记的正是这条）。这层**恒定存在**（静息时
//! 裁切高 = 内容高），所以动画起止不会换掉树的形状 —— `Tree::diff` 按 widget tag 判等，只在动画
//! 期间才套一层的话，两侧会各重建一次子树，页面内的滚动位置 / 焦点会被重置。
//!
//! ## 遮罩底色取画布层
//!
//! 结果行坐下来的是**页面画布**（`list_item` 静息 `fill = None`，脚下是 `frame::page` 的 Canvas），
//! 不是卡片面。取成 Card（`SurfaceContainerLow`）会让遮罩比底色亮一档（下载页 M305 r1 P2-2 的
//! 实测：深色档 tone 6 vs 10 会露馅）。静息帧（可见度 1）**一个 quad 都不画**。
//!
//! ## 行距为什么不跟着退场行收
//!
//! 行距走 `keyed::Column::spacing`（与改造前同一个 `ROW_GAP`，静息逐像素不变），所以退场行收到 0 高
//! 之后、被删掉的那一帧，下面那些行还会上移**一个行距**（4px）。下载页把那一档做掉的办法是「行距
//! 归零、把它折进行内容里」，代价是列表末尾多一个行距（静息像素会变）。本页选**不动静息像素**：
//! 4px 的收尾台阶登记在报告里，没有把它说成「零台阶」。

use iced::widget::keyed;
use iced::{Element, Length, Padding};

use unlucky_design::elevation::MaterialLayer;
use unlucky_design::spacing::Space;

use crate::app::components::motion;
use crate::app::components::navigation::geometry::ListItemGeometry;
use crate::app::components::navigation::list_item::{list_item, ListItem};
use crate::theme::Ui;

use super::super::model::{Content, Hit};
use super::super::Message as ContentMessage;
use super::{intent, kind_icon, ROW_GAP};
use crate::pages::Message as PageMessage;

/// 结果行的**整行节距**（M357 / P2-2）：每张结果卡按 `ListItem` 自己的几何量出来的高，加上行距
/// [`ROW_GAP`]。外层滚动区据此按整行取高（`frame::whole_rows_by`），于是 880×560 的裁切线落在
/// 卡片之间，而不是切在第 2 张卡的首行字中间。
///
/// 为什么不能像版本管理页那样用一条常数节距：结果卡的高度随 `ListItem` 的行数档
/// （`overline` + 标题 + 副标题 = 三行档 76，只有标题时是两行档 60）变。
///
/// **读的是真值（`model.hits`），不是泵的画序**：这个数算的是「整行视口」，退场行那 150 ms 里
/// 让视口跟着它一起缩，滚动条会自己跳一下；而 `hits` 就是视口最终要装下的那份内容。
pub(in crate::pages::content) fn row_pitches<'a>(
    ui: &'a Ui,
    model: &'a Content,
) -> impl Iterator<Item = f32> + 'a {
    let gap = ui.space(ROW_GAP);
    model.hits.iter().flat_map(move |hit| {
        let (_, height) = row_item(ui, model, hit);
        [height, gap]
    })
}

/// 结果行的**键控列**（不套滚动区：单测要直接拿这一层去 `Tree::diff` 验节点复用）。
///
/// 画哪些行、什么序由泵说了算（退场行还钉在原位）。但泵没被喂过任何清单时（演示数据、单测直接
/// 构造模型、将来某个新入口忘了接线）它一条都给不出 —— 那时**退回模型自己的顺序**。少了这条兜底，
/// 那些路径的列表会整块空掉（下载页 M305 出图时实测踩到：计数头写着 8 条、下面一行都没有）。
pub(in crate::pages::content) fn rows_column<'a>(
    ui: &'a Ui,
    model: &'a Content,
) -> Element<'a, PageMessage> {
    let drawn = motion::rows::drawn(motion::rows::List::Results);
    // 泵那一份序必须**覆盖这一帧的每一行**（退场行也在里面，`drawn` 恒为 `current` 的超集）。
    // 少一行就说明它说的不是这张列表 —— 演示数据、单测直接构造模型、或同线程上一轮用例留在
    // 时间轴上的别的清单 —— 那时**退回模型自己的顺序**。少了这条兜底，那些路径的列表会整块空掉
    // （下载页 M305 出图时实测踩到：计数头写着 8 条、下面一行都没有）。
    let usable = !drawn.is_empty()
        && model
            .hits
            .iter()
            .all(|hit| drawn.iter().any(|id| id == &hit.id));
    let drawn: Vec<String> = if usable {
        drawn
    } else {
        model.hits.iter().map(|hit| hit.id.clone()).collect()
    };

    let mut entries = keyed::Column::new()
        .spacing(ui.space(ROW_GAP))
        // 横向留白与改造前一致（`parts::list` 从前的 `padding`）：安放点只剩这一处。
        .padding(Padding::from([0.0, ui.space(Space::X2)]))
        .width(Length::Fill);

    for id in &drawn {
        // 数据池 = 在册 + 退场。找不到就跳过（快照里连这条都没了：没有数据可画）。
        let Some(hit) = model
            .hits
            .iter()
            .chain(model.leaving.iter())
            .find(|hit| &hit.id == id)
        else {
            continue;
        };
        let (item, height) = row_item(ui, model, hit);
        let sample = motion::rows::frame(motion::rows::List::Results, id);
        let visibility = sample.visibility.clamp(0.0, 1.0);
        // 收尾遮罩：与行脚下那层同色，α = 1 − 可见度。静息（1.0）时**不画**（`None`），
        // 于是末帧与静息逐像素相同（为什么不是「把 α 交给行内容」，见模块文档）。
        let veil = (visibility < 1.0).then(|| iced::Color {
            a: (1.0 - visibility).clamp(0.0, 1.0),
            ..ui.layer(MaterialLayer::Canvas)
        });
        entries = entries.push(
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

    entries.into()
}

/// 一行 `ListItem` 的形状 + 它自己的行高（一 / 两 / 三行 = 44 / 60 / 76）。
///
/// 行高必须**从同一个 `ListItem` 上量**（`lines()`）：结果卡有「有 / 无 overline」两种档，
/// 拿常数算会让裁切框与实际排版差一整行。
fn row_item<'a>(ui: &'a Ui, model: &Content, hit: &'a Hit) -> (ListItem<'a, PageMessage>, f32) {
    let mut item = ListItem::new(
        hit.title.as_str(),
        intent(ContentMessage::Select(hit.id.clone())),
    )
    .overline(hit.supporting.as_str())
    .supporting(hit.summary.as_str())
    .leading(kind_icon(model.kind));
    if model.selected.as_deref() == Some(hit.id.as_str()) {
        item = item.selected();
    }
    let height = ListItemGeometry::of(ui).height(item.lines());
    (item, height)
}
