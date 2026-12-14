//! Toast 覆盖层（M298）：`state.toasts` 的**唯一渲染点**。
//!
//! ## 缺口有多真
//!
//! M297 盘查：`state.toasts` 全仓只被 **push**（安装取消 / 启动收尾 / mod 启停失败 / 复制成功）
//! 与 **expire**（`app/update/clock.rs`），`view.rs` 与 `pages/**` 对 `toasts` 零命中 ⇒ 提示一条
//! 都看不见。与「收尾失败静默不弹框」叠在一起，启动失败可以**完全无反馈**。
//!
//! ## 这一层画什么
//!
//! MD3E 胶囊：`InverseSurface` 底、`InverseOnSurface` 字、**`ShapeScale::Full`**（高的一半 ⇒
//! 真胶囊）、贴**底部居中**、多条自下而上叠（最新的那条在最下面，与推送顺序一致）。
//! 几何取组件层 [`SnackbarGeometry`]（**高按行数**：单行 52、每多一行 +20，见 §「多行」/ 横内距 16 /
//! 竖 6 / 间距 8 / 外边距 12 / 上限宽 600），不在这里写第二份数字。**这一层不画阴影**——而组件层
//! `Snackbar` 自 M430 起画 L3
//! （`feedback/mod.rs` 的偏离表里 D-4 已关闭），两者今天不一致：这是产品提示条与组件库的
//! **既有分叉**（M445 只处理了 rim），**不是**「D-4 口径」。D27 禁的是 CPU 档的**模糊**，与阴影
//! 无关，别拿它当这一行的理由。
//!
//! ## 多行：高度按**这一条自己的行数**取（M475）
//!
//! 修前 `capsule` 写死 `height_for(1)`，而 `detail` 那类报告是 `\n` 拼的多行串
//! （`addon/plan.rs` 的 `lines.join("\n")`；`container` 默认不裁切，`Length::Fixed` 只钉盒子）
//! ⇒ 第三行起画到胶囊外面。现在按 `\n` 数出逻辑行数交给 [`SnackbarGeometry::height_for`]。
//! **折行仍然不数**（那要字体度量）：视觉行数只会 ≥ 逻辑行数，所以这个口径只会低估。
//!
//! ## 进 / 出过渡：复用模态那一对腿，不新造弹簧
//!
//! 进度由 [`ToastTracks`] 在 **update 侧**采样
//! （toast 自己的出生时刻 + `remaining_ms`），这里只把进度换成缩放：`motion::modal_scale`
//! 与 [`motion::scaled`]。档位、缓动、缩放起点全是既有令牌（D31：适配层不新造数）。
//! 关掉动效时进度恒 `1.0` ⇒ 恒等变换、出图逐像素不变。
//!
//! ## 为什么这一层不吃点击
//!
//! 它是一层铺满窗口的 `container`（`Fill`/`Fill`）：iced 的 `Stack` 只在子控件
//! **捕获**事件时才停止向下派发，而普通容器不捕获 ⇒ 点到胶囊以外（以及胶囊本身）的按下照样
//! 落到下面的页面树。所以这一层不提供「点掉」交互：`ToastCenter::dismiss` 今天没有调用点，
//! 到期由 `clock.rs` 的 `expire` 统一处理（任务要求：过期仍走既有那条）。
//!
//! ## 文案从哪来（M475）
//!
//! 一条 Toast 有**两条**取文案的路：`key` + `args`（按当前语言从目录现求）与 `text`
//! （presenter 给的原文，**兜底**）。规则只有一条：`key` 认得出就用目录，否则退回 `text`。
//! 兜底不是「以后删」的遗留，它是老事件 / 老 JSONL 的**真实输入**（那时没有 `key` 这个字段）。
//!
//! `Key` 过不了进程边界（`i18n` 零依赖，不 derive `Serialize`）⇒ 边界上只有**字符串稳定码**，
//! 「码 → `Key`」的接线表在 [`keys`]，与 `DiagnoseKeys`（`diagnose_keys_from_cause`）同一手法。

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer;
use iced::advanced::widget::{tree, Tree};
use iced::advanced::{mouse, Clipboard, Shell, Widget};
use iced::widget::{container, row, text, Space};
use iced::{
    Alignment, Background, Border, Element, Event, Length, Padding, Rectangle, Size, Vector,
};

use unlucky_design::color::Role;
use unlucky_design::shape::ShapeScale;
use unlucky_design::typography::TypeRole;
use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::Reason;
use unlucky_presenter::toast::{Toast, ToastKind};

use crate::app::components::feedback::panel::SnackbarGeometry;
use crate::app::components::motion;
use crate::theme::Ui;

use super::super::message::Message;
use super::super::state::toast::ToastTracks;

mod keys;
// M679：`Reason` → 上屏文字的唯一入口（Toast 与页内红字共用）；实现在 `keys.rs`，这里只转出。
// `failure_detail` 是「有 reason 就用它、没有才退回 detail」的同一个判据（页内红字用）。
pub(crate) use keys::{failure_detail, pack_import_label, render_reason, FailureDomain};
// M687：用例经生产接线查码 → `Key`（只在 `cfg(test)` 下需要，避免 lib 构建的未用导入）。
#[cfg(test)]
pub(crate) use keys::of as key_of;

/// 把 toast 覆盖层叠在 `base` 上（队列为空时原样返回 `base`）。
pub(super) fn layer<'a>(
    ui: &'a Ui,
    lang: Lang,
    base: Element<'a, Message>,
    toasts: &'a [Toast],
    tracks: &'a ToastTracks,
) -> Element<'a, Message> {
    if toasts.is_empty() {
        return base;
    }
    let catalog = lang.catalog();
    let geometry = SnackbarGeometry::of(ui);
    // 推送顺序 = 出现顺序：最早的在上，最新的贴底（MD3E 的堆叠方向）。
    let mut column = iced::widget::Column::new()
        .spacing(geometry.gap)
        .align_x(Alignment::Center);
    // 这一帧真的要画出去的那几句（顺序同堆叠顺序）——同一份值既进胶囊也交自证状态。
    let mut texts = Vec::with_capacity(toasts.len());
    for toast in toasts {
        let body = wording_of(catalog, toast);
        texts.push(body.clone());
        column = column.push(capsule(
            ui,
            &geometry,
            toast,
            body,
            tracks.progress(toast.id),
        ));
    }
    let plane = container(column)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::from(geometry.margin))
        .align_x(Alignment::Center)
        .align_y(Alignment::End);
    iced::widget::stack![base, tagged(plane.into(), texts)].into()
}

/// 一条 Toast 真正要画的字：`key` 认得出就按当前语言现求，否则退回 `text`。
///
/// 「认得出」= 稳定码在 [`keys`] 的接线表里。认不出时**不**静默画空白：`text` 就是那一刻的
/// 全部真相（新事件把它写成稳定码本身，老事件写的是原文）。
fn wording_of(catalog: Catalog, toast: &Toast) -> String {
    render_reason(
        catalog,
        &Reason {
            code: toast.key.clone(),
            prose: toast.text.clone(),
            args: toast.args.clone(),
        },
    )
}

/// 文本的**逻辑行数**（`\n` 分隔；空串算 1 行）。
///
/// 只数 `\n`，不数折行：折行后的视觉行数由渲染器按字体与宽度决定（这里没有字体度量）。
/// 也就是说这个数**只会低估**——按它取高是「最有利假设」，见用例
/// `a_multiline_toast_gets_height_for_every_line` 的「抓不住什么」。
fn line_count(text: &str) -> u8 {
    u8::try_from(text.lines().count().max(1)).unwrap_or(u8::MAX)
}

/// 胶囊高：按**这条 Toast 自己文本的行数**取组件层档位（[`SnackbarGeometry::height_for`]）。
///
/// M475 之前这里是 `geometry.height_for(1)`（写死单行）：`detail` 那种 `\n` 拼串（崩密 / 装入失败
/// 报告）就画到了胶囊外面——`container` 默认不裁切，`Length::Fixed` 只钉盒子不钉内容。
fn capsule_height(geometry: &SnackbarGeometry, body: &str) -> f32 {
    geometry.height_for(line_count(body))
}

/// 一条胶囊：语义色的点 + 文案（高按**它自己的行数**取组件层档位，字按词折行）。
fn capsule<'a>(
    ui: &'a Ui,
    geometry: &SnackbarGeometry,
    toast: &'a Toast,
    body: String,
    progress: f32,
) -> Element<'a, Message> {
    let height = capsule_height(geometry, &body);
    let style = ui.style(TypeRole::BodyMedium);
    let surface = ui.color(Role::InverseSurface);
    // 语义色**只**落在前面那个点上：底与字必须保持 inverse 那一对（否则深色档对比度会掉）。
    let accent = match toast.kind {
        ToastKind::Info | ToastKind::Success => Role::InversePrimary,
        ToastKind::Warn | ToastKind::Error => Role::Error,
    };
    // 点的直径取组件层的 **间距档**（8），圆角 `Full` ⇒ 正圆；不另写一个点径数字。
    let dot_side = geometry.gap;
    let dot: Element<'a, Message> = container(
        Space::new()
            .width(Length::Fixed(dot_side))
            .height(Length::Fixed(dot_side)),
    )
    .style(move |_theme: &iced::Theme| container::Style {
        background: Some(Background::Color(ui.color(accent))),
        border: Border {
            radius: ui.radius(ShapeScale::Full, dot_side),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .into();

    let inner = row![
        dot,
        text(body)
            .size(style.size_px)
            .font(ui.font_of(style))
            .color(ui.color(Role::InverseOnSurface))
            .width(Length::Fill),
    ]
    .align_y(Alignment::Center)
    .spacing(geometry.gap);

    // 边界（M445）：**不画 rim**。胶囊底是 `InverseSurface`（反色表面），按主题取色的 rim 落在这块面上
    // 不是「看不见」（GPU 档 −3 / +3）就是「过重」（CPU 档 +148 / −168）——判据与实测见
    // `components/rim.rs` 的「什么时候**不该**用 rim」。所以这里只留圆角，不调 `panel_border`：一个
    // 「看不出」或「过了头」的边框，不如没有（M444 的 before/after 图在 `DevDocs/artifacts/m444/`）。
    let bar: Element<'a, Message> = container(inner)
        .width(Length::Fill)
        .max_width(geometry.max_width)
        .height(Length::Fixed(height))
        .padding(Padding {
            top: geometry.pad_v,
            right: geometry.pad_h,
            bottom: geometry.pad_v,
            left: geometry.pad_h,
        })
        .style(move |_theme: &iced::Theme| container::Style {
            background: Some(Background::Color(surface)),
            border: Border {
                radius: capsule_radius(ui, height),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into();
    motion::scaled(bar, motion::modal_scale(progress))
}

/// 胶囊圆角：`ShapeScale::Full` 对高求值（= 高的一半 ⇒ 真胶囊）。
///
/// 与组件层 snackbar 的 **16** 不是同一个口径（那是规格卡的矩形提示条）；MD3E 的 toast 是
/// 胶囊，任务点名要 `ShapeScale::Full`，所以这里按**高的一半**算，且只在这一处求值。
fn capsule_radius(ui: &Ui, height: f32) -> iced::border::Radius {
    ui.radius(ShapeScale::Full, height)
}

/// 覆盖层的**自证状态**：树里带着它 = 这些提示真的进了控件树。
///
/// 为什么需要它：iced 0.14 没有「把整棵树遍历成文本」的入口（`Element` 不透出内容、
/// `Widget::children()` 只给 [`Tree`]，而 `Tree` 不带文字）。所以这一层把自己的**文案清单**
/// 作为 [`Widget::state`] 交出去——用例顺着 `Tree::state` 就能读到「画出来的到底是哪几句」，
/// 而不是只看 `state.toasts.len()`（那证明不了覆盖层被接上）。
///
/// 载荷（`texts`）只在测试构建里存在：读端只有用例，生产路径不需要这份数据 ⇒ 按 AGENTS.md §6
/// 写 `cfg(test)` 而不是 `allow(dead_code)`（M544 定桶）。标记类型本身两种构建都有，所以
/// 「覆盖层进没进树」这条证据不受影响。
#[derive(Debug)]
pub(super) struct CapsuleState {
    /// 这一帧真正画出去的文案（顺序 = 自下而上的堆叠顺序；只在测试构建里编译进来）。
    #[cfg(test)]
    pub texts: Vec<String>,
}

/// 给覆盖层挂上自证状态（`tag` 用状态类型，见 iced 的 `container` / `text` 同一手法）。
///
/// `texts` 参数两种构建都在，好让 `layer()` 的调用点逐字相同；非测试构建里它被显式丢弃
/// （载荷是 `cfg(test)` 的，见 [`CapsuleState`]）。
pub(super) fn tagged<'a>(
    content: Element<'a, Message>,
    texts: Vec<String>,
) -> Element<'a, Message> {
    #[cfg(not(test))]
    let _ = &texts;
    Element::new(Tagging {
        content,
        #[cfg(test)]
        texts,
    })
}

struct Tagging<'a, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    /// 取证载荷：只在测试构建里存（非测试构建不需要，见 [`tagged`]）。
    #[cfg(test)]
    texts: Vec<String>,
}

impl<Theme, Renderer> Widget<Message, Theme, Renderer> for Tagging<'_, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<CapsuleState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(CapsuleState {
            #[cfg(test)]
            texts: self.texts.clone(),
        })
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.state = self.state();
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
        self.content.as_widget_mut().layout(tree, renderer, limits)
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
        self.content
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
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
            .operate(tree, layout, renderer, operation);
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
        self.content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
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
        self.content
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<iced::overlay::Element<'a, Message, Theme, Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

#[cfg(test)]
mod tests;
