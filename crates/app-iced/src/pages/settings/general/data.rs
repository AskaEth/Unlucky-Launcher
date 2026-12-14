//! 设置页「通用 → 数据目录」一节（M488）：三档选择 + 自定义根 + 三行只读。
//!
//! ## 为什么这一节是**自绘**的，不接 `SettingGroupView` 快照渲染器
//!
//! presenter 侧曾经有一份 `data` 组**行模型**（choice / text / 三行 read-only，M520 已删——它没有
//! 渲染器）。接它意味着在 iced 里造一个通用快照渲染器（M487 估 1000~1700 行），而 `java` / `ai`
//! 两条线已经证明**自绘那面更强**（快照装不下「生效值 + 来源层 + 拒绝原因」）。所以这一节照
//! `pages/settings/java/**` 的做法：直接读写 `SettingStore`（[`super::data_store`]），草稿与回执住在
//! [`super::data_state::State`]（`Groups.general` 那一格）；`core.data_mode` / `core.data_custom_root`
//! 两个键由本节、`ull config set` 与 presenter 的 `settings::set` 共写**同一份文件**。
//!
//! ## 三件事的可见性
//!
//! | 事 | 界面上的落点 |
//! |---|---|
//! | 现在存的是哪一档 | 三枚 chip 的选中态（草稿优先） |
//! | 自定义根存的是什么 | 输入框（`custom` 之外**禁用**，见下） |
//! | 这一次运行真的在用哪个目录 | 底部三行只读（**保存不会让它们变**） |
//!
//! ## 为什么输入框在 `portable` / `standard` 下是**禁用**而不是隐藏
//!
//! 隐藏会让「我上次填的路径是什么」无从确认，而且切到 `custom` 时版面会突然长出一行（卡片内跳动）。
//! 禁用（[`Interaction::Disabled`]）同时说了两件事：这一格**现在不生效**、值还在。它真的点不动
//! （`text_field` 在禁用态把 `on_input` 摘掉），不是只变灰。
//!
//! ## 「改数据根要重启」怎么落到画面上
//!
//! 保存成功后这一节只做一件事：把回执换成 [`Key::SettingsDataSavedRestart`]，而底部三行**不动**
//! （[`super::data_state::State::commit_ok`] 只换「文件里的选择」，生效值在构造时算一次就不动）。
//! 也就是说画面上的三条路径与那句「下次启动生效」永远自洽——不允许出现「保存之后这里就变成新目录」。
//! （钉根下这一句**不出现**：那时它恒假，见下面 M501 那一节。）
//!
//! ## M490：那句警告下面的**显式动作**
//!
//! 保存并换根之后，回执会多一句「旧目录里的实例与其它配置不会自动搬过去，仍旧在 `{old}`」。这句话
//! 下面紧跟着一块「把旧目录的资料搬过来」（[`migrate::view::block`]）：点「看一下要复制什么」→
//! 只读地扫出「几个文件 / 多大 / 从哪到哪」→ 点「复制这些文件」→ 真的复制（core 那一版**只复制、
//! 绝不删旧根**，失败自动回滚）+ 一行可核的收据。
//!
//! 三个界面事实跟着这条动作走：①没改过数据根时这块只说明「先把上面改到别处并保存」，不摆一颗
//! 点了只会被拒的按钮；②复制完**三行只读仍然不变**（下次启动才生效，收据里另给一句）；
//! ③收据的四个数字（搬了多少 / 失败多少 / 收据在哪 / 指针在哪）全部来自真实统计。
//!
//! ## M501：钉根（`--data-dir`）下这一节**只读**
//!
//! 钉根是**命令行参数**，运行期改不了；更要紧的是钉根时启动解析走 `portable_data(X)`——模式硬写
//! `Portable`、根只认 `X`，于是 `core.data_mode` / `core.data_custom_root` 在钉根下**永远不生效**。
//! 也就是说：这两个模式 chip、自定义根输入框与「保存」在钉根下**本质上是不可能生效的控件**，而那句
//! 「下次启动生效」对它们恒假。所以钉根时（`View::pinned`）：
//!
//! - 三枚 chip / 输入框 / 保存按钮**禁用但可见**（隐藏会让人以为功能没了，见下面「为什么禁用」）；
//! - 顶部多一行说明为什么（[`Key::SettingsDataPinnedNote`]，全仓只此一处）；
//! - 回执里**不再**出现那句「下次启动生效」（实现在 [`text`]）；
//! - 三行只读**照旧显示**——它们是事实，而且正是 pin 给出来的那三个路径。
//!
//! 非钉根三档（portable / standard / custom）**行为零变化**。

use iced::widget::{column, row};
use iced::{Alignment, Element, Length, Padding};

use unlucky_core::platform::data_dir::DataMode;
use unlucky_design::color::Role;
use unlucky_design::spacing::Space;
use unlucky_design::typography::TypeRole;
use unlucky_i18n::catalog::{Catalog, Key};

use crate::app::components::buttons::{self, Button};
use crate::app::components::inputs::{text_field, Field, FieldVariant};
use crate::app::components::interaction::Interaction;
use crate::pages::frame::BASE;
use crate::theme::Ui;

use super::data_state;
use super::data_store::Effective;
use super::theme::choice_chip;

// 保存按钮下面那几句回执与被拒原因（M501 拆出去，理由与钉根那一支见 `text.rs`）。
mod text;
pub(super) use text::receipt;

/// 这一节的消息（用户意图；落在 `app/update/settings/general.rs`）。
///
/// 前三条是 M488 的「换档 / 改根 / 保存」，后三条是 M490 的「搬旧目录的资料」那三步：
///
/// | 消息 | 碰磁盘？ | 说明 |
/// |---|---|---|
/// | `SetMode` / `SetRoot` | 不碰 | 只改草稿 |
/// | `Save` | 写 | 写便携那份 `launcher.json` |
/// | `MigrateCheck` | **只读** | core 的 `copy::summary` 只扫盘（计划阶段不写任何字节） |
/// | `MigrateRun` | 写 | 复制 + 收据 + 旧根 `redirect.json`；失败自动回滚 |
/// | `MigrateDismiss` | 不碰 | 扔掉计划 / 收据（改草稿时也会自动清） |
///
/// `pub` 而不是 `pub(crate)`：外层 `general::Message` 是 `pub`，而 `private_interfaces` 按**类型自身的
/// 声明可见性**判（与 `java::Message` / `mcp::Message` 同一条惯例）。模块本身是 `pub(crate)`，
/// 所以 crate 外仍旧看不到它。
#[derive(Debug, Clone)]
pub enum Message {
    /// 换一档（只改草稿，点「保存」才落盘）。
    SetMode(DataMode),
    /// 输入框在改（只改草稿）。
    SetRoot(String),
    /// 保存：校验 + 写便携那份 `launcher.json`。
    Save,
    /// 出迁移计划（**只读**：几个文件 / 多大 / 从哪到哪）。
    MigrateCheck,
    /// 按计划真的复制一次。**同步返回 `Task::none()`**：真活在后台线程里跑（`Task::perform`），
    /// 结果走 [`Message::MigrateFinished`]。
    MigrateRun,
    /// 后台复制的结果（成功 / 被拒 / 已回滚 / 回滚也失败）。
    MigrateFinished(Box<crate::pages::settings::general::data::migrate::state::Outcome>),
    /// 扔掉计划或收据。
    MigrateDismiss,
}

/// 包装成页面消息（设置页唯一的投递口：`Message::Settings(GroupMessage::General(..))`）。
pub(super) fn msg(message: Message) -> crate::pages::Message {
    crate::pages::Message::Settings(crate::pages::settings::GroupMessage::General(
        super::Message::Data(message),
    ))
}

/// 三档的画法顺序：**便携 → 标准 → 自定义**（由便宜到贵，也是 schema 的声明序）。
///
/// 不靠 `DataMode` 的枚举声明序：那张表是内部序，改一次就会悄悄改掉界面的顺序。
pub(crate) const MODE_ORDER: [DataMode; 3] =
    [DataMode::Portable, DataMode::Standard, DataMode::Custom];

/// 三行只读的**文案**（纯函数：真值 → 画出来的三句）。
///
/// 单独抽出来的理由与 `general::font_status` 相同：截图只能证明「画出来了」，而这里能被断言证明
/// 「这三行是从解析结果来的，不是拼出来的」（`values_follow_the_snapshot`）。
pub(super) struct Rows {
    /// 生效模式（`{mode}（改数据根需重启启动器）`）。
    pub(super) effective_mode: String,
    /// 启动器数据目录。
    pub(super) launcher_home: String,
    /// 游戏目录。
    pub(super) game_home: String,
}

/// [`Rows`] 的构造函数：三行全部从 [`Effective`] 取，**没有任何一行**在本文件拼路径。
#[must_use]
pub(super) fn rows(catalog: &Catalog, effective: &Effective) -> Rows {
    Rows {
        effective_mode: catalog.render(
            Key::SettingsDataRowEffectiveModeHint,
            &[("mode", mode_label(catalog, effective.mode))],
        ),
        launcher_home: path_text(catalog, effective.launcher_home.as_deref()),
        game_home: path_text(catalog, effective.game_home.as_deref()),
    }
}

/// 路径 → 一行文本（解析不出来时说「数据根没解析出来」，不显示一个假路径）。
fn path_text(catalog: &Catalog, path: Option<&std::path::Path>) -> String {
    path.map(|path| path.display().to_string())
        .unwrap_or_else(|| catalog.text(Key::SettingsLogsUnknown).to_string())
}

/// 一档的选项名（便携 / 标准 / 自定义）。
pub(crate) fn mode_label(catalog: &Catalog, mode: DataMode) -> &'static str {
    catalog.text(match mode {
        DataMode::Portable => Key::SettingsDataModePortable,
        DataMode::Standard => Key::SettingsDataModeStandard,
        DataMode::Custom => Key::SettingsDataModeCustom,
    })
}

/// 这一节（含它自己的三行只读；外层的 `divider` 由 `general::body` 加）。
pub(super) fn view<'a>(
    ui: &'a Ui,
    catalog: &Catalog,
    state: &'a data_state::State,
    forced: Option<Interaction>,
) -> Element<'a, crate::pages::Message> {
    let values = state.view();

    let mut block = column![frame_text(
        ui,
        TypeRole::TitleSmall,
        true,
        catalog.text(Key::SettingsDataRowTitle),
        ui.color(Role::OnSurface),
    ),]
    .spacing(ui.space(Space::X1))
    .width(Length::Fill)
    .padding(Padding::from([ui.space(Space::X2), 0.0]));

    if !values.storage {
        block = block.push(frame_text_owned(
            ui,
            TypeRole::BodySmall,
            false,
            catalog.text(Key::SettingsDataNoStorage).to_string(),
            ui.color(Role::Error),
        ));
        return block.into();
    }

    // M501：钉根（`--data-dir`）下这一节只读，第一行先说**为什么**——否则用户只看到一片灰控件，
    // 不知道是坏了还是被命令行钉住了。隐藏控件会让人以为功能没了，所以它们照旧可见。
    if values.pinned {
        block = block.push(frame_text(
            ui,
            TypeRole::BodySmall,
            false,
            catalog.text(Key::SettingsDataPinnedNote),
            ui.color(Role::OnSurfaceVariant),
        ));
    }

    // 存储模式：标签 + 三枚互斥 chip + 一句说明（与「主题」那一行同一种排版与同一枚 chip）。
    block = block.push(frame_text(
        ui,
        TypeRole::BodyMedium,
        false,
        catalog.text(Key::SettingsDataRowModeLabel),
        ui.color(Role::OnSurface),
    ));
    // 钉根下三枚 chip 一律画成 `Interaction::Disabled`（仓库既有的禁用面，不新造一种灰）；
    // `--force-state` 只改「画成哪一态」，钉根是事实，所以它优先。
    let chip_state = if values.pinned {
        Some(Interaction::Disabled)
    } else {
        forced
    };
    block = block.push(
        row(MODE_ORDER
            .iter()
            .map(|choice| {
                choice_chip(
                    ui,
                    mode_label(catalog, *choice),
                    *choice == values.mode,
                    msg(Message::SetMode(*choice)),
                    chip_state,
                )
            })
            .collect::<Vec<_>>())
        .spacing(ui.space(Space::X1))
        .align_y(Alignment::Center),
    );
    block = block.push(frame_text(
        ui,
        TypeRole::BodySmall,
        false,
        catalog.text(Key::SettingsDataRowModeHint),
        ui.color(Role::OnSurfaceVariant),
    ));

    // 自定义根目录：`custom` 之外禁用（理由见模块文档）；钉根下**永远**禁用。
    let editable = values.mode == DataMode::Custom && !values.pinned;
    let mut field = Field::new(state.root_text())
        .variant(FieldVariant::Outlined)
        .label(catalog.text(Key::SettingsDataRowCustomRootLabel))
        .placeholder(catalog.text(Key::SettingsDataRootPlaceholder))
        .supporting(catalog.text(Key::SettingsDataRowCustomRootHint))
        .base(BASE);
    if !editable {
        field = field.state(Interaction::Disabled);
    }
    block = block.push(text_field(ui, field, |value| msg(Message::SetRoot(value))));

    // 保存 + 回执（回执只说一句：被拒 / 已保存 / 有未保存的改动）。
    // 钉根下恒禁用：那一档由命令行决定，写下去也挪不动根（`data_state::View::pinned`）。
    let label = catalog.text(Key::SettingsJavaSave);
    let button = if values.dirty && !values.pinned {
        Button::new(label, msg(Message::Save))
    } else {
        Button::disabled(label)
    };
    block = block.push(buttons::filled(ui, button.base(BASE)));
    // 回执最多两句：主句 + 「旧目录不会自动搬过去」那句（只在真的换了根时出现，见 `receipt`）。
    let color = if values.refusal.is_some() {
        Role::Error
    } else {
        Role::OnSurfaceVariant
    };
    for line in receipt(catalog, &values) {
        block = block.push(frame_text_owned(
            ui,
            TypeRole::BodySmall,
            false,
            line,
            ui.color(color),
        ));
    }

    // M490：搬旧目录的资料（计划 → 确认 → 复制 → 收据）。位置就在那句「旧目录不会自动搬过去」下面
    // ——它是那句警告的**下一步动作**，也是本节唯一会真写用户数据的地方（且只复制、不删旧根）。
    block = block.push(migrate::view::block(ui, catalog, state, &values));

    // 三行只读：这一节唯一的「真的在用哪个目录」。
    //
    // 「生效模式」那一行**竖排**（标签一行、句子一行）：它的值是一整句（`{mode}（改数据根需重启
    // 启动器）`），横排会把这句挤成两行、顺手把标签压成「Mode in / effect」（EN 实测第一版就是）。
    // 另两行是纯路径，横排（标签左、路径右）与同页其它只读行一致。
    let three = rows(catalog, &values.effective);
    block = block.push(
        column![
            frame_text(
                ui,
                TypeRole::BodyMedium,
                false,
                catalog.text(Key::SettingsDataRowEffectiveModeLabel),
                ui.color(Role::OnSurface),
            ),
            frame_text_owned(
                ui,
                TypeRole::BodySmall,
                false,
                three.effective_mode,
                ui.color(super::VALUE_ECHO),
            ),
        ]
        .spacing(ui.space(Space::X1))
        .width(Length::Fill)
        .padding(Padding::from([ui.space(Space::X2), 0.0])),
    );
    block = block.push(super::setting_row_owned(
        ui,
        catalog.text(Key::SettingsDataRowLauncherHomeLabel),
        three.launcher_home,
    ));
    block = block.push(super::setting_row_owned(
        ui,
        catalog.text(Key::SettingsDataRowGameHomeLabel),
        three.game_home,
    ));

    block.into()
}

fn frame_text<'a>(
    ui: &'a Ui,
    role: TypeRole,
    bold: bool,
    text: &'a str,
    color: iced::Color,
) -> Element<'a, crate::pages::Message> {
    crate::pages::frame::text_role(ui, role, bold, text, color)
}

fn frame_text_owned<'a>(
    ui: &'a Ui,
    role: TypeRole,
    bold: bool,
    text: String,
    color: iced::Color,
) -> Element<'a, crate::pages::Message> {
    crate::pages::frame::text_role_owned(ui, role, bold, text, color)
}

#[cfg(test)]
mod tests;

// 「把旧目录的资料搬过来」（M490）：状态在 `migrate/state.rs`，画法在 `migrate/view.rs`。
//
// 挂在**本节**下面（而不是 `general/migrate.rs`）的理由很实在：`general.rs` 是 `mod` 声明点，
// 而它不在 M490 的 scope 里；挂在这里也让「搬旧目录」这件事读起来就是「数据目录那一节的一部分」。
//
// 这里故意用 `//` 而不是 `///`：`///` 会与 `migrate.rs` 的 `//!` 合并成同一段模块文档，而合并后
// 的链接**在父模块 `data` 的作用域里解析**（实测：`state::…` 报 `no item named state in module
// data`）。模块文档只留一份在 `migrate.rs`，别在这里加第二份。
pub(crate) mod migrate;
