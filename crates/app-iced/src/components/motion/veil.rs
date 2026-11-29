//! **整块幕布**（M468）：给它盖的那**一棵子树**铺一层与脚下同色的 quad，几何一位不动。
//!
//! ## 盖的是哪一棵，由**调用点**决定（这是 M468 与 M463 唯一的分界线）
//!
//! 本控件只做一件事：把传进来的那棵树原样排版、在**它的边界**上盖一层。于是「页头会不会跟着
//! 淡出」不在本文件里判，而在调用点**传哪棵树**：M463 在 `pages/render.rs::render` 里把**整页**
//! （`frame::page` 的产物，含页头与 chip）传给它，于是页头也进了幕布；M468 在
//! `pages/instances.rs::view` 里只把 `body` 那一棵传给它，`frame::page` 的页头带留在幕布外。
//!
//! ## 为什么与 [`revealed`](super::revealed) 分开（而不是给它加一个开关）
//!
//! | | `revealed`（M305） | [`veiled`]（M468） |
//! |---|---|---|
//! | 谁用 | 一行 / 一格的增删淡入（高度和可见度一起走） | 正文这一整棵子树的进场淡入（切视图） |
//! | 占多大格子 | `visible_height`（逐帧变；裁切框与排版高解耦） | 子元素自己的排版结果（窗口给多大就是多大） |
//! | 需要知道高度吗 | 必须（`visible_height` / `content_height` 两个数） | **不需要**（这是它单独存在的唯一理由） |
//!
//! 正文的高度是 `Fill`（由窗口与外壳决定，视图函数里拿不到一个数），而 `revealed` 的两个数都是
//! 显式入参。把 `revealed` 扩成「高度可选」会让两个调用点都得读对方那段注释才知道自己在传什么。
//!
//! ## 与 `revealed` 共用的三条口径（一处也不新写）
//!
//! 1. **遮罩颜色 = 脚下那层**：调用方给（`motion::content::veil` 取 `MaterialLayer::Canvas`）；
//! 2. **必须自成一层**：tiny-skia 的绘制按「四边形 → 三角 → 图 → 文字」分批，同层里文字永远排在
//!    四边形之后 ⇒ 遮罩塞进当前层就盖不住文字（M305 的红 α 实验：整图 0 个偏红像素）；
//! 3. **静息帧一个 quad 都不画**：`veil = None` ⇒ 与不套这一层逐像素相同（出图基线靠它）。
//!
//! ## 几何恒等
//!
//! [`Veiled`] 把子元素的排版节点**原样**包一层（吃同一份 `limits`，不改尺寸、不裁切），
//! 所以套不套这一层在布局上不可区分；它只是多了一次 `fill_quad` 的条件判断。页头那一侧因此
//! 拿不到任何「正文在动」的信号 —— 它连自己的像素盒都没被碰过。

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{tree, Tree};
use iced::advanced::{mouse, Clipboard, Shell, Widget};
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector};

/// 把 `content` **原样**排版，只在其边界上盖一层 `veil`（`None` = 静息，一个 quad 都不画）。
///
/// 传进来的这棵树就是**进幕布的全部范围**（调用点决定它含不含页头，见模块文档）。
pub fn veiled<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
    veil: Option<iced::Color>,
) -> Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: iced::advanced::Renderer + 'a,
{
    Element::new(Veiled {
        content: content.into(),
        veil,
    })
}

/// 见 [`veiled`]：只加一层遮罩，不改几何。
struct Veiled<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    /// 整块遮罩（与脚下同色；`None` = 静息）。
    veil: Option<iced::Color>,
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer>
    for Veiled<'_, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        // 排版完全交给子元素（**吃同一份 limits**）：本层不裁切、不定高。
        let node = self.content.as_widget_mut().layout(tree, renderer, limits);
        let size = node.size();
        layout::Node::with_children(size, vec![node.move_to(Point::new(0.0, 0.0))])
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some(child) = layout.children().next() else {
            return;
        };
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, child, cursor, viewport);
        let Some(veil) = self.veil.filter(|veil| veil.a > 0.0) else {
            return;
        };
        // **必须自成一层**：同层里文字排在四边形之后，塞进当前层就盖不住文字（见模块文档）。
        let bounds = layout.bounds();
        renderer.with_layer(bounds, |renderer| {
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    ..renderer::Quad::default()
                },
                iced::Background::Color(veil),
            );
        });
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        let Some(child) = layout.children().next() else {
            return;
        };
        self.content
            .as_widget_mut()
            .operate(tree, child, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let Some(child) = layout.children().next() else {
            return;
        };
        self.content.as_widget_mut().update(
            tree, event, child, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let Some(child) = layout.children().next() else {
            return mouse::Interaction::None;
        };
        self.content
            .as_widget()
            .mouse_interaction(tree, child, cursor, viewport, renderer)
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<iced::overlay::Element<'a, Message, Theme, Renderer>> {
        let child = layout.children().next()?;
        self.content
            .as_widget_mut()
            .overlay(tree, child, renderer, viewport, translation)
    }
}
