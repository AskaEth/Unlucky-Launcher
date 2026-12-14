//! MCP 分组的**行渲染器**（M482）：一个行 = 标题 + 控件 + 说明。
//!
//! ## 为什么本文件不叫 `download/rows.rs` 的通用版
//!
//! `download/rows.rs` 已经把六种 `SettingControl` 的画法写全了，本文件那四种是它的子集（`Choice`
//! 本组没有）。**没有**抽成通用渲染器是刻意的（§WIRE2）：那是重构渲染层，会把一个「接入口」的活
//! 变成「改五组共用的画法」。M482 只接 MCP 一页，重复的那点排法（标题 / 控件 / 说明三段）比一次
//! 跨组重构便宜。
//!
//! ## M483：动作行
//!
//! 本文件末尾的 `action_row` 是「生成新令牌」那颗按钮（只发 [`Message::Action`]）。渲染器**不碰秘密的
//! 产生与保存**：明文从 [`super::State::once`] 读、写盘在 `app/update/settings/mcp.rs`。生成之后那一块
//! 「只这一次」回执块在 [`super::once`]（本文件到 400 行硬线了，与状态一起拆了出去）。
//!
//! ## 三段都走 key（契约 (a)）
//!
//! 标题与说明由 [`keys`] 从稳定码现求（presenter 那边 M479 已键化）；认不出码就退回 prose，而本段
//! 迁移后的行 prose 是空串 ⇒ **画空**。开关与按钮的文案走 [`keys::static_label`]（组件层只吃
//! `&'a str`，见那个函数的文档）。
//!
//! ## 拒绝态（非法端口）怎么画
//!
//! 端口行的说明本来就是那条**范围句**（`SettingsMcpRowPortHint`：`1024~65535，只绑 127.0.0.1`）。
//! 所以拒绝态不需要另造一句：把这一行的说明**转成错误色 + 前面挂一颗错误图标**，输入框自己由
//! `Field::error()` 标红（线宽 2dp，同日 Java 组内存框的做法）。**为什么没有专门的「端口不合法」句子**：
//! 本轮不许新建 i18n 键（金表 `catalog/golden/**` 不在本 mission 的 scope 里），而范围句正好是用户
//! 改正输入所需的那条信息；要一句专门的话得另开一条 i18n mission。

use iced::widget::{column, row};
use iced::{Alignment, Element, Length};

use unlucky_design::color::Role;
use unlucky_design::icons::IconKind;
use unlucky_design::spacing::Space;
use unlucky_design::typography::TypeRole;
use unlucky_i18n::Catalog;
use unlucky_presenter::dto::{SettingControl, SettingGroupView, SettingRowView};

use crate::app::components::buttons::{self, Button};
use crate::app::components::inputs::{text_field, Field, FieldVariant};
use crate::app::components::selection::{switch, Switch};
use crate::pages::frame::{glyph_box, text_role_owned, ICON_SMALL_PX};
use crate::pages::Message as PageMessage;
use crate::theme::Ui;

use super::super::frame::{card, divider};
use super::{keys, msg, Message, State};

/// 一行的控件 + 文案（`body` 按 `control` 分发到这里的**唯一**入口）。
pub(super) fn row_of<'a>(
    ui: &'a Ui,
    item: &'a SettingRowView,
    drafts: &'a State,
    catalog: Catalog,
    apply_label: &'a str,
) -> Element<'a, PageMessage> {
    match item.control {
        SettingControl::Toggle => toggle_row(ui, item, catalog),
        SettingControl::Text => text_row(ui, item, drafts, catalog, apply_label),
        SettingControl::ReadOnly => read_only_row(ui, item, catalog),
        // M483：动作行（本组只有「生成新令牌」一个）。点了只发 [`Message::Action`]，写盘与「只显示
        // 一次」都在 `app/update/settings/mcp.rs` —— 渲染器不碰秘密。
        SettingControl::Action => action_row(ui, item, catalog),
        // 本组没有 `Choice` / `Secret`（presenter 的 `mcp_group` 不发它们）。真出现了就退回只读
        // 一行：画一排不写回的 chip 比「这一行读不懂」更糟；凭据行画成只读至少不会漏明文。
        SettingControl::Choice | SettingControl::Secret => read_only_row(ui, item, catalog),
    }
}

/// 整组正文的卡片：一行一个控件，行间一条分隔线。
///
/// 行间距与下载组同一个令牌（`Space::X3`）：本组每行也是「标题 + 控件 + 说明」三段，X2 实测只到
/// 8–9px，分隔线（对比度 1.55:1）撑不起「这是新的一行」。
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

/// 一行的标题（`BodyMedium`）。
fn heading<'a>(ui: &'a Ui, item: &'a SettingRowView, catalog: Catalog) -> Element<'a, PageMessage> {
    text_role_owned(
        ui,
        TypeRole::BodyMedium,
        false,
        keys::label(catalog, item),
        ui.color(Role::OnSurface),
    )
}

/// 一行的说明（`BodySmall`）；`refused` = 这一行的输入被本地校验拒了（见文件头「拒绝态」）。
fn hint<'a>(
    ui: &'a Ui,
    item: &'a SettingRowView,
    catalog: Catalog,
    refused: bool,
) -> Element<'a, PageMessage> {
    let text = keys::description(catalog, item);
    if !refused {
        return text_role_owned(
            ui,
            TypeRole::BodySmall,
            false,
            text,
            ui.color(Role::OnSurfaceVariant),
        );
    }
    row![
        glyph_box(IconKind::Error, ui.color(Role::Error), ICON_SMALL_PX),
        text_role_owned(ui, TypeRole::BodySmall, false, text, ui.color(Role::Error),),
    ]
    .spacing(ui.space(Space::X1))
    .align_y(Alignment::Center)
    .into()
}

/// 标题 + 控件 + 说明（三行一组的常规排法）。
fn block<'a>(
    ui: &'a Ui,
    item: &'a SettingRowView,
    catalog: Catalog,
    control: Element<'a, PageMessage>,
    refused: bool,
) -> Element<'a, PageMessage> {
    column![
        heading(ui, item, catalog),
        control,
        hint(ui, item, catalog, refused)
    ]
    .spacing(ui.space(Space::X1))
    .width(Length::Fill)
    .into()
}

/// 开 / 关两态（本组有两条：`agent.mcp.enabled` / `agent.mcp.allow_write`）。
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
    column![toggle, hint(ui, item, catalog, false)]
        .spacing(ui.space(Space::X1))
        .width(Length::Fill)
        .into()
}

/// 单行文本 + 「应用」按钮：`on_input` 只改草稿，点按钮才校验 + 写盘。
fn text_row<'a>(
    ui: &'a Ui,
    item: &'a SettingRowView,
    drafts: &'a State,
    catalog: Catalog,
    apply_label: &'a str,
) -> Element<'a, PageMessage> {
    let key = item.key.clone();
    let refused = drafts.is_refused(&item.key);
    let field = Field::new(drafts.text_of(item)).variant(FieldVariant::Outlined);
    // 「是这个框有问题」要看得出来：只把下面那行字标红的话，长卡片里那一眼落在错的行上（Java 组
    // 内存框同一条处置）。
    let field = if refused { field.error() } else { field };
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
    block(ui, item, catalog, controls.into(), refused)
}

/// 只读一行：值 = `value_text`（地址行的完整 URL / 本组的兜底画法）。
///
/// URL 用 `BodySmall` + `OnSurface`：**值比说明重一档颜色**——地址行的说明就在它正下方一行，同色同号
/// 会让「值」和「讲值的那句话」读成一段（截图里正是这个形状）。**不截断、不折行控制**：「长 URL 会不会
/// 把一行撑破」是像素问题，交给 `DevDocs/artifacts/mcpui/` 的截图（英文侧比中文长，只能看）。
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
            ui.color(Role::OnSurface),
        ),
        false,
    )
}

/// 动作行：一颗按钮 + 那一行的说明（M483；排法照 `download/rows.rs` 的 `action_row`）。
///
/// 按钮文字走**静态译文**（`Button::new` 只吃 `&'a str`，标题模板没有占位符，"生成新令牌" 正好够用）。
/// 消息里带的是**动作键**（`item.key`），不是 schema 键——本组只有
/// [`super::GENERATE_TOKEN_ACTION`] 一个动作，认不出的键在落点里什么都不做。
fn action_row<'a>(
    ui: &'a Ui,
    item: &'a SettingRowView,
    catalog: Catalog,
) -> Element<'a, PageMessage> {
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
    column![button, hint(ui, item, catalog, false)]
        .spacing(ui.space(Space::X1))
        .width(Length::Fill)
        .into()
}
