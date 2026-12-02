//! 折叠条三行的**几何判据**（M578 r1）：真排一遍生产 `strip()`，量三行的节点中心线。
//!
//! 为什么这条能写（M578 首轮判「结构层写不出来」是错的）：iced 0.14 的渲染器带
//! `renderer::Headless`（`iced_core-0.14.0/src/renderer.rs:121`），本 crate 的 `iced::Renderer`
//! （= `iced_renderer::fallback::Renderer<wgpu, tiny-skia>`）对它两半都有实现
//! （`iced_renderer-0.14.0/src/fallback.rs:680`），而 `tiny-skia` 那半是**同步**构造
//! （`iced_tiny_skia-0.14.1/src/lib.rs:446`：`Some(Self::new(..))`，不碰 GPU / 窗口）。
//! 于是单测里能拿到真渲染器，把 `Element::layout` 的几何读出来。
//!
//! 抓得住什么：
//! ① 三行（图标 / 标签 / 未读数）的节点中心与条中线 24 的偏差 > 1px——把列改回 `Shrink`
//!    或删掉列上的 `align_x`，本条立刻红（M578 r1 变异实测：24 / 9.47 / 7.23）；
//! ② 列本身有没有吃满 48（`Length::Fill` 被改回 `Shrink` 时列宽 = 40、x = 4，断言红）。
//!
//! 抓不住什么：
//! ① **像素**：节点中心是几何中心，不是墨迹/字形的视觉中心（边距与抗锯齿不在布局里）；
//! ② 垂直方向（三行的 y）与未读点的右上角偏移——本测试只量 x；
//! ③ 文本节点宽度依赖渲染器量字宽（`tiny-skia` + 系统字体），**宽度值不可跨机比对**；
//!    判据是「中心 = 24」，与字宽无关，所以结论不受影响。

use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{Font, Pixels, Rectangle, Size};

use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::agent::AgentRail;
use unlucky_presenter::dto::ChatMessage;

use super::super::metrics::COLLAPSED_WIDTH;
use super::super::strip;
use super::ui;

/// 条中线（logical px）：三行都该落在这条线上。
const MIDLINE: f32 = COLLAPSED_WIDTH / 2.0;
/// 布局高度：够高就行（三行在条顶部，`padding` 24 起）。
const HEIGHT: f32 = 760.0;
/// 容差：布局是 f32，半像素的取整不该让判据红。
const TOLERANCE: f32 = 1.0;

/// 真渲染器的 headless 半边：`Some("tiny-skia")` 让 wgpu 那半直接 `None`，落到 CPU 档。
///
/// `iced::futures` 是 iced 的再导出（本 crate 不直接依赖 futures），`thread-pool` feature 已开
/// ⇒ `executor::block_on` 可用。不用 `unlucky_core::download::blocking::block_on`：那会起下载层的
/// tokio 桥，而这里的 future 是**立刻 Ready** 的（tiny-skia 的 `new` 是同步的）。
fn headless() -> iced::Renderer {
    iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Font::DEFAULT,
        Pixels(16.0),
        Some("tiny-skia"),
    ))
    .expect("tiny-skia headless 渲染器（同步构造，不需要窗口）")
}

/// 一条只给视图用的 rail（`unread` 决定第三行是数字还是等高留白）。
fn rail(unread: usize) -> AgentRail {
    AgentRail {
        messages: vec![ChatMessage::user("Which instance should I start?")],
        unread,
        ..AgentRail::new()
    }
}

/// 排一遍生产 `strip()`：返回（列的矩形，三行的**条内绝对**矩形）。
///
/// ⚠️ `Node::bounds()` 是**父节点相对**的（子节点 x 从父节点的 padding 起算，不是窗口坐标）。
/// 量「中心线」必须把列的原点加回去，否则修前的图标会被误算成 20（实际 4 + 20 = 24）——
/// M578 r1 第一版就踩在这个坑上：列在 4、子项在列内 0，两者相加才是条坐标。
fn lay_out(rail: &AgentRail) -> (Rectangle, Vec<Rectangle>) {
    let ui = ui();
    let catalog = Catalog::of(Lang::En);
    let mut element = strip::strip(&ui, rail, catalog);
    let mut tree = Tree::new(&element);
    let root = element.as_widget_mut().layout(
        &mut tree,
        &headless(),
        &Limits::new(Size::ZERO, Size::new(COLLAPSED_WIDTH, HEIGHT)),
    );

    // container(48) → tooltip 的内容（= labelled container）→ column
    let labelled = only_child(&root, "外层 container");
    let column = only_child(labelled, "labelled container");
    let origin = column.bounds();
    let rows = column
        .children()
        .iter()
        .map(|row| {
            let bounds = row.bounds();
            Rectangle {
                x: origin.x + bounds.x,
                y: origin.y + bounds.y,
                ..bounds
            }
        })
        .collect();
    (origin, rows)
}

fn only_child<'a>(node: &'a Node, what: &str) -> &'a Node {
    assert_eq!(node.children().len(), 1, "{what} 应只有一个子节点");
    &node.children()[0]
}

/// 三行的中心线与条中线重合（修前 24 / 9.47 / 7.23，修后 24 / 24 / 24）。
#[test]
fn the_three_rows_are_centred_on_the_strip_midline() {
    let (column, rows) = lay_out(&rail(1));

    assert_eq!(rows.len(), 3, "折叠条必须还是三行（图标 / 标签 / 未读数）");
    let (icon, label, digit) = (&rows[0], &rows[1], &rows[2]);

    assert!(
        label.width < icon.width,
        "前提：标签比图标窄（否则「居中」没有区分度）：标签 {} / 图标 {}",
        label.width,
        icon.width
    );
    for (name, row) in [("图标", icon), ("标签", label), ("未读数", digit)] {
        let center = row.center_x();
        assert!(
            (center - MIDLINE).abs() <= TOLERANCE,
            "{name} 的中心线 {center:.2} 偏离条中线 {MIDLINE} 超过 {TOLERANCE}px \
             （三行 x 中心：图标 {:.2} / 标签 {:.2} / 未读数 {:.2}）",
            icon.center_x(),
            label.center_x(),
            digit.center_x()
        );
    }
    // 机制断言（在中心线之后）：列吃满 48 + 子项居中，中心线才是**结构上**站得住的，
    // 而不是「这一档字宽碰巧把中心凑到 24」。
    assert!(
        (column.width - COLLAPSED_WIDTH).abs() <= TOLERANCE,
        "列必须吃满 48 才谈得上「条内居中」：实测宽 {}、x {}",
        column.width,
        column.x
    );
}
