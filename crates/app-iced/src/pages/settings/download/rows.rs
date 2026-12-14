//! Downloads 分组的**行渲染器**（M477 从 `download.rs` 拆出来：那边 393 行、离硬线只剩 7 行）。
//!
//! ## 一个行 = 标题 + 控件 + 说明
//!
//! 三段的文案都走 [`keys`]：**有 key 就按当前语言从目录现求，认不出才退回 prose**
//! （presenter 的 `SettingRowView::label` / `description`）。这就是 M477 要修的那个用户可见缺陷：
//! 切到英文之后这一段不该还是中文。
//!
//! ## 为什么标题/说明要套一层 [`marker::tagged`]
//!
//! iced 的 `text` 把自己的原文存在**私有**状态里，用例从控件树读不回来 ⇒「渲染器真的用了
//! `keys::label`」这件事没有断言。`marker` 把画出去的那串字挂到 `Tree::state` 上，于是
//! `keys_tests.rs` 能顺着真控件树把文案读回来（范式同 `app/view/toast.rs` 的 `CapsuleState`）。
//! 这一层是**透明**的：`layout` / `draw` / `update` 全部原样转交给子节点。
//!
//! ## 为什么只有标题/按钮能用「静态译文」，说明不能
//!
//! `Button::new` / `Switch::new` / `Chip::filter` 只吃 `&'a str`（组件层的签名），本地 `String`
//! 借不进去。它们的文案都是**没有占位符的短句**（标题 / 档位），所以走
//! [`keys::static_label`]：那是 `Catalog::text` 的 `&'static str`，与语言同步且不需要分配。
//! 说明一定带 `{raw}` 这类占位符 ⇒ 只能 [`keys::description`] 现拼（`text` 控件吃 `String`）。
//!
//! ## 抓得住 / 抓不住
//!
//! 抓得住：文案跟着语言与 args 变、第二段（「原值 … 生效」）单独成段、认不出的码退回 prose。
//! 抓不住：像素层面的折行与截断（英文比中文长，只能靠截图看，见 `DevDocs/artifacts/settingskey/`）。

use iced::widget::{column, row};
use iced::{Alignment, Element, Length};

use unlucky_design::color::Role;
use unlucky_design::spacing::Space;
use unlucky_design::typography::TypeRole;
use unlucky_i18n::{Catalog, Key};
use unlucky_presenter::dto::{SettingControl, SettingGroupView, SettingRowView};

use crate::app::components::buttons::{self, Button};
use crate::app::components::inputs::{text_field, Field, FieldVariant};
use crate::app::components::selection::{chip, switch, Chip, Switch};
use crate::pages::frame::text_role_owned;
use crate::pages::Message as PageMessage;
use crate::theme::Ui;

use super::super::frame::{card, divider};
use super::marker;
use super::{keys, msg, secret, Message, State};

/// 一行的控件 + 文案（`body` 按 `control` 分发到这里的**唯一**入口）。
///
/// 不叫 `row`：那个名字被 `iced::widget::row` 占了（`use` 与本地 `fn` 撞名是编译错误）。
pub(super) fn row_of<'a>(
    ui: &'a Ui,
    item: &'a SettingRowView,
    drafts: &'a State,
    catalog: Catalog,
    apply_label: &'a str,
) -> Element<'a, PageMessage> {
    match item.control {
        SettingControl::Toggle => toggle_row(ui, item, catalog),
        SettingControl::Choice => choice_row(ui, item, catalog),
        SettingControl::Text => text_row(ui, item, drafts, catalog, apply_label),
        SettingControl::ReadOnly => read_only_row(ui, item, catalog),
        SettingControl::Action => action_row(ui, item, catalog),
        SettingControl::Secret => secret_row(ui, item, drafts, catalog),
    }
}

/// 整组正文的卡片：一行一个控件，行间一条分隔线（间距契约见 `body` 的文档）。
pub(super) fn card_of<'a>(
    ui: &'a Ui,
    group: &'a SettingGroupView,
    drafts: &'a State,
    catalog: Catalog,
    apply_label: &'a str,
) -> Element<'a, PageMessage> {
    let mut stacked = column![].spacing(ui.space(Space::X3)).width(Length::Fill);
    for (index, item) in group.rows.iter().enumerate() {
        if index > 0 {
            stacked = stacked.push(divider(ui));
        }
        stacked = stacked.push(row_of(ui, item, drafts, catalog, apply_label));
    }
    card(ui, stacked)
}

/// 一行的标题（`BodyMedium`）。码认不出（老快照 / 表格里没这条码）时退回 prose——本段迁移后的行
/// prose 是空串，于是那一格画空（契约 (a)，见 presenter 的 `SettingRowView` 文档）。
fn heading<'a>(ui: &'a Ui, item: &'a SettingRowView, catalog: Catalog) -> Element<'a, PageMessage> {
    let text = keys::label(catalog, item);
    marker::tagged(
        text_role_owned(
            ui,
            TypeRole::BodyMedium,
            false,
            text.clone(),
            ui.color(Role::OnSurface),
        ),
        &text,
    )
}

/// 一行的说明（`BodySmall`；P3-5 那句「原值 X 已按出厂 N 生效」是它的**第二段**）。
fn hint<'a>(ui: &'a Ui, item: &'a SettingRowView, catalog: Catalog) -> Element<'a, PageMessage> {
    let text = keys::description(catalog, item);
    marker::tagged(
        text_role_owned(
            ui,
            TypeRole::BodySmall,
            false,
            text.clone(),
            ui.color(Role::OnSurfaceVariant),
        ),
        &text,
    )
}

/// 标题 + 控件 + 说明（三行一组的常规排法）。
fn block<'a>(
    ui: &'a Ui,
    item: &'a SettingRowView,
    catalog: Catalog,
    control: Element<'a, PageMessage>,
) -> Element<'a, PageMessage> {
    column![heading(ui, item, catalog), control, hint(ui, item, catalog)]
        .spacing(ui.space(Space::X1))
        .width(Length::Fill)
        .into()
}

/// 开 / 关两态（M697 起本组有 Toggle 行：`download.prefetch_versions`）。
fn toggle_row<'a>(
    ui: &'a Ui,
    item: &'a SettingRowView,
    catalog: Catalog,
) -> Element<'a, PageMessage> {
    let key = item.key.clone();
    let label = keys::static_label(catalog, item.label_key.as_deref(), &item.label);
    let toggle = switch(
        ui,
        Switch::new(
            label,
            item.flag,
            msg(Message::Set {
                key,
                // schema 的 Bool 键认 `true` / `false`（`settings::parse_value` 也认 on/off/1/0）。
                value: (!item.flag).to_string(),
            }),
        ),
    );
    column![toggle, hint(ui, item, catalog)]
        .spacing(ui.space(Space::X1))
        .width(Length::Fill)
        .into()
}

/// 分段单选：一个选项一颗 filter chip，选中的那颗是当前值。
///
/// chip 上画的是**值原文**（`auto` / `8` / `off`），不是显示名：要翻显示名就得把「显示名」与
/// 「写回值」拆成两条路（`Message::Set` 送的永远是写回值）。本组的选项全是 schema 档位值，
/// 没有可翻的散文——`SettingRowView::options_keys` 留空就是这个意思。
fn choice_row<'a>(
    ui: &'a Ui,
    item: &'a SettingRowView,
    catalog: Catalog,
) -> Element<'a, PageMessage> {
    let mut options = row![]
        .spacing(ui.space(Space::X2))
        .align_y(Alignment::Center);
    for (index, option) in item.options.iter().enumerate() {
        let selected = i32::try_from(index)
            .map(|index| index == item.selected)
            .unwrap_or(false);
        let key = item.key.clone();
        let value = option.clone();
        options = options.push(chip(
            ui,
            Chip::filter(option, selected, msg(Message::Set { key, value })),
        ));
    }
    block(ui, item, catalog, options.into())
}

/// 单行文本 + 「应用」按钮（`on_input` 只改草稿，点按钮 / 回车才写盘）。
fn text_row<'a>(
    ui: &'a Ui,
    item: &'a SettingRowView,
    drafts: &'a State,
    catalog: Catalog,
    apply_label: &'a str,
) -> Element<'a, PageMessage> {
    let key = item.key.clone();
    let field = Field::new(drafts.text_of(item)).variant(FieldVariant::Outlined);
    let input = text_field(ui, field, move |value| {
        msg(Message::Edit {
            key: key.clone(),
            value,
        })
    });
    let apply = buttons::text(
        ui,
        Button::new(
            apply_label,
            msg(Message::Commit {
                key: item.key.clone(),
            }),
        ),
    );
    let controls = row![input, apply]
        .spacing(ui.space(Space::X2))
        .align_y(Alignment::Center)
        .width(Length::Fill);
    block(ui, item, catalog, controls.into())
}

/// 只读一行（本组没有；`SettingControl` 是穷尽枚举）。
fn read_only_row<'a>(
    ui: &'a Ui,
    item: &'a SettingRowView,
    catalog: Catalog,
) -> Element<'a, PageMessage> {
    block(
        ui,
        item,
        catalog,
        text_role_owned(
            ui,
            TypeRole::BodySmall,
            false,
            item.value_text.clone(),
            ui.color(Role::OnSurfaceVariant),
        ),
    )
}

/// 凭据行（M735）：密码式输入 + 「保存」/「清除」两颗按钮。
///
/// **值不回显**：输入框只拿页面内存里的草稿（初始为空）；已配置时画一串圆点**占位**
/// （`SettingRowView::flag`），文件里的 Key 从不传到这一层。「保存 / 清除」走页面侧
/// `SettingStore`（[`Message::SecretSave`] / [`Message::SecretClear`]），明文不进 `AppCommand`。
///
/// 写盘失败时整行下方画一句按语言现求的回执（`{reason}` 来自 core 的码 + 原文 + args）。
fn secret_row<'a>(
    ui: &'a Ui,
    item: &'a SettingRowView,
    drafts: &'a State,
    catalog: Catalog,
) -> Element<'a, PageMessage> {
    let key = item.key.clone();
    let field = Field::new(drafts.secret_text())
        .variant(FieldVariant::Outlined)
        .secure(true)
        .placeholder(if item.flag { secret::MASK } else { "" });
    let input = text_field(ui, field, move |value| {
        msg(Message::SecretEdit {
            key: key.clone(),
            value,
        })
    });
    let save = buttons::tonal(
        ui,
        Button::new(
            catalog.text(Key::SettingsOnlineCfKeySave),
            msg(Message::SecretSave {
                key: item.key.clone(),
            }),
        ),
    );
    let clear = buttons::text(
        ui,
        Button::new(
            catalog.text(Key::SettingsOnlineCfKeyClear),
            msg(Message::SecretClear {
                key: item.key.clone(),
            }),
        ),
    );
    let controls = row![input, save, clear]
        .spacing(ui.space(Space::X2))
        .align_y(Alignment::Center)
        .width(Length::Fill);
    let mut stacked = column![
        heading(ui, item, catalog),
        controls,
        hint(ui, item, catalog)
    ]
    .spacing(ui.space(Space::X1))
    .width(Length::Fill);
    if let Some(failure) = drafts.secret_failure() {
        let reason = crate::pages::settings::ai::keys::reason(catalog, failure);
        let line = catalog.render(
            Key::SettingsOnlineCfKeySaveFailed,
            &[("reason", reason.as_str())],
        );
        stacked = stacked.push(text_role_owned(
            ui,
            TypeRole::BodySmall,
            false,
            line,
            ui.color(Role::Error),
        ));
    }
    stacked.into()
}

/// 动作按钮（「重新检测地区」）。
fn action_row<'a>(
    ui: &'a Ui,
    item: &'a SettingRowView,
    catalog: Catalog,
) -> Element<'a, PageMessage> {
    // 按钮文字走**静态译文**（`Button::new` 只吃 `&'a str`；标题模板没有占位符，正好够用）。
    // 没 key 时退回 prose（= 码本身），与标题那一路同一判据。
    let label = keys::static_label(catalog, item.label_key.as_deref(), &item.label);
    let button = buttons::tonal(
        ui,
        Button::new(
            label,
            msg(Message::Action {
                key: item.key.clone(),
            }),
        ),
    );
    column![button, hint(ui, item, catalog)]
        .spacing(ui.space(Space::X1))
        .width(Length::Fill)
        .into()
}
