//! 「这一行**画出去的那串字**是什么」的自证状态（M477）。
//!
//! ## 为什么需要它
//!
//! `Element` 不透出内容：iced 0.14 的 `text` 挂在树上的状态是私有的
//! `paragraph::Plain { raw, content }`，没有访问器 ⇒「标题画的是英文还是中文」从控件树里读不回来。
//! 可**状态读得回来**：`Tree::state` 是 iced 给控件挂自证状态的官方位置，把这一串文案作为
//! `state` 交出去（类型与字段都是本仓自己的），用例就能 `downcast`。
//!
//! 范式来源是 `app/view/toast.rs` 的 `CapsuleState`（M298）与 `pages/content/packui/marker.rs`
//! （M333）：同一个法子，不是同一个类型。
//!
//! ## 它守的那件事
//!
//! 不变量「同一组行在 `Lang::En` 下画英文、在 `Lang::ZhCn` 下画中文」有两半：**求值**（`keys.rs`
//! 的纯函数）与**接线**（`rows.rs` 真的用了它）。只断前者，把 `rows.rs` 里的 `keys::label(..)`
//! 换回 `item.label.clone()` 仍然全绿——那正是 M297 活下来的那个缺口（「队列里有数据」证明不了
//! 「有人画它」）。有了这个标记，控件树里出现的就是**渲染器塞进去的那串字**。
//!
//! ## 抓得住 / 抓不住
//!
//! | 抓得住 | 抓不住 |
//! |---|---|
//! | 渲染器交给控件树的文案（换语言、换 args、退回 prose 都看得见）；行数 | 像素与折行（截图守，`DevDocs/artifacts/settingskey/`）；`options` 的 chip 文案（`chip` 是组件层的控件，本模块只标标题与说明） |

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{tree, Tree};
use iced::advanced::{mouse, Clipboard, Shell, Widget};
use iced::{Element, Event, Length, Rectangle, Size, Vector};

use crate::pages::Message as PageMessage;

/// 一段文案的自证：树里带着它 = 这串字真的进了控件树。
///
/// 读端只有用例（`painted()` 在 `cfg(test)` 下）：产品路径只**写**它（`state()` 每帧构造后交给
/// iced），从不读回。
///
/// 所以这里不需要 `allow(dead_code)`：`dead_code` 本来就不报这个字段。机制（Rust 1.99.1 实测五档）：
/// **`Debug` 与 `Clone` 的 derive 都被 rustc 刻意忽略（都不算读），`PartialEq` 这类逐字段比较的
/// derive 才算一次读**。`app/view/toast.rs` 的 `CapsuleState` 只 derive `Debug`，所以那一处真报、
/// 走的是 `cfg(test)`。**哪天有人摘掉 `PartialEq`**，这一处的漏读就会现形 ⇒ 那时按 toast 那条
/// 处置写 `cfg(test)`，别再补回 `allow`（M544 定桶，AGENTS.md §6）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Painted {
    /// 这一格要画的字。
    pub(super) text: String,
}

/// 给一段文案挂上自证状态（`tag` 用状态类型，与 iced 的 `container` / `text` 同一手法）。
pub(super) fn tagged<'a>(
    content: Element<'a, PageMessage>,
    text: &str,
) -> Element<'a, PageMessage> {
    Element::new(Tagging {
        content,
        text: text.to_string(),
    })
}

struct Tagging<'a, Theme, Renderer> {
    content: Element<'a, PageMessage, Theme, Renderer>,
    text: String,
}

impl<Theme, Renderer> Widget<PageMessage, Theme, Renderer> for Tagging<'_, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Painted>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Painted {
            text: self.text.clone(),
        })
    }

    /// **真子节点**：内容自己也要在树里占一格（`Tree::new(&self.content)`）。
    ///
    /// 不能像 `packui/marker.rs` 那样把内容的 children 摊上来——那边包的是 `column`（无状态），
    /// 而这里包的是 `text`：它把原文存进自己的 `tree.state`，摊平就没人给它分配状态，
    /// `layout` 里那次 `downcast` 当场 panic（`Downcast widget state`，实测）。
    /// 形状照 `components/interaction/hover.rs`（同样包一个有状态的子节点）。
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(self.content.as_widget())]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.state = self.state();
        tree.diff_children(std::slice::from_ref(&self.content));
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
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, PageMessage>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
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
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<iced::overlay::Element<'a, PageMessage, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

/// 顺着**真控件树**把这一帧所有 [`Painted`] 的文案收集出来（顺序 = 树里的先后 = 版面从上到下）。
#[cfg(test)]
pub(super) fn painted(element: &Element<'_, PageMessage>) -> Vec<String> {
    fn walk(tree: &Tree, out: &mut Vec<String>) {
        if tree.tag == tree::Tag::of::<Painted>() {
            out.push(tree.state.downcast_ref::<Painted>().text.clone());
        }
        for child in &tree.children {
            walk(child, out);
        }
    }
    let tree = Tree::new(element.as_widget());
    let mut out = Vec::new();
    walk(&tree, &mut out);
    out
}
