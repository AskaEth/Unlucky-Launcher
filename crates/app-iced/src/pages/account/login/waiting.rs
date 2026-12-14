//! 两条**等待中**面板（设备码 / 授权码）：码与链接、倒计时行、以及回退说明那一行。
//!
//! 从这里搬出来的是「同一次登录里用户要盯着看的那两块」：两者共用 `countdown_line` 与
//! 「码/链接都可复制」的动作行，边界就在「等待」与「终局」（失败/成功，仍在 `login.rs`）之间。
//! 路径不变：入口仍是 `login::panel`，本模块是它的私有实现。

use iced::widget::{column, row};
use iced::{Alignment, Element};

use unlucky_design::color::Role;
use unlucky_design::spacing::Space;
use unlucky_design::typography::TypeRole;
use unlucky_i18n::{Catalog, Key};
use unlucky_presenter::dto::BrowserLoginNote;

use crate::app::components::buttons::{self, Button};
use crate::pages::frame;
use crate::theme::Ui;

use crate::pages::Message as PageMessage;

use crate::pages::account::Message as Account;

use super::browser_note_text;

/// 设备码等待态：码 + 链接 + 倒计时（`note` = 回退说明）。
pub(super) fn device_code<'a>(
    ui: &'a Ui,
    code: &'a str,
    link: &'a str,
    countdown: &'a str,
    expired: bool,
    note: Option<BrowserLoginNote>,
    catalog: Catalog,
) -> Element<'a, PageMessage> {
    let mut actions = row![
        buttons::tonal(
            ui,
            Button::new(
                catalog.text(Key::AccountDeviceCodeCopy),
                Account::Copy(code.to_string()).into_page(),
            )
        ),
        buttons::outlined(
            ui,
            Button::new(
                catalog.text(Key::AccountDeviceLinkCopy),
                Account::Copy(link.to_string()).into_page(),
            )
        ),
    ]
    .spacing(ui.space(Space::X2))
    .align_y(Alignment::Center);

    if expired {
        actions = actions.push(buttons::filled(
            ui,
            Button::new(
                catalog.text(Key::AccountDeviceRetry),
                Account::StartDevice.into_page(),
            ),
        ));
    }
    actions = actions.push(buttons::text(
        ui,
        Button::new(
            catalog.text(Key::AccountDeviceCancel),
            Account::Cancel.into_page(),
        ),
    ));

    let mut body = column![
        frame::text_role(
            ui,
            TypeRole::LabelMedium,
            false,
            catalog.text(Key::AccountDeviceCodeLabel),
            ui.color(Role::OnSurfaceVariant),
        ),
        frame::text_role(
            ui,
            TypeRole::HeadlineSmall,
            true,
            code,
            ui.color(Role::OnSurface),
        ),
        frame::text_role(
            ui,
            TypeRole::BodySmall,
            false,
            link,
            ui.color(Role::OnSurfaceVariant),
        ),
        countdown_line(ui, countdown, expired),
        frame::text_role(
            ui,
            TypeRole::BodySmall,
            false,
            catalog.text(Key::AccountDeviceHint),
            ui.color(Role::OnSurfaceVariant),
        ),
    ]
    .spacing(ui.space(Space::X3));
    // 回退说明放在**动作行之前**：它解释的是「这个面板为什么是设备码」，
    // 用户读完再决定复制码/取消（放在按钮下面会像脚注，读不到）。
    if let Some(text) = note_text(ui, note, catalog) {
        body = body.push(text);
    }
    frame::card(ui, body.push(actions))
}

/// 授权码等待态：浏览器已拉起，链接可复制；过期可重试。
pub(super) fn browser<'a>(
    ui: &'a Ui,
    link: &'a str,
    countdown: &'a str,
    expired: bool,
    catalog: Catalog,
) -> Element<'a, PageMessage> {
    let mut actions = row![buttons::outlined(
        ui,
        Button::new(
            catalog.text(Key::AccountDeviceLinkCopy),
            Account::Copy(link.to_string()).into_page(),
        )
    )]
    .spacing(ui.space(Space::X2))
    .align_y(Alignment::Center);
    if expired {
        actions = actions.push(buttons::filled(
            ui,
            Button::new(
                catalog.text(Key::AccountDeviceRetry),
                Account::StartBrowser.into_page(),
            ),
        ));
    }
    actions = actions.push(buttons::text(
        ui,
        Button::new(
            catalog.text(Key::AccountDeviceCancel),
            Account::Cancel.into_page(),
        ),
    ));

    let body = column![
        frame::text_role(
            ui,
            TypeRole::BodyMedium,
            false,
            catalog.text(Key::AccountDeviceBrowserHint),
            ui.color(Role::OnSurface),
        ),
        frame::text_role(
            ui,
            TypeRole::BodySmall,
            false,
            link,
            ui.color(Role::OnSurfaceVariant),
        ),
        countdown_line(ui, countdown, expired),
        actions,
    ]
    .spacing(ui.space(Space::X3));
    frame::card(ui, body)
}

/// 倒计时 / 过期提示（**这一行是「不得只转圈」的落点**；文案由模型拼好，这里只定颜色与强调）。
fn countdown_line<'a>(ui: &'a Ui, text: &'a str, expired: bool) -> Element<'a, PageMessage> {
    if expired {
        return frame::text_role(ui, TypeRole::LabelMedium, true, text, ui.color(Role::Error));
    }
    frame::text_role(
        ui,
        TypeRole::LabelMedium,
        false,
        text,
        ui.color(Role::OnSurfaceVariant),
    )
}

/// 回退说明那一行（`None` = 没有这回事）。
fn note_text<'a>(
    ui: &'a Ui,
    note: Option<BrowserLoginNote>,
    catalog: Catalog,
) -> Option<Element<'a, PageMessage>> {
    let note = note?;
    // 用正文色而不是 `Error`：这不是失败态（设备码接着跑），画成红色会让人以为登录已经挂了。
    Some(frame::text_role(
        ui,
        TypeRole::BodySmall,
        false,
        browser_note_text(note, catalog),
        ui.color(Role::OnSurfaceVariant),
    ))
}
