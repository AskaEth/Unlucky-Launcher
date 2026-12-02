//! 「把旧目录的资料搬过来」这一块（M490）：一句说明 + 计划 / 收据 + 两颗按钮。
//!
//! ## 这一块为什么在**保存按钮下面**
//!
//! 它就是那句「旧目录里的实例与其它配置不会自动搬过去」的**下一步动作**。顺序照着用户的思路排：
//! 改根 → 保存 → 「旧目录还在」 → 「那怎么办」 → 这里。所以它排在三行只读之前（那三行是「本进程到底
//! 在用哪个目录」的参考面板，放最后收尾）。
//!
//! ## 为什么按钮文案是静态的、数字在它上面那一行
//!
//! [`Button::new`] 收的是 `&'a str`（`'a` = 返回的 `Element<'a>` 的生命周期），现拼的
//! `String` 递不进去。数字因此写在上一行（[`Key::SettingsDataMigratePlanSummary`]），按钮只说动作——
//! 「复制这些文件」。这也顺带避免了「按钮上写 1284、上面那行写 1,284」这种两处不一致。
//!
//! ## 状态互斥
//!
//! 五个分支各自最多出现一个（优先级从上到下）：有结局就画结局、否则有计划画计划、否则画被拒原因、
//! 否则画「点一下看看」、最后是「先把数据根改到别处并保存」。**绝不同时出现两组按钮**。
//!
//! ## 句子为什么先纯函数拼、再交给 iced
//!
//! [`outcome_text`] / [`blocked_text`] 不碰 iced：截图只能证明「画出来了」，而它们能被断言证明
//! 「数字真的进了句子」（`view/tests.rs`）。这一层与 `data.rs` 的 `receipt` / `rows` 同一种切法。

use iced::widget::{column, row};
use iced::{Element, Length, Padding};

use unlucky_design::color::Role;
use unlucky_design::spacing::Space;
use unlucky_design::typography::TypeRole;
use unlucky_i18n::catalog::{Catalog, Key};

use crate::app::components::buttons::{self, Button};
use crate::pages::frame;
use crate::pages::frame::BASE;
use crate::theme::Ui;

use super::super::super::data_state;
use super::super::{msg, Message};
use super::state::{Blocked, Outcome, Planned};

/// 这一块（含一句说明 + 当前状态那一组）。
///
/// 可见性 `pub(crate)` 而不是 `pub(super)`：调用点在 [`super::super::view`]（`general/data.rs`），
/// 它是本模块的**祖父**模块，`pub(super)`（= `data::migrate`）看不到它。
pub(crate) fn block<'a>(
    ui: &'a Ui,
    catalog: &Catalog,
    state: &'a data_state::State,
    values: &data_state::View,
) -> Element<'a, crate::pages::Message> {
    let migrate = state.migrate();
    let mut column_ = column![
        line(
            ui,
            TypeRole::BodyMedium,
            catalog.text(Key::SettingsDataMigrateTitle).to_string(),
            ui.color(Role::OnSurface),
        ),
        line(
            ui,
            TypeRole::BodySmall,
            catalog.text(Key::SettingsDataMigrateHint).to_string(),
            ui.color(Role::OnSurfaceVariant),
        ),
    ]
    .spacing(ui.space(Space::X1))
    .width(Length::Fill)
    .padding(Padding::from([ui.space(Space::X2), 0.0]));

    if let Some(busy) = migrate.busy() {
        // 正在后台复制：只画一句进度（复制期间不摆按钮，见 `migrate/state.rs` 的 `begin`）。
        column_ = column_.push(line(
            ui,
            TypeRole::BodySmall,
            catalog.render(
                Key::SettingsDataMigrateRunning,
                &[("files", &thousands(busy.files))],
            ),
            ui.color(Role::OnSurfaceVariant),
        ));
    } else if let Some(outcome) = migrate.outcome() {
        column_ = column_.push(outcome_lines(ui, catalog, outcome));
    } else if let Some(planned) = migrate.planned() {
        column_ = column_.push(plan_lines(ui, catalog, planned));
    } else if let Some(blocked) = migrate.blocked() {
        column_ = column_.push(line(
            ui,
            TypeRole::BodySmall,
            blocked_text(catalog, blocked),
            ui.color(Role::Error),
        ));
    } else if values.moved {
        column_ = column_.push(buttons::filled(
            ui,
            Button::new(
                catalog.text(Key::SettingsDataMigrateCheck),
                msg(Message::MigrateCheck),
            )
            .base(BASE),
        ));
    } else {
        // 还没把数据根改到别处（或者钉了根 ⇒ 根本改不了）：这一格现在没有动作可做
        // （也不摆一颗点了只会被拒的按钮）。钉根那一句单独说，见 [`idle_text`]。
        column_ = column_.push(line(
            ui,
            TypeRole::BodySmall,
            idle_text(catalog, values).to_string(),
            ui.color(Role::OnSurfaceVariant),
        ));
    }

    column_.into()
}

/// 「现在没有动作可做」那一句：**钉根（`--data-dir`）下不许说「先把上面的数据目录改到别处并保存」**
/// ——同一张卡片的上半句刚说那三样是只读的（M501 r1 复审 P2-1：本 diff 把「没用的指令」升级成了
/// 「做不到的指令」）。
///
/// 抽成纯函数是为了能断言（`view/tests.rs`）：截图只能证明这块画出**一句话**，证明不了是**哪一句**。
fn idle_text<'a>(catalog: &'a Catalog, values: &data_state::View) -> &'a str {
    catalog.text(if values.pinned {
        Key::SettingsDataMigratePinned
    } else {
        Key::SettingsDataMigrateNeedsSave
    })
}

/// 计划态：从哪到哪 + 多少 + 两颗按钮。
fn plan_lines<'a>(
    ui: &'a Ui,
    catalog: &Catalog,
    planned: &Planned,
) -> Element<'a, crate::pages::Message> {
    let summary = &planned.summary;
    let folders = summary
        .partitions
        .iter()
        .map(|partition| partition.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let mut group = column![
        line(
            ui,
            TypeRole::BodySmall,
            catalog.render(
                Key::SettingsDataMigratePlanFrom,
                &[("path", &summary.from.display().to_string())],
            ),
            ui.color(Role::OnSurfaceVariant),
        ),
        line(
            ui,
            TypeRole::BodySmall,
            catalog.render(
                Key::SettingsDataMigratePlanTo,
                &[("path", &summary.to.display().to_string())],
            ),
            ui.color(Role::OnSurfaceVariant),
        ),
        line(
            ui,
            TypeRole::BodySmall,
            catalog.render(
                Key::SettingsDataMigratePlanSummary,
                &[
                    ("files", &thousands(summary.files)),
                    ("size", &human_size(summary.bytes)),
                    ("folders", &folders),
                ],
            ),
            ui.color(Role::OnSurface),
        ),
    ]
    .spacing(ui.space(Space::X1))
    .width(Length::Fill);
    // r1 复审第三条 + r2 P2-1：**游戏目录（存档 / 模组）这一轮不搬**，而且这句话的落点必须是
    // **旧根**——换数据根时游戏目录跟着根走，存档留在旧根里；写成新根等于给用户一个具体但错的
    // 目录（他去看，是空的），那比不说更坏。
    group = group.push(line(
        ui,
        TypeRole::BodySmall,
        catalog.render(
            Key::SettingsDataMigrateGameHome,
            &[("path", &planned.from.game_home.display().to_string())],
        ),
        ui.color(Role::OnSurfaceVariant),
    ));
    // 再交代另一半：新根的同名目录下次启动是空的（两句话合起来才是完整的真话）。
    // 只有两侧真的不同才说——用户设了 `core.game_home` 时两个根共用一个游戏目录，这时
    // 「新根那个是空的」就是假话。
    if planned.from.game_home != planned.to.game_home {
        group = group.push(line(
            ui,
            TypeRole::BodySmall,
            catalog.render(
                Key::SettingsDataMigrateGameHomeNew,
                &[("path", &planned.to.game_home.display().to_string())],
            ),
            ui.color(Role::OnSurfaceVariant),
        ));
    }
    if summary.skipped > 0 {
        group = group.push(line(
            ui,
            TypeRole::BodySmall,
            catalog.render(
                Key::SettingsDataMigratePlanSkipped,
                &[("skipped", &thousands(summary.skipped))],
            ),
            ui.color(Role::OnSurfaceVariant),
        ));
    }
    group = group.push(
        row![
            buttons::filled(
                ui,
                Button::new(
                    catalog.text(Key::SettingsDataMigrateRun),
                    msg(Message::MigrateRun),
                )
                .base(BASE),
            ),
            buttons::outlined(
                ui,
                Button::new(
                    catalog.text(Key::SettingsDataMigrateCancel),
                    msg(Message::MigrateDismiss),
                )
                .base(BASE),
            ),
        ]
        .spacing(ui.space(Space::X1)),
    );
    group.into()
}

/// 结局四支：完成（收据四行）/ 被拒 / 已回滚 / 回滚也失败。
fn outcome_lines<'a>(
    ui: &'a Ui,
    catalog: &Catalog,
    outcome: &Outcome,
) -> Element<'a, crate::pages::Message> {
    let done = matches!(outcome, Outcome::Done(_));
    let mut group = column![].spacing(ui.space(Space::X1)).width(Length::Fill);
    for (index, text) in outcome_text(catalog, outcome).into_iter().enumerate() {
        let role = if !done {
            Role::Error
        } else if index == 0 {
            // 收据第一行是「搬了多少」：主色，与下面的记录行分开层级。
            Role::OnSurface
        } else {
            Role::OnSurfaceVariant
        };
        group = group.push(line(ui, TypeRole::BodySmall, text, ui.color(role)));
    }
    group.into()
}

/// 结局 → 几句人话（纯函数：**不碰 iced**，用例直接断言「数字进没进句子」）。
///
/// 顺序就是画面上的顺序。成功那一支五行各说一件事：搬了多少 / **游戏目录没动**（r1 复审第三条：
/// 不许让收据暗示「存档也搬过去了」）/ 失败多少 / 两个记录文件在哪 / 什么时候生效。失败三支各一句，
/// 但都要说清「旧根怎么样了」——那是用户唯一真正关心的事。
pub(super) fn outcome_text(catalog: &Catalog, outcome: &Outcome) -> Vec<String> {
    match outcome {
        Outcome::Done(receipt) => {
            let mut lines = vec![
                catalog.render(
                    Key::SettingsDataMigrateDone,
                    &[
                        ("files", &thousands(receipt.files)),
                        ("size", &human_size(receipt.bytes)),
                        ("to", &receipt.to.display().to_string()),
                    ],
                ),
                // 存档在哪：**旧**根（r2 复审 P2-1）。
                catalog.render(
                    Key::SettingsDataMigrateDoneGameHome,
                    &[("path", &receipt.old_game_home.display().to_string())],
                ),
            ];
            // 另一半：新根那个下次启动是空的（两侧相同时不说，见 `plan_lines` 的同一处注释）。
            if receipt.old_game_home != receipt.new_game_home {
                lines.push(catalog.render(
                    Key::SettingsDataMigrateGameHomeNew,
                    &[("path", &receipt.new_game_home.display().to_string())],
                ));
            }
            // 「失败多少」那一句：这一步是全有全无，成功后它就是 0，**照样写出来**——
            // 收据要能一眼看出「没有跳过任何文件」。
            lines.push(catalog.render(
                Key::SettingsDataMigrateDoneFailed,
                &[("failed", &thousands(0))],
            ));
            lines.push(catalog.render(
                Key::SettingsDataMigrateDoneRecords,
                &[
                    ("receipt", &receipt.receipt_path.display().to_string()),
                    ("pointer", &receipt.pointer_path.display().to_string()),
                ],
            ));
            // 重启语义：复制完这一节的三行只读**不许**变（`data_state` 纪律 3）。
            lines.push(
                catalog
                    .text(Key::SettingsDataMigrateDoneRestart)
                    .to_string(),
            );
            lines
        }
        Outcome::Refused { .. } => vec![catalog.text(Key::SettingsDataMigrateRefused).to_string()],
        Outcome::RolledBack { files, .. } => vec![catalog.render(
            Key::SettingsDataMigrateRolledBack,
            &[("files", &thousands(*files))],
        )],
        Outcome::Stuck { to, .. } => vec![catalog.render(
            Key::SettingsDataMigrateStuck,
            &[("to", &to.display().to_string())],
        )],
    }
}

/// 出计划被拒的三句（每句都说下一步）。
fn blocked_text(catalog: &Catalog, blocked: Blocked) -> String {
    catalog
        .text(match blocked {
            Blocked::Unresolved => Key::SettingsDataMigrateUnresolved,
            Blocked::SameRoot => Key::SettingsDataMigrateSameRoot,
            Blocked::Refused => Key::SettingsDataMigrateRefused,
        })
        .to_string()
}

/// 一行说明（owned：路径与数字都是现算的）。
fn line<'a>(
    ui: &'a Ui,
    role: TypeRole,
    text: String,
    color: iced::Color,
) -> Element<'a, crate::pages::Message> {
    frame::text_role_owned(ui, role, false, text, color)
}

/// 千位分隔（`1284` → `1,284`）：数字要在界面上**一眼可核**，四位数连在一起读着容易错位。
fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// 字节数 → 人话体积（1_934_522_368 → `1.8 GB`，按 1 KiB = 1024 B，保留一位小数）。
///
/// 与 `general::format_size` 同一口径但是**另一份实现**：那个函数是模块私有的（`general.rs` 不在
/// 本 mission 的 scope 里），而这一块要显示的是 GB 级的数据目录。收回一份的方向是把它提成
/// `general` 的 `pub(super)`，等下次动 `general.rs` 时一并做。
fn human_size(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    let size = bytes as f64;
    if size >= KIB * KIB * KIB {
        format!("{:.1} GB", size / (KIB * KIB * KIB))
    } else if size >= KIB * KIB {
        format!("{:.1} MB", size / (KIB * KIB))
    } else if size >= KIB {
        format!("{:.1} KB", size / KIB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
#[path = "view/tests.rs"]
mod tests;
