//! 实例页列表视图的正文（M722 从 `instances.rs` 纯搬出：那边贴着 400 行硬线）。
//!
//! 只做「按版面选正文」：`ListDetail` 是左列 + 右详情，`SingleColumn` 是整页换详情。
//! 磁贴视图那一支仍在 `instances.rs::tiles_body`（它要吃整页宽度，不是这一层的 pane）。

use iced::Element;

use unlucky_presenter::dto::InstanceSource;

use crate::app::components::interaction::Interaction;
use crate::pages::layout::{FrameMetrics, PageLayout};
use crate::pages::model::Model;
use crate::pages::Message;
use crate::theme::Ui;

use super::state::LaunchForm;
use super::{column, detail, frame, Texts};

/// 列表视图的正文（M90 起的样子，一行没动）。
#[allow(clippy::too_many_arguments)]
pub(super) fn list_body<'a>(
    ui: &'a Ui,
    metrics: FrameMetrics,
    model: &'a Model,
    form: &'a LaunchForm,
    forced: Option<Interaction>,
    texts: Texts,
    query: &'a str,
    source: Option<InstanceSource>,
    isolation: Option<&'a str>,
    busy: bool,
) -> Element<'a, Message> {
    let block = &model.instances;
    match metrics.layout {
        PageLayout::ListDetail => frame::panes(
            metrics,
            column::list_column(
                ui,
                frame::body_height(ui, metrics, model.window_height, true),
                block,
                forced,
                texts,
                query,
                source,
            ),
            match &block.detail {
                Some(detail) => detail::detail_column(
                    ui,
                    metrics,
                    detail,
                    form,
                    &model.mods,
                    &model.saves,
                    forced,
                    texts,
                    isolation,
                    busy,
                ),
                None => detail::detail_side(ui, block, texts),
            },
        ),
        _ => match &block.detail {
            Some(detail) => detail::narrow_detail(
                ui,
                metrics,
                detail,
                form,
                &model.mods,
                &model.saves,
                forced,
                texts,
                isolation,
                busy,
            ),
            None => frame::body(metrics, detail::detail_side(ui, block, texts)),
        },
    }
}
