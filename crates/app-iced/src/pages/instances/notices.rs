//! 实例页顶部的通知条（M722）。
//!
//! 从 `instances.rs` 拆出：那个文件贴着 400 行硬线，而「有没有通知 / 预留多高 / 怎么叠在页头之上」
//! 与页面主体无关。视觉与取词都在 `components::notice`，这里只做**摆放**（与自更新提示条同一层：
//! 页头之上、正文预算里扣掉）。

use iced::widget::column;
use iced::{Element, Length};

use unlucky_design::spacing::Space;
use unlucky_i18n::Catalog;
use unlucky_presenter::dto::NoticeView;

use crate::app::components::notice;
use crate::pages::Message;
use crate::theme::Ui;

use super::InstanceMessage;

/// 通知条要占掉的正文高度（`0` = 没有通知）。
pub(super) fn reserve(ui: &Ui, notices: &[NoticeView]) -> f32 {
    notice::reserve_height(ui, notices.len())
}

/// 把通知条叠在整页之上；没有通知时原样返回（树形与改前逐节点相同）。
pub(super) fn wrap<'a>(
    ui: &'a Ui,
    notices: &'a [NoticeView],
    catalog: Catalog,
    page: Element<'a, Message>,
) -> Element<'a, Message> {
    if notices.is_empty() {
        return page;
    }
    let mut banners = column![].spacing(ui.space(Space::X3)).width(Length::Fill);
    for notice in notices {
        banners = banners.push(notice::banner(
            ui,
            notice,
            catalog,
            Message::Instances(InstanceMessage::DismissNotice(notice.id.clone())),
        ));
    }
    column![banners, page]
        .spacing(ui.space(Space::X3))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
