//! 内容库页的**状态层**：加载 / 空 / 失败 / 未联网 / 状态分派。
//!
//! 从 `parts.rs` 拆出（M161 合入后那份越过了 400 行；状态层本来就是「一屏只有一个」的
//! 独立东西，拆开后 `parts.rs` 只剩筛选条与列表）。四态各一支，判据在
//! `model::Status`，这里只负责画。
//!
//! **未联网（M162）与失败是两屏**：前者说「要么联网、要么真的没有」，后者说「拉取失败了」。

use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length};

use unlucky_design::color::Role;
use unlucky_design::icons::IconKind;
use unlucky_design::spacing::Space;
use unlucky_design::typography::TypeRole;

use unlucky_i18n::{Catalog, Key};

use crate::app::components::buttons::{self, Button};
use crate::app::components::feedback::{empty_state, EmptyState};
use crate::theme::Ui;

use super::super::model::{Content, FailureView, Status};
use super::intent;
use crate::app::view::toast::{failure_detail, FailureDomain};
use crate::pages::content::Message as ContentMessage;
use crate::pages::frame;
use crate::pages::Message as PageMessage;

/// 失败那一行要画的句子：**码化原因优先**（与 Toast / 页内红字同一条 `render_reason`），
/// 缺码才回退 `detail` 并留一行 diag。`None` = 两边都空，不画空白行。
///
/// 抽成函数是为了让用例直接断言「画中文还是画码」——控件树里取文字比这句判据脆得多，
/// 而 `Element` 的文本借用又要求这里返回**拥有**的 `String`（`text_role_owned`）。
pub(super) fn reason_text(catalog: Catalog, view: &FailureView) -> Option<String> {
    failure_detail(
        view.reason.as_ref(),
        &view.detail,
        FailureDomain::Content,
        catalog,
    )
}

pub(crate) fn loading<'a>(ui: &'a Ui, catalog: Catalog) -> Element<'a, PageMessage> {
    centered(
        column![
            frame::text_role_centered(
                ui,
                TypeRole::TitleMedium,
                true,
                catalog.text(Key::ContentLoading),
                ui.color(Role::OnSurface)
            ),
            frame::text_role_centered(
                ui,
                TypeRole::BodySmall,
                false,
                catalog.text(Key::ContentLoadingHint),
                ui.color(Role::OnSurfaceVariant)
            ),
            buttons::text(
                ui,
                Button::new(
                    catalog.text(Key::ContentRetry),
                    intent(ContentMessage::Retry)
                )
            ),
        ]
        .spacing(ui.space(Space::X3))
        .width(Length::Fill)
        .align_x(Alignment::Center),
    )
}

/// 空态（真 `EmptyState`：CTA 是标准 Filled 按钮）。
pub(crate) fn empty<'a>(ui: &'a Ui, catalog: Catalog) -> Element<'a, PageMessage> {
    centered(empty_state(
        ui,
        EmptyState::new(
            IconKind::Search,
            catalog.text(Key::ContentEmptyTitle),
            catalog.text(Key::ContentEmptyBody),
        )
        .action(
            catalog.text(Key::ContentRetry),
            intent(ContentMessage::Retry),
        ),
    ))
}

/// 失败态（带原因与重试出口；原因**键化**后再画，M691）。
pub(crate) fn failed<'a>(
    ui: &'a Ui,
    catalog: Catalog,
    view: &FailureView,
) -> Element<'a, PageMessage> {
    let mut body = column![row![
        frame::glyph(IconKind::Error, ui.color(Role::Error), frame::ICON_PX),
        frame::text_role(
            ui,
            TypeRole::TitleSmall,
            true,
            catalog.text(Key::ContentFailedTitle),
            ui.color(Role::Error)
        ),
    ]
    .spacing(ui.space(Space::X2))
    .align_y(Alignment::Center),]
    .spacing(ui.space(Space::X3))
    .width(Length::Fill)
    .align_x(Alignment::Center);
    if let Some(reason) = reason_text(catalog, view) {
        body = body.push(frame::text_role_owned(
            ui,
            TypeRole::BodySmall,
            false,
            reason,
            ui.color(Role::OnSurfaceVariant),
        ));
    }
    body = body
        .push(frame::text_role(
            ui,
            TypeRole::BodySmall,
            false,
            catalog.text(Key::ContentFailedBody),
            ui.color(Role::OnSurfaceVariant),
        ))
        .push(buttons::filled(
            ui,
            Button::new(
                catalog.text(Key::ContentRetry),
                intent(ContentMessage::Retry),
            )
            .leading(IconKind::Refresh),
        ));
    centered(body)
}

fn centered<'a>(content: impl Into<Element<'a, PageMessage>>) -> Element<'a, PageMessage> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
}

/// 未联网态（M162）：与失败态同一套骨架，只是说清「要么联网、要么真的没有」这件事。
/// M691：原因键化后再画（同 [`reason_text`]）。
pub(crate) fn offline<'a>(
    ui: &'a Ui,
    catalog: Catalog,
    view: &FailureView,
) -> Element<'a, PageMessage> {
    let mut body = column![
        row![
            frame::glyph(
                IconKind::Warn,
                ui.color(Role::OnSurfaceVariant),
                frame::ICON_PX
            ),
            frame::text_role(
                ui,
                TypeRole::TitleSmall,
                true,
                catalog.text(Key::ContentOfflineTitle),
                ui.color(Role::OnSurface)
            ),
        ]
        .spacing(ui.space(Space::X2))
        .align_y(Alignment::Center),
        frame::text_role(
            ui,
            TypeRole::BodySmall,
            false,
            catalog.text(Key::ContentOfflineBody),
            ui.color(Role::OnSurfaceVariant)
        ),
    ]
    .spacing(ui.space(Space::X2))
    .align_x(Alignment::Center);
    if let Some(reason) = reason_text(catalog, view) {
        body = body.push(frame::text_role_owned(
            ui,
            TypeRole::BodySmall,
            false,
            reason,
            ui.color(Role::OnSurfaceVariant),
        ));
    }
    body = body.push(buttons::outlined(
        ui,
        Button::new(
            catalog.text(Key::ContentRetry),
            intent(ContentMessage::Retry),
        )
        .leading(IconKind::Refresh),
    ));
    centered(body)
}

/// 状态分派（四态各一支；`Ready` 由调用方画列表 + 详情）。
pub(crate) fn status_body<'a>(
    ui: &'a Ui,
    catalog: Catalog,
    model: &'a Content,
) -> Option<Element<'a, PageMessage>> {
    match &model.status {
        Status::Loading => Some(loading(ui, catalog)),
        Status::Empty => Some(empty(ui, catalog)),
        Status::Failed(view) => Some(failed(ui, catalog, view)),
        // M162：未联网不是「没有结果」，也不是普通失败——单独一屏（标题/正文/图标都不同）
        Status::Offline(view) => Some(offline(ui, catalog, view)),
        Status::Ready => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unlucky_i18n::Lang;
    use unlucky_presenter::dto::{
        content_failure_reason, CF_RATE_LIMITED_WAIT_CODE, ONLINE_OFFLINE_CODE,
    };

    /// **M691 端到端①：内容页网络失败画中文，不画码、也不画 `detail` 原文。**
    ///
    /// 变异证明：把 `reason_text` 退回读 `view.detail` ⇒ 第一条断言（中文句）red；把码直接
    /// 画上去 ⇒ `contains(code)` 那条 red。
    #[test]
    fn a_content_network_failure_is_drawn_as_chinese_not_as_the_code() {
        let reason = content_failure_reason(
            ONLINE_OFFLINE_CODE,
            "connect timed out（core 中文原文）",
            Vec::new(),
        );
        let view = FailureView::of(Some(&reason), "connect timed out（core 中文原文）");

        let zh = reason_text(Lang::ZhCn.catalog(), &view).expect("要画一句原因");
        assert_eq!(zh, "连不上内容站点，检查网络后重试。");
        assert!(!zh.contains(ONLINE_OFFLINE_CODE), "稳定码不许上屏：{zh}");
        assert!(
            !zh.contains("connect timed out"),
            "detail 原文不许上屏（M691 的 P1）：{zh}"
        );

        let en = reason_text(Lang::En.catalog(), &view).expect("英文界面也要有句子");
        assert_eq!(
            en,
            "The content site is unreachable; check your connection and retry."
        );
    }

    /// 码的参数（CurseForge 限流的秒数）真的经 `render_reason` 进句子。
    #[test]
    fn the_rate_limit_seconds_reach_the_drawn_sentence() {
        let reason = content_failure_reason(
            CF_RATE_LIMITED_WAIT_CODE,
            "CurseForge 限流（HTTP 429，Retry-After=7s）",
            vec![("seconds", "7".to_string())],
        );
        let view = FailureView::of(Some(&reason), "");
        assert_eq!(
            reason_text(Lang::ZhCn.catalog(), &view).as_deref(),
            Some("CurseForge 限流了，7 秒后再试。")
        );
    }

    /// 老事件没有码：回退 `detail`（不是空白），并走同一函数（diag 在 stderr，断言在返回值）。
    #[test]
    fn a_legacy_failure_falls_back_to_its_detail() {
        let view = FailureView::legacy("connect timed out");
        assert_eq!(
            reason_text(Lang::ZhCn.catalog(), &view).as_deref(),
            Some("connect timed out")
        );
    }
}
