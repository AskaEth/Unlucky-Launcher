//! **稳定码 → 目录 `Key`** 的接线表（M482，设置页「MCP server」段）。
//!
//! ## 为什么需要这张表
//!
//! `unlucky_i18n::Key` 过不了事件边界（`i18n` 零依赖、不 derive `Serialize`），presenter 交过来的
//! 只有**字符串稳定码**。MCP 那十四条码在 presenter 侧是 `host/settings/mcp.rs` 里一个**私有**
//! `mod codes`（那一侧的拒绝理由写着「这几段没有 UI 消费者，码串就是契约」——M482 之后它们有
//! 消费者了），所以码串在 UI 侧只能照抄一份：**这就是契约的唯一副本**。
//!
//! ## 认不出会怎样：**画空，不是画码**
//!
//! [`render`] 返回 `None`（码缺失 / 表里没有）⇒ 调用方退回 `SettingRowView::label` /
//! `description` 的 prose。本段迁移后的行 prose 是**空串**（presenter 契约 (a)）⇒ 那一格**画空**。
//! 既不画 `settings.mcp.…`，也不画 `⟪missing⟫`，也不退回中文 prose。
//!
//! ## 抓得住什么 / 抓不住什么
//!
//! - **抓得住**（`mcp/tests.rs`）：表里每条码在两套语言里都求得出非空文案；presenter 那十四条码全在
//!   表里（逐条常量查）；认不出的码那一格是空串；`mcp_tests.rs`（app 层）用**真 `CoreHost`**
//!   拉一份真快照，把快照里**实际出现**的每个码来这里查一遍 —— 那一半正是 table 与 presenter
//!   同步的判据（下载段同类表只能靠手工清单，理由见 `download/keys.rs` 的文件头）。
//! - **抓不住**：presenter 明天新增一条码、而这里与 app 层那条真快照用例都没跟着改（新码只在
//!   某条新行上出现时，界面上是**空白一格**，没有编译器能替它报错）。

use std::collections::BTreeMap;

use unlucky_i18n::{Catalog, Key};
use unlucky_presenter::dto::SettingRowView;

/// presenter `host/settings/mcp.rs` 的十四个稳定码（那一侧 `mod codes` 是私有的，见文件头）。
mod codes {
    pub(super) const TITLE: &str = "settings.mcp.title";
    pub(super) const ENABLED_LABEL: &str = "settings.mcp.row.enabled.label";
    pub(super) const ENABLED_HINT: &str = "settings.mcp.row.enabled.hint";
    pub(super) const PORT_LABEL: &str = "settings.mcp.row.port.label";
    pub(super) const PORT_HINT: &str = "settings.mcp.row.port.hint";
    pub(super) const ALLOW_WRITE_LABEL: &str = "settings.mcp.row.allow_write.label";
    pub(super) const ALLOW_WRITE_HINT: &str = "settings.mcp.row.allow_write.hint";
    pub(super) const ADDRESS_LABEL: &str = "settings.mcp.row.address.label";
    pub(super) const ADDRESS_HINT: &str = "settings.mcp.row.address.hint";
    // M483：令牌行（两条说明二选一）+ 生成动作行。
    pub(super) const TOKEN_LABEL: &str = "settings.mcp.row.token.label";
    pub(super) const TOKEN_CONFIGURED: &str = "settings.mcp.row.token.configured";
    pub(super) const TOKEN_MISSING: &str = "settings.mcp.row.token.missing";
    pub(super) const TOKEN_GENERATE_LABEL: &str = "settings.mcp.row.token.generate.label";
    pub(super) const TOKEN_GENERATE_HINT: &str = "settings.mcp.row.token.generate.hint";
}

/// 全部接线：`(稳定码, 目录 key)`。顺序与 presenter 的 `mod codes` 同序（六行 × 标题/说明 + 组标题）。
///
/// 目录侧那九个 key 是 M479 加进 `catalog/settings/ai.rs` 的（MCP 是**助手的对外面**，所以与助手
/// 同域）；M483 又加了令牌那一批（5 条）。**令牌的两条说明是二选一的**（配置过 / 没配置过），
/// 两条都必须在表里——快照一次只会给其中一条，但换一行配置就会换另一条。
pub(super) const TABLE: &[(&str, Key)] = &[
    (codes::TITLE, Key::SettingsMcpRowTitle),
    (codes::ENABLED_LABEL, Key::SettingsMcpRowEnabledLabel),
    (codes::ENABLED_HINT, Key::SettingsMcpRowEnabledHint),
    (codes::PORT_LABEL, Key::SettingsMcpRowPortLabel),
    (codes::PORT_HINT, Key::SettingsMcpRowPortHint),
    (codes::ALLOW_WRITE_LABEL, Key::SettingsMcpRowAllowWriteLabel),
    (codes::ALLOW_WRITE_HINT, Key::SettingsMcpRowAllowWriteHint),
    (codes::ADDRESS_LABEL, Key::SettingsMcpRowAddressLabel),
    (codes::ADDRESS_HINT, Key::SettingsMcpRowAddressHint),
    (codes::TOKEN_LABEL, Key::SettingsMcpRowTokenLabel),
    (codes::TOKEN_CONFIGURED, Key::SettingsMcpRowTokenConfigured),
    (codes::TOKEN_MISSING, Key::SettingsMcpRowTokenMissing),
    (
        codes::TOKEN_GENERATE_LABEL,
        Key::SettingsMcpRowTokenGenerateLabel,
    ),
    (
        codes::TOKEN_GENERATE_HINT,
        Key::SettingsMcpRowTokenGenerateHint,
    ),
];

/// 码 → 目录 key；表里没有就是 `None`（调用方退回 prose，本段就是画空）。
pub(super) fn of(code: &str) -> Option<Key> {
    TABLE
        .iter()
        .find(|(name, _)| *name == code)
        .map(|(_, key)| *key)
}

/// 一行的**标题**（key 优先，认不出退回 prose）。
pub(super) fn label(catalog: Catalog, row: &SettingRowView) -> String {
    match render(catalog, row.label_key.as_deref(), &row.args) {
        Some(text) => text,
        None => row.label.clone(),
    }
}

/// 一行的**说明**（key 优先，认不出退回 prose；本段没有 `note_key` 的第二段）。
pub(super) fn description(catalog: Catalog, row: &SettingRowView) -> String {
    match render(catalog, row.description_key.as_deref(), &row.args) {
        Some(text) => text,
        None => row.description.clone(),
    }
}

/// 码 → **静态译文**，只给**没有占位符**的短句用（开关 / 按钮的文案）。
///
/// `Switch::new` / `Button::new` 的签名是 `&'a str`（组件层），本地 `String` 借不进去；`Catalog::text`
/// 返回的 `&'static str` 与当前语言同步，正好喂得进去。模板里**带花括号就不走这条路**（那时按钮上
/// 会印出 `{port}`），判据写在函数里，不靠调用方自觉。
pub(super) fn static_label<'a>(catalog: Catalog, code: Option<&str>, prose: &'a str) -> &'a str {
    let Some(key) = code.and_then(of) else {
        return prose;
    };
    let text = catalog.text(key);
    if text.contains('{') {
        return prose;
    }
    text
}

/// `code + args` → 句子；码缺失或认不出就是 `None`。
///
/// 本段 M479 起**没有 args**（端口在 `value_text` 里，地址行的值就是完整 URL），但这一层照旧把
/// `args` 喂进去：presenter 哪天给某一行加了占位符，这里不用改。
fn render(catalog: Catalog, code: Option<&str>, args: &BTreeMap<String, String>) -> Option<String> {
    let key = of(code?)?;
    let pairs: Vec<(&str, &str)> = args
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    Some(catalog.render(key, &pairs))
}
