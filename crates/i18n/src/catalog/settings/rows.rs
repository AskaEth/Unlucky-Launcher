//! 四段**快照行**的「码 ↔ 目录 `Key` ↔ args」清单（M479 r1 复审 P2-1 的交付）。
//!
//! ## 这张表补的是哪个洞
//!
//! M479 把 data / java / ai / mcp 四段的行文案搬进了目录，但这四段的码是 presenter 里的**裸字符串**
//! （`host/settings/<段>.rs` 的 `codes` 模块，私有），而 presenter **不依赖** `unlucky-i18n` ⇒ 两侧
//! 在结构上无法互相核对。复审的变异证明了这个洞：给 `SettingsDataRowModeHint` 的两侧模板与金表
//! 同加一个 `{region}`、presenter 一行不动 ⇒ `cargo test -p unlucky-i18n --lib` **55 全绿**。
//! 上屏才会看见一个字面 `{region}`（`Catalog::render` 只替换传进来的 args）。
//!
//! 这张表把三件事钉在**一处**：
//!
//! | 钉子 | 断言 |
//! |---|---|
//! | 码 ↔ `Key` | 每个码按命名约定推出的 `Key` 名，必须等于表里那一条（`every_row_code_paints_the_key_of_its_own_name`） |
//! | 覆盖 | 目录里这几族 `Settings.*Row*` 的条数逐族对上，**一条不漏、一条不重**（同上） |
//! | 占位符 ↔ args | 每条模板在两套语言里的占位符集合，必须**恰好等于** presenter 给这个码的 args（`every_row_template_asks_exactly_for_the_args_the_presenter_supplies`） |
//!
//! **M520**：`java`（16 条）、`ai`（12 条）、`data`（9 条）三段的**码**都随 presenter 的对应组生产者
//! 一起删了（那三组没有任何渲染器，见 `host/settings.rs` 的 `groups()`）。三族的 `Key` 待遇不同：
//!
//! - `SettingsJavaRow*` / `SettingsAiRow*`：无消费者 ⇒ 连 `Key` 一起删；
//! - `SettingsDataRow*`：那 9 条 `Key` **留着**——M488 起「通用」页的数据目录一节直接读它们
//!   （`pages/settings/general/data.rs`），只是不再经过 presenter 的行码。所以 data 那族今天存在于
//!   目录里、不在这张清单里，**这不是漏登记**。
//!
//! 今天的表只剩 `mcp` 一段（14 条）——它是唯一一个「presenter 产快照行、iced 按 id 画控件」的组。
//!
//! ## 抓得住 / 抓不住
//!
//! - **抓得住**：①模板新加占位符而 presenter 不提供（复审那个变异，见下）；②模板漏了占位符而
//!   presenter 还在发（arg 白填，界面会缺少那句话里的值）；③`Key` 被改名 / 删除（推出来的名字对不上）；
//!   ④有人新加一条 `Settings*Row*` key 却忘了登记（unclaimed）；⑤码里出现 `{}` 这种位置参数
//!   ——`placeholders` 会给出空名字 `""`，集合立刻不等于 args。
//! - **抓不住**：**presenter 单侧把码改名而本表没跟**（那两边就是两份字面表，必须一起改；本表不读
//!   presenter 的源码）。也抓不住译文对不对（那是各段 `*_tests.rs` 的 EN 零 CJK 与人工读）。
//!   这两条残余缺口在 M479 r1 报告「没验的部分」里点名。
//!
//! ## 为什么住在 `catalog/settings/`（而不是 app-iced 或 presenter）
//!
//! 它是**目录侧的清单**：需要 `Key::ALL` 与 `Catalog` 才能查占位符，而 i18n 零依赖、presenter 不依赖
//! i18n。放这里不动 `catalog.rs` 的装配链——`mod rows;` 挂在 `settings/mod.rs` 的 `#[cfg(test)]` 里，
//! 产品构建里这个文件不存在。

use crate::catalog::Key;

/// 一行快照的契约：`(稳定码, 目录 key, 该码的 args 名单)`。
///
/// `args` 是 presenter 那一侧 `ARGS` 白名单的**字面副本**（四段的 `ARGS` 各自住 `<段>.rs`，见那里的
/// 注释；下载段那份共享白名单在 `dto::SettingRowView::ARG_NAMES`，因为它有 UI 侧消费者）。
pub(super) const ROWS: &[(&str, Key, &[&str])] = &[
    // ── mcp（14）：**本段没有 args**（端口在值里，说明不复写 URL）
    ("settings.mcp.title", Key::SettingsMcpRowTitle, &[]),
    (
        "settings.mcp.row.enabled.label",
        Key::SettingsMcpRowEnabledLabel,
        &[],
    ),
    (
        "settings.mcp.row.enabled.hint",
        Key::SettingsMcpRowEnabledHint,
        &[],
    ),
    (
        "settings.mcp.row.port.label",
        Key::SettingsMcpRowPortLabel,
        &[],
    ),
    (
        "settings.mcp.row.port.hint",
        Key::SettingsMcpRowPortHint,
        &[],
    ),
    (
        "settings.mcp.row.allow_write.label",
        Key::SettingsMcpRowAllowWriteLabel,
        &[],
    ),
    (
        "settings.mcp.row.allow_write.hint",
        Key::SettingsMcpRowAllowWriteHint,
        &[],
    ),
    (
        "settings.mcp.row.address.label",
        Key::SettingsMcpRowAddressLabel,
        &[],
    ),
    (
        "settings.mcp.row.address.hint",
        Key::SettingsMcpRowAddressHint,
        &[],
    ),
    // M483：令牌行（可写）+ 「生成新令牌」动作行。令牌的**值**永远不进文案，只有 `{chars}`
    // 这一条说明会说话（配置过才有，没配置走 `.missing`）。
    (
        "settings.mcp.row.token.label",
        Key::SettingsMcpRowTokenLabel,
        &[],
    ),
    (
        "settings.mcp.row.token.configured",
        Key::SettingsMcpRowTokenConfigured,
        &["chars"],
    ),
    (
        "settings.mcp.row.token.missing",
        Key::SettingsMcpRowTokenMissing,
        &[],
    ),
    (
        "settings.mcp.row.token.generate.label",
        Key::SettingsMcpRowTokenGenerateLabel,
        &[],
    ),
    (
        "settings.mcp.row.token.generate.hint",
        Key::SettingsMcpRowTokenGenerateHint,
        &[],
    ),
];

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
