//! **正文进场淡入**的公开采样口（M468）：切视图（Tiles ⇄ List）那一跳，**只淡正文**。
//!
//! ## 这一层只做四件事
//!
//! | 侧 | 函数 | 干什么 |
//! |---|---|---|
//! | view | [`sample`] | 每帧一次（**建正文之前**）：拿这一帧的整块采样，并记下「这一帧画的是哪一档」 |
//! | view | [`covering`] | 这一帧幕布在盖着吗（格子侧的**唯一**判据） |
//! | view | [`row_frame`] | 格子/行的行采样：整块幕布在盖着时给静息 ⇒ **一层幕布**（结构二选一） |
//! | view | [`veil`] | 把**一棵子树**包进幕布（静息时一个 quad 都不画） |
//!
//! 起跑**不在这一层**：轨道只在 update 侧的 `motion::rows::relayout` 里起（照 `motion` 模块文档
//! 第五条契约——iced 先算订阅表、后建视图，在 `view` 里插轨道当拍订阅不上）。本层唯一的写操作
//! 是 [`PAINTED`] / [`COVERING`]：那是「上一帧画了什么」的**读端**，与 `Pump::painted` 同一类
//! 事实记录，不是起跑点。
//!
//! ## 为什么判据在这边（而不是泵里）
//!
//! 「切视图」与「换磁贴尺寸」在 update 侧是**同一次调用**（`relayout(List::Instances)`），
//! 泵拿不到档位。而档位是**画**出来的东西：上一帧画的是 List、这一帧画的是 Tiles ⇒ 切了视图。
//! 于是判据 = [`PAINTED`]（上一帧）与当帧 `key` 的比较，判别函数在
//! [`pump::content`](super::pump) 的 `BlockTrack::from` 那一条。
//!
//! ## 页头为什么不在幕布里（M463 判死的那一条，这就是修法）
//!
//! M463 把幕布套在 `pages/render.rs::render` 的**整页**（`frame::page` 的产物 = 页头带 + 正文）上，于是
//! 用户刚点的那颗视图 chip 自己先消失一帧再淡回来——比硬切更差。本轮的差别只有一处：
//! [`veil`] 由 **`pages/instances.rs::view`** 调用，包的是 `frame::page` 的 **`body` 实参**，
//! 页头带（标题 / 副标题 / 两组 chip / 两个按钮）是 `frame::page` 内部另一个兄弟节点，
//! 从头到尾没进过这棵树 ⇒ 它在整段过渡里**一个像素都不会变**（判据：`pages/instances/tests/veil.rs`
//! 的源码结构断言 + `DevDocs/artifacts/m468/` 的逐帧像素比对）。
//!
//! ## 一层幕布（硬要求）
//!
//! 整块幕布盖在**整棵正文子树之上**（正文里有不透明的卡片面 / 列头文字 / 散文，只有盖在上面才
//! 淡得动它们），而逐格幕布盖在每一格自己的边界上。两层同向淡入会让那一格的内容透明度变成
//! 两个进度的**乘积**（中途 25%），就是任务书点名禁止的「发灰 / 时间翻倍」。所以
//! [`row_frame`] 在 [`covering`] 为真时直接给 [`RowFrame::REST`](super::pump::RowFrame::REST)：
//! 同一帧里**只会存在一层幕布**，这是结构上的「二选一」，不是参数调出来的。

use std::cell::Cell;

use iced::Element;

use unlucky_design::elevation::MaterialLayer;

use crate::theme::Ui;

use super::pump::{List, RowFrame};
use super::{veiled, ContentFrame, PUMP};

/// 实例页正文的**布局键**：正文有两种结构——一列卡片 + 详情列 / 整页宽的网格。
///
/// 只有两档，因为实例页只有两个视图（`presenter::prefs::InstanceView`）。页面层把
/// `InstanceView` 翻成它（`pages::instances::ViewMode::layout_key`），本模块不认识 presenter 类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// 一列卡片（`pages/instances/column.rs`）+ 详情列。
    List,
    /// 整页宽的网格（`pages/instances/grid.rs`）。
    Tiles,
}

// clippy 1.99 的 `missing_const_for_thread_local` 对**已经是** `const { … }` 的初始化也报
// （见 `motion/mod.rs` 里同一处 `allow` 的说明）。
thread_local! {
    /// 上一帧**画**的是哪一档（`None` = 还没画过实例页）。
    #[allow(clippy::missing_const_for_thread_local)]
    static PAINTED: Cell<Option<Layout>> = const { Cell::new(None) };
    /// 这一帧整块幕布在不在盖着（格子侧读它决定自己画不画遮罩）。
    #[allow(clippy::missing_const_for_thread_local)]
    static COVERING: Cell<bool> = const { Cell::new(false) };
}

/// **view 侧采样口**（每帧一次，而且**必须在建正文之前**：格子要读同一帧的 `covering` 位）。
///
/// `here` = 这一帧正文的布局键。返回这一帧的整块采样。
///
/// 一帧里被调两次是允许的（`pages/render.rs::render` 在换页过渡期还会画一棵退场幽灵 ⇒ 正文建两次）：
/// 两次的键相同则写回的都是同一个值，**没有副作用**。
pub fn sample(here: Layout) -> ContentFrame {
    let frame = PUMP.with(|pump| pump.borrow().content_frame(here));
    COVERING.with(|cell| cell.set(frame.covering));
    PAINTED.with(|cell| cell.set(Some(here)));
    frame
}

/// `replay_rows` 起跑前读的「上一帧画的是哪一档」。
pub(super) fn painted() -> Option<Layout> {
    PAINTED.with(Cell::get)
}

/// 这一帧整块幕布在盖着吗（格子侧的唯一判据；[`sample`] 每帧写一次）。
pub fn covering() -> bool {
    COVERING.with(Cell::get)
}

/// 格子 / 行的行采样：**整块幕布在盖着时给静息**（两层幕布不许同时存在，见模块文档）。
pub fn row_frame(list: List, id: &str) -> RowFrame {
    if covering() {
        RowFrame::REST
    } else {
        super::rows::frame(list, id)
    }
}

/// 幕布的不透明度：`progress` 的**补**（`0` = 全盖、`1` = 不画）。
///
/// 这个函数只有一句，但它是「单侧淡入」的**唯一定义**（任务是「新内容从底色浮现」，不是
/// 「新旧两层叠着走」）：`α` 只由这一帧的进度算，与旧内容没有任何关系。
pub fn alpha(progress: f32) -> f32 {
    (1.0 - progress).clamp(0.0, 1.0)
}

/// 把**一棵子树**包进幕布：`frame` 不在盖着时一个 quad 都不画（静息逐像素不变）。
///
/// 传进来的这棵树就是进幕布的全部范围：**调用点决定它含不含页头**（本仓唯一的调用点是
/// `pages/instances.rs::view`，它只传 `body`）。恒定套一层（和 `motion::shifted` 同一条理由）：
/// iced 的 `Tree::diff` 按 widget tag 判等，只在动画期间才套的话，动画起止两侧会各重建一次子树，
/// 页面内的滚动位置 / 焦点会被重置。
///
/// 遮罩颜色取**正文脚下那层**（`MaterialLayer::Canvas`）：实例页的正文画在页画布上。
pub fn veil<'a, M: 'a>(
    ui: &Ui,
    element: impl Into<Element<'a, M>>,
    frame: ContentFrame,
) -> Element<'a, M> {
    let veil = frame.covering.then(|| iced::Color {
        a: alpha(frame.progress),
        ..ui.layer(MaterialLayer::Canvas)
    });
    veiled(element, veil)
}

/// 测试专用：把两条线程局部清回出厂态（`motion::reset` 调）。
///
/// `PAINTED` 必须一起清：用例之间并行跑，留着上一轮的「上一帧是哪一档」会让
/// 「切视图」与「换尺寸」两条判据互相串味（`COVERING` 同理）。
#[cfg(test)]
pub(super) fn reset() {
    PAINTED.with(|cell| cell.set(None));
    COVERING.with(|cell| cell.set(false));
}
