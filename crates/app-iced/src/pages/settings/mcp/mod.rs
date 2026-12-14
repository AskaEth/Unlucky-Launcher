//! 设置页「MCP server」分组（M482 接入口，M483 补令牌）：把 presenter 发出来的这一组接进 iced。
//!
//! ## 为什么有这一页
//!
//! presenter 侧 `host/settings/mcp.rs` 从 M397 起就在发这一组（M479 把文案键化），但 iced 设置页的
//! `registry::GROUPS` 里**没有 MCP** ⇒ 那份快照没有任何渲染器，用户今天只能改 `launcher.json` 才开得
//! 了 MCP（「做了功能但没接线」里最贵的一例：不是难看，是摸不到）。本文件把它接上，做法照同族的
//! [`super::download`]：`GROUP.body = Some(body)`，从 `States.settings` 里按 [`GROUP_ID`] 取自己那组。
//!
//! ## 六行 = 四种控件（M483 起；清点，逐条核过 `host/settings/mcp.rs`）
//!
//! | 快照行（`key`） | `SettingControl` | 值从哪来 | 点了发什么 |
//! |---|---|---|---|
//! | `agent.mcp.enabled` | `Toggle` | `flag` | [`Message::Set`] `{ value: (!flag).to_string() }` |
//! | `agent.mcp.port` | `Text` | `value_text`（整数） | [`Message::Edit`] 只改草稿；[`Message::Commit`] 校验后写回 |
//! | `agent.mcp.allow_write` | `Toggle` | `flag` | 同第一行 |
//! | 地址行（**`key` 是空串**） | `ReadOnly` | `value_text` = `http://127.0.0.1:<port>/mcp` | 不发消息 |
//! | `agent.mcp.token`（M483） | `Text` | **恒空**（值从不进快照） | 粘贴后 [`Message::Commit`] 走 `token::write`（**不再过 `AppCommand`**） |
//! | `mcp.action.generate_token`（M483） | `Action` | — | [`Message::Action`] → 生成 → 落盘 → 一次性明文进本组状态 |
//!
//! 地址行的 `key` 在 presenter 那边就是空串（`SettingRowView::read_only("", &address)`）：它不写回，
//! 没有 schema 键。所以「端口改完能在**同一页**看到新地址」只能靠快照回读（见下），不能靠控件自己
//! 拼串——拼一遍就是第二份真相。
//!
//! ## 令牌（M483）：一次性的明文只活在本文件的状态里
//!
//! `presenter` 交过来的令牌行**只有字符数**（`已配置（N 个字符）`），明文从头到尾不经过 DTO / 事件 /
//! JSONL。用户点「生成新令牌」之后，明文进 [`State::once`]（`token::Secret`，`Debug` 掩码），由
//! `mcp/rows.rs` 的「只这一次」面板画出来；[`State::clear_one_time`] 在用户**切走本组**时清掉它
//! （钩子在 `app/update/appearance.rs`，那边只调这一个函数，不长 MCP 业务逻辑）。
//!
//! **不提供「随时揭示」**：那要求 presenter 把令牌值回传进快照（= 进事件流与日志面），
//! 与「明文只活在页面内存」这条边界直接冲突。理由写在 [`token`] 与 `host/settings/mcp.rs` 的文件头。
//!
//! ## 数据通路（与下载组同一条）
//!
//! ```text
//! presenter::host::settings::mcp::mcp_group(&env)      ← 真值（schema 键 + 生效值）
//!   └─ CoreEvent::SettingsChanged → AppState::settings_groups → Model.settings
//!        └─ States.settings                          ← 本组按 GROUP_ID 找到自己
//!             └─ mcp/rows.rs                        ← 按 control 分发；文案按稳定码现求（mcp/keys.rs）
//!                  └─ Message → app/update/settings/mcp.rs
//!                       └─ AppCommand::SetSetting → host 写盘 + 重发 SettingsChanged
//! ```
//!
//! **闭环、不乐观回显**：控件不回显自己点的结果。点了以后界面变，只能因为 host 把
//! `SettingsChanged` 发回来了——那也正是「设置页里改了就生效」的证据链（`app/update/settings/mcp_tests.rs`
//! 用**真 `CoreHost` + 临时数据根**守这一条）。
//!
//! **真值回读**：地址行的 URL 由 presenter 现算（`format!("http://127.0.0.1:{port}/mcp")`，`port` 读
//! `env.store()` 的**生效值**）⇒ 端口改完、host 回一份新快照，同一页的地址行就是新端口。控件这一侧
//! 一个字符都不用改。
//!
//! ## 为什么追加在 `GROUPS` 末尾
//!
//! `registry.rs` 自己的注释：插在中间会让 `APPEARANCE_GROUP` / `GENERAL_GROUP` / `AI_GROUP` 全部
//! 失效，`tests/mod.rs` 的「左列顺序」也会红。所以本组排第 7（下标 6），左列落在「助手」下面——
//! MCP 就是**助手的对外面**（同一台 server、同一张工具注册表）。
//!
//! ## 非法端口：本地先判，不写盘
//!
//! core 的 schema 对 `agent.mcp.port` 的区间是 `(1024, 65535)`（`core/src/setting/keys.rs`）。把
//! `99999` 交给 host 也会被拒，但那是**一次多余的写盘往返**，而且用户看不出「是我打错了还是程序坏了」。
//! 所以 [`State::commit`] 先做本地判定（`state::refusal_of`）：不合法就**不派发**、**草稿留着**（输入不丢）、
//! 行上转成拒绝态（输入框标红 + 说明转错误色，画法见 `mcp/rows.rs` 文件头）。
//!
//! ## 文件地图
//!
//! | 文件 | 装什么 |
//! |---|---|
//! | 本文件 | 分组常量 / 下标 / 动作键 / 消息口 / `body` 的取组与拼装 / 测试探针 |
//! | `mcp/state.rs` | 运行期状态（草稿 / 拒绝态 / 一次性明文）+ 端口区间与本地校验（M483 纯搬移） |
//! | `mcp/rows.rs` | 四种控件各自怎么画（标题 / 控件 / 说明三段） |
//! | `mcp/once.rs` | 「只这一次」回执块（明文 / 写盘失败两态）+ 取证种子 `ULL_MCP_TOKEN_ONCE` |
//! | `mcp/keys.rs` | 稳定码 → 目录 `Key` 的接线表 + 两条求值函数 |
//! | `mcp/token.rs` | 令牌的生成（OS 熵）/ 落盘（`SettingStore`）/ `Secret`（`Debug` 掩码） |

use iced::widget::column;
use iced::{Element, Length};

use unlucky_design::icons::IconKind;
use unlucky_design::spacing::Space;
use unlucky_i18n::{Key, Lang};
#[cfg(test)]
use unlucky_presenter::dto::SettingControl;
use unlucky_presenter::dto::SettingGroupView;
// `find_row` 只被 `#[cfg(test)]` 的探针用（产品路径按 `GROUP_ID` 取组、逐行画）。
#[cfg(test)]
use unlucky_presenter::dto::find_row;

use super::{Group, States};

mod keys;
mod once;
mod rows;
// M483：令牌的生成 / 落盘 / 一次性保管。`pub(crate)` 因为落点
// `app/update/settings/mcp.rs` 要调它的 `generate`/`write`/`KEY`（只此一处，不外扩）。
pub(crate) mod token;

// 纯搬移：`state` 里的三件（状态 / 拒绝档 / 判据）留在 `mcp::` 下原来的名字上，
// 于是 `pages/settings/state.rs` 的 `mcp::State` 与 `mcp/tests.rs` 的 `super::State` 都不用改。
pub(crate) use state::State;
// 校验的两件只有用例读（产品路径走 `State::commit`，那在 `state.rs` 内部）。
#[cfg(test)]
pub(crate) use state::{refusal_of, Refusal};

mod state;

#[cfg(test)]
mod tests;
// M483：「只这一次」面板的页面侧断言（从 `tests.rs` 拆出，那个文件到 400 行硬线了）。
#[cfg(test)]
#[path = "one_time_tests.rs"]
mod one_time_tests;

/// MCP server 分组。
///
/// `body` 的 `_forced`（`--force-state`，M285）**接住不用**：本组控件是 `components::selection` 的
/// `switch` 与 `Field`，components 层没有 forced 开口。留形参只为 `Group.body` 只有一个签名。
///
/// `rows` 只在**没有快照**时画（harness / 首帧）：它们是**出厂语义**，不是当前值——M193 用户的投诉
/// 正是「把演示值当成了真值」。第二列是 locale 中立的**数据**（`off` / 端口 / URL）。
pub(super) const GROUP: Group = Group {
    name: "MCP",
    // `IconKind` 里没有 server 类图标（design crate 不在本 mission 的 scope），也不重复用助手组的
    // `Ai`（左列里两颗一样的星会被读成同一组）：`Expand`（双对角箭头）= 「对外暴露」。
    icon: IconKind::Expand,
    rows: &[
        (Key::SettingsMcpRowEnabledLabel, "off"),
        (Key::SettingsMcpRowPortLabel, "47823 (1024~65535)"),
        (Key::SettingsMcpRowAllowWriteLabel, "off"),
        (
            Key::SettingsMcpRowAddressLabel,
            "http://127.0.0.1:47823/mcp",
        ),
        // M483：令牌行的演示值只能是**掩码**（真值不出 presenter，演示路径也不许编一个假的）。
        (Key::SettingsMcpRowTokenLabel, "***"),
        (Key::SettingsMcpRowTokenGenerateLabel, "—"),
    ],
    body: Some(body),
};

/// 本组在 [`super::GROUPS`] 里的下标是 **6**（**必须是最后一个**：加组只追加不重排，见文件头）。
///
/// 这里**没有**一个 `MCP_GROUP` 常量：本组走 `Group.body` 槽位，`settings/mod.rs` 的 `form` 里没有
/// 按下标分发的 `else if`，于是产品代码里没有任何地方需要它——一个只被用例读的常量在非测试构建里
/// 是 `dead_code`。判据改由 `mcp/tests.rs` 现算（`GROUPS.iter().position(..)`）+ `pages/settings/tests/mod.rs`
/// 的「左列顺序」两条一起钉住。
pub(super) const GROUP_ID: &str = "mcp";

/// 「生成新令牌」的动作键（M483）。presenter `host/settings/mcp.rs` 的同名常量是**唯一契约**：
/// 页面这一侧照抄一份（与 `mcp/keys.rs` 照抄那 14 条码同一条理由——`pub const` 过不了 crate 边界，
/// 而 `host/settings/mcp.rs` 那段 `mod codes` 是私有的）。
pub(crate) const GENERATE_TOKEN_ACTION: &str = "mcp.action.generate_token";

/// MCP 分组的消息（**只归本线**，加变体只改本文件与 `app/update/settings/mcp.rs`）。
///
/// 四支：本组那六行只需要「开关 / 改草稿 / 提交 / 点动作按钮」。
#[derive(Debug, Clone)]
pub enum Message {
    /// `toggle` 行：拨了开关 —— 直接提交（拨动本身就是意图，没有「半截」状态）。
    Set {
        /// schema 键（`agent.mcp.enabled`）
        key: String,
        /// 新的布尔值原文（`true` / `false`）
        value: String,
    },
    /// `text` 行：正在输入 —— **只改本地草稿**，不派发。
    Edit {
        /// schema 键
        key: String,
        /// 输入框里的整段文本
        value: String,
    },
    /// `text` 行：提交（「应用」按钮）。
    Commit {
        /// schema 键
        key: String,
    },
    /// `action` 行：点了按钮（M483）。`key` 是**动作键**，不是 schema 键
    /// （本组只有 [`GENERATE_TOKEN_ACTION`] 一个动作；认不出的键不做任何事）。
    Action {
        /// 动作键（`mcp.action.generate_token`）
        key: String,
    },
}

/// 把本组消息包进设置页那条**唯一**投递口（`pages::Message::Settings(GroupMessage::Mcp)`）。
///
/// 为什么必须有它：本模块里 `Message` 是本组自己的枚举，而 `Element` 的消息类型是
/// `crate::pages::Message`。不包这一层，控件会带上本组的消息类型，页面树就对不上（编译期就红）。
fn msg(message: Message) -> crate::pages::Message {
    crate::pages::Message::Settings(super::GroupMessage::Mcp(message))
}

// --------------------------------------------------------------- 正文

/// 整组正文：快照里按 [`GROUP_ID`] 找到本组，一行一个控件。
///
/// 返回 `None` = 这一帧没有本组的快照（harness / 首帧）⇒ `settings/mod.rs` 退回 `GROUP.rows`。
///
/// 「应用」按钮的文案借 `Key::SettingsDownloadsApply`（全目录唯一的 Apply / 应用）：本轮不许新建
/// i18n 键，而这一颗按钮要的就是同一个词。它是**跨域借词**，登记为后续（真解是建一条
/// `SettingsApply`，那要动 `catalog/golden/**`，不在本 mission 的 scope）。
fn body<'a>(
    ui: &'a crate::theme::Ui,
    states: States<'a>,
    lang: Lang,
    _forced: Option<crate::app::components::interaction::Interaction>,
) -> Option<Element<'a, crate::pages::Message>> {
    let group = state_group(&states)?;
    let drafts = &states.groups.mcp;
    let catalog = lang.catalog();
    let card = rows::card_of(
        ui,
        group,
        drafts,
        catalog,
        catalog.text(Key::SettingsDownloadsApply),
    );
    // M483：卡片下面挂「只这一次」面板（有明文 / 上一次写失败才出现）。**不放进卡片里**：
    // 它是这一帧的**事件回执**，不是第六行设置；混进卡片会让人以为那一块也是可改的配置。
    let mut stacked = column![card]
        .spacing(ui.space(Space::X3))
        .width(Length::Fill);
    if let Some(panel) = once::once_panel(ui, drafts, catalog) {
        stacked = stacked.push(panel);
    }
    Some(stacked.into())
}

/// 快照里的本组（`States::settings` 是 `Model.settings` 那一份）。
fn state_group<'a>(states: &States<'a>) -> Option<&'a SettingGroupView> {
    states.settings.iter().find(|group| group.id == GROUP_ID)
}

/// 本组在 [`super::GROUPS`] 里的下标（**判断「用户还在不在本组」用它，不按显示名比**）。
///
/// ## 为什么是一个常量（M483 r1 复审 P3-4）
///
/// 这里原先比的是 `Group.name`（`"MCP"`）。今天七个组名唯一，但**把组名改了它不会报错**，
/// 而失效方向正是「不清场」——一次性令牌明文会留在内存里等你回来（fail-open on secrets）。
/// 下标就是个数字，改组序时由 `mcp/tests.rs` 的
/// `the_group_index_is_the_one_the_registry_puts_mcp_at` 当场红（那条用例拿 `GROUPS` 现算位置，
/// 名字比较只活在那里：**红在用例里，不静默放行**）。
pub(super) const GROUP_INDEX: usize = 6;

/// 这个下标是不是本组（给 **app 层**的切组 / 离开设置页钩子用：切走 ⇒ 丢掉一次性明文）。
pub(crate) fn is_mcp_group(index: usize) -> bool {
    index == GROUP_INDEX
}

// --------------------------------------------------------------- 测试探针

/// 这一帧本组要画的**控件种类**（顺序 = 快照里的行序）。
///
/// 与下载组的同名探针同一条理由：`Element` 没有内省接口，「页面画了哪几种控件」只能从行模型上问。
#[cfg(test)]
pub(crate) fn controls_of(settings: &[SettingGroupView]) -> Vec<SettingControl> {
    settings
        .iter()
        .find(|group| group.id == GROUP_ID)
        .map(|group| group.rows.iter().map(|item| item.control).collect())
        .unwrap_or_default()
}

/// 快照里本组某一行的**当前值**（`Toggle` 取 `flag`，`Text` / `ReadOnly` 取 `value_text`）。
///
/// 注意 `Toggle` 那一路：presenter 的 `SettingRowView::toggle` **不填** `value_text`（`bare` 留空串），
/// 开关的真值是 `flag`——照 `value_text` 读会让「拨了到底变没变」永远读到空串。
#[cfg(test)]
pub(crate) fn current_value(settings: &[SettingGroupView], key: &str) -> Option<String> {
    let row = find_row(settings, key)?;
    Some(match row.control {
        SettingControl::Toggle => row.flag.to_string(),
        SettingControl::Choice => row
            .options
            .get(usize::try_from(row.selected).ok()?)
            .cloned()
            .unwrap_or_default(),
        SettingControl::Text
        | SettingControl::ReadOnly
        | SettingControl::Action
        | SettingControl::Secret => row.value_text.clone(),
    })
}

/// 这个稳定码接线了吗（给 **app 层**的真快照用例用）。
///
/// 为什么要有这个口子：`mcp/keys.rs` 是 `mcp` 的私有子模块，`app/update/settings/mcp_tests.rs` 拿不到
/// 它。那边手里有**真 `CoreHost` 发出来的快照**，正好用来守「presenter 的码全在表里」——那是本组
/// 唯一抓得住「表与 presenter 同步」的判据（见表自己的文件头）。
#[cfg(test)]
pub(crate) fn is_code_wired(code: &str) -> bool {
    keys::of(code).is_some()
}

/// 地址行那一格的值。**按控件种类找**，不按键：presenter 给这一行的 `key` 是空串（它不写回）。
#[cfg(test)]
pub(crate) fn address(settings: &[SettingGroupView]) -> Option<String> {
    settings
        .iter()
        .find(|group| group.id == GROUP_ID)?
        .rows
        .iter()
        .find(|row| row.control == SettingControl::ReadOnly)
        .map(|row| row.value_text.clone())
}
