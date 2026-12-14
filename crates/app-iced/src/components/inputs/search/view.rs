//! 展开态搜索面板（docked 形态）：从 `search.rs` **纯搬移**（M546，当时 395 行）。
//!
//! 形状（头部 56 / 1px `Outline` 分隔 / 结果区最小 240）的判据逐字留在下面每一项的文档注释里，
//! 只换了文件。头部那一行仍由 `search.rs` 的 `bar_content` 建（bar 与 view 头部共用，保证
//! 「展开时头部不跳」——20.6）。路径不变：`search.rs` 用 `pub use` 再导出 [`SearchView`] /
//! [`search_view`]。

use iced::widget::{column, container, text};
use iced::{Alignment, Background, Border, Element, Length, Padding};

use unlucky_design::color::Role;
use unlucky_design::icons::IconKind;
use unlucky_design::shape::ShapeScale;
use unlucky_design::spacing::Space;
use unlucky_design::typography::TypeRole;

use crate::app::components::divider;
use crate::app::components::interaction::{Base, Interaction};
use crate::theme::{Ui, STROKE_PX};

use super::super::geometry::{SEARCH_MIN_WIDTH, SEARCH_VIEW_MIN_HEIGHT};
use super::bar_content;

/// 展开态搜索面板（docked 形态：桌面 1180 窗口永远用它，`20C` 的结论）。
///
/// 形状：头部 56（半径 28）+ 1px `Outline` 分隔 + 结果区（最小 240）。
#[derive(Debug, Clone)]
pub struct SearchView<'a> {
    value: &'a str,
    placeholder: &'a str,
    empty: &'a str,
    results: &'a [&'a str],
    width: f32,
}

impl<'a> SearchView<'a> {
    /// 一个展开面板（`empty` = 空结果文案，由页面给 i18n 文本）。
    pub fn new(value: &'a str, results: &'a [&'a str], empty: &'a str) -> Self {
        Self {
            value,
            placeholder: "",
            empty,
            results,
            width: SEARCH_MIN_WIDTH,
        }
    }

    /// 占位文案。
    pub fn placeholder(mut self, placeholder: &'a str) -> Self {
        self.placeholder = placeholder;
        self
    }
}

/// 展开态搜索面板。
pub fn search_view<'a, M: Clone + 'a>(
    ui: &'a Ui,
    view: SearchView<'a>,
    on_input: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    // 展开面板**不跟着药丸抬档**：它是浮层（菜单语言，`SurfaceContainerHigh`），
    // 规格卡只画了收起的药丸。两块不同档是层级差，不是漏改（复审 F2 只裁药丸）。
    let panel_role = Role::SurfaceContainerHigh;
    let panel = ui.color(panel_role);
    let header_height = ui.metrics().search_bar_height;
    let body_style = ui.style(TypeRole::BodyMedium);

    // 20.8：头部/结果区分隔是 **`Outline`**（正文分隔线才是 OutlineVariant）
    //
    // M456：这条线走 [`divider::hairline`]（`snap: false` 的自绘 quad）——它原来是本文件自己
    // 一处的 `Outline` 填充盒，在 wgpu 上会被 `crisp` 吸附成整物理行（125% ⇒ 0.80 / 150% ⇒ 1.33，
    // M454 的缺陷）。**颜色角色不变**：仍是 20.8 的 `Outline`（20.8 与 §22 的 `OutlineVariant`
    // 是两条不同语义的线，所以只借画法、不借颜色）。
    let rule = divider::hairline(ui.color(Role::Outline), STROKE_PX);

    let mut rows = column![].width(Length::Fill).spacing(0);
    for result in view.results {
        rows = rows.push(
            container(
                text(*result)
                    .size(body_style.size_px)
                    .font(ui.font_of(body_style))
                    .color(ui.color(Role::OnSurface)),
            )
            .width(Length::Fill)
            .padding(Padding {
                top: ui.space(Space::X2),
                right: ui.space(Space::X4),
                bottom: ui.space(Space::X2),
                left: ui.space(Space::X4),
            }),
        );
    }
    if view.results.is_empty() {
        let small = ui.style(TypeRole::BodySmall);
        rows = rows.push(
            container(
                text(view.empty)
                    .size(small.size_px)
                    .font(ui.font_of(small))
                    .color(ui.color(Role::OnSurfaceVariant)),
            )
            .width(Length::Fill)
            .padding(Padding {
                top: ui.space(Space::X4),
                right: ui.space(Space::X4),
                bottom: ui.space(Space::X4),
                left: ui.space(Space::X4),
            }),
        );
    }

    let body = container(rows)
        .width(Length::Fill)
        .height(Length::Fixed(SEARCH_VIEW_MIN_HEIGHT))
        .align_y(Alignment::Start);

    let panel_content = column![
        container(bar_content(
            ui,
            Base::of(panel_role),
            view.value,
            view.placeholder,
            Some(IconKind::Close),
            None, // 展开面板的尾随位只有「收起」图标，没有动作（M460 的清除叉只在收起态药丸上）
            Interaction::Enabled,
            on_input,
        ))
        .width(Length::Fill)
        .height(Length::Fixed(header_height)),
        rule,
        body,
    ];

    container(panel_content)
        .width(Length::Fixed(view.width))
        .style(move |_theme| container::Style {
            background: Some(Background::Color(panel)),
            // 20.6：docked 面板 = CornerExtraLarge（28）；bar ⇄ view 半径不变（§20C）
            border: Border {
                radius: ui.radius_dp(ShapeScale::ExtraLarge),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}
