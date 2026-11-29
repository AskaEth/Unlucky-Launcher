//! `mcp` 段的**键化**守门（M479，形状照 M477 的 `download/keys_tests.rs`）。
//!
//! | 用例 | 抓得住 | 抓不住 |
//! |---|---|---|
//! | [`the_mcp_group_hands_the_ui_no_chinese_prose_at_all`] | 中文标签/说明写回 presenter | 目录里的译文（`catalog/settings/ai.rs` 的 `row_tests`，MCP 与助手同域） |
//! | [`every_row_in_the_mcp_group_carries_its_codes`] | 漏挂 key、prose 没清 | 码在目录里存不存在（枚举，编译期红） |
//! | [`two_ports_speak_two_different_addresses`] | 端口被拍成常量（换端口界面还说旧地址） | 句子本身（目录侧） |
//! | [`the_token_row_never_carries_the_secret`] | 令牌明文进了快照 / JSON / `Debug` 串（本 mission 最重的一条边界） | 页面内存里那份一次性明文（`pages/settings/mcp/tests.rs`） |
//! | [`the_generate_row_is_an_action_row_with_its_own_code`] | 动作行被写成只读行（按钮点不动） | 点了以后真的写盘（app 层那条真 host 用例） |
//!
//! ## 为什么**没有**「渲染器级那两条」
//!
//! M482 之前 MCP 在 iced 设置页没有入口（`pages/settings/registry.rs` 的 `GROUPS` 里没有它），
//! 所以「未迁移行退回 prose / 迁移行漏接线 ⇒ 画空」那两条无处落。M482 之后有渲染器了，但渲染器的
//! 那条守门在**页面那一侧**（`pages/settings/mcp/tests.rs`）：本文件只守 presenter 交出去的东西。

use std::collections::BTreeSet;

use crate::dto::SettingControl;

use super::super::row_fixtures::{arg, assert_no_cjk, env_with, row, row_by_label};
use super::*;

/// 全组（含组标题）里每一处**上屏文本**的 CJK 检查。
#[test]
fn the_mcp_group_hands_the_ui_no_chinese_prose_at_all() {
    let (dir, env) = env_with("mcp-no-cjk", serde_json::json!({}));
    let group = mcp_group(&env);

    assert_eq!(group.id, "mcp", "页面按这个 id 找组");
    assert_eq!(group.title_key.as_deref(), Some(codes::TITLE));
    assert_no_cjk(&group.title, "组标题的 prose");

    for row in &group.rows {
        assert_no_cjk(&row.label, &format!("{} 的 label", row.key));
        assert_no_cjk(&row.description, &format!("{} 的 description", row.key));
        for (name, value) in &row.args {
            assert_no_cjk(value, &format!("{} 的 args[{name}]", row.key));
        }
    }

    std::fs::remove_dir_all(&dir).ok();
}

/// 每一行都**真的带了 key**（标题 + 说明），prose 留空。
#[test]
fn every_row_in_the_mcp_group_carries_its_codes() {
    let (dir, env) = env_with("mcp-codes", serde_json::json!({}));
    let group = mcp_group(&env);

    assert_eq!(
        group.rows.len(),
        6,
        "本组 6 行（开关/端口/写权限/地址/令牌/生成新令牌；M483 加了后两行）"
    );
    for row in &group.rows {
        let label = row.label_key.as_deref().unwrap_or_default();
        let hint = row.description_key.as_deref().unwrap_or_default();
        assert!(
            label.starts_with("settings.mcp.row.") && hint.starts_with("settings.mcp.row."),
            "{} 的 key 不像本段的码：{label} / {hint}",
            row.key
        );
        assert!(
            row.label.is_empty() && row.description.is_empty(),
            "{} 的 prose 必须留空：{:?} / {:?}",
            row.key,
            row.label,
            row.description
        );
    }
    assert!(
        row_by_label(&group, codes::ADDRESS_LABEL)
            .value_text
            .contains("47823"),
        "出厂端口现读 core 的默认值（47_823），且进的是**值**（URL）而不是说明"
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// 端口是**现读**的：换一个端口 ⇒ 地址那行的**值**跟着换；本段**没有 args**（说明句里不带端口）。
///
/// 抓得住：端口被拍成常量（两行值一样）；有人把端口塞进说明模板（那会变成同一串 URL 画两遍，
/// M479 r1 复审 P2-3 第 1 条）——`ARGS` 是空表，多一个 arg 立刻红。
#[test]
fn two_ports_speak_two_different_addresses() {
    let (first_dir, first_env) = env_with("mcp-port-a", serde_json::json!({}));
    let first = mcp_group(&first_env);
    let (second_dir, second_env) = env_with(
        "mcp-port-b",
        serde_json::json!({ "agent": { "mcp": { "port": 51820 } } }),
    );
    let second = mcp_group(&second_env);

    let first_row = row_by_label(&first, codes::ADDRESS_LABEL);
    let second_row = row_by_label(&second, codes::ADDRESS_LABEL);
    assert_ne!(
        first_row.value_text, second_row.value_text,
        "值本身（URL）必须是现读的，不是常量"
    );
    assert!(
        first_row.args.is_empty(),
        "地址那一行不该有 args（端口在值里，说明不再复写 URL）：{:?}",
        first_row.args
    );
    assert!(
        first_row.value_text.contains("47823"),
        "{}",
        first_row.value_text
    );

    let allowed: BTreeSet<&str> = ARGS.iter().copied().collect();
    for row in &second.rows {
        for name in row.args.keys() {
            assert!(
                allowed.contains(name.as_str()),
                "{} 用了白名单外的参数名 `{name}`",
                row.key
            );
        }
    }
    assert_eq!(
        arg(row(&second, "agent.mcp.port"), "port"),
        "<缺参>",
        "端口那一行的值是 `value_text`，不需要 args"
    );

    std::fs::remove_dir_all(&first_dir).ok();
    std::fs::remove_dir_all(&second_dir).ok();
}

/// **令牌行永不含明文**（本 mission 最重的一条边界）。
///
/// 写法是「扫描式」的：把整组快照的 `Debug` 串和序列化 JSON 一起捞出来，逐字找令牌原文。
///
/// 抓得住：①有人在 presenter 里把令牌值塞进 `value_text` / `description` / `args`；②有人「为了方便
/// 页面」把值放进某个新字段（那会同时出现在 `Debug` 与 JSON 里——快照是**可序列化契约**，
/// 进了它就等于进了事件与 JSONL）。
/// 抓不住：页面内存里那一份一次性明文（那是另一条边界，见
/// `crates/app-iced/src/pages/settings/mcp/tests.rs` 的扫描用例）。
#[test]
fn the_token_row_never_carries_the_secret() {
    // 真实形状的令牌：32 字节的十六进制（页面侧 `token::generate` 的产出就是这个长度）。
    let secret = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let (dir, env) = env_with(
        "mcp-token",
        serde_json::json!({ "agent": { "mcp": { "token": secret } } }),
    );
    let group = mcp_group(&env);

    let token_row = row(&group, "agent.mcp.token");
    assert_eq!(
        token_row.control,
        SettingControl::Text,
        "令牌行必须**可写**：用户要能粘贴自己的令牌"
    );
    assert!(
        token_row.value_text.is_empty(),
        "Text 行的 value_text 是输入框内容，不许放令牌、也不许放掩码散文：{:?}",
        token_row.value_text
    );
    assert_eq!(
        arg(token_row, "chars"),
        secret.chars().count().to_string().as_str(),
        "只交字符数（掩码句子在说明里，那个数是它唯一的会说话的值）"
    );
    assert_eq!(
        token_row.description_key.as_deref(),
        Some(codes::TOKEN_CONFIGURED),
        "配置过 ⇒ 走「已配置（{{chars}} 个字符）」那一条"
    );

    let debug = format!("{group:?}");
    assert!(
        !debug.contains(secret),
        "快照的 Debug 串里出现了令牌明文：{debug}"
    );
    let json = serde_json::to_string(&group).expect("快照必须可序列化（它就是跨边界契约）");
    assert!(!json.contains(secret), "快照的 JSON 里出现了令牌明文");

    // 空令牌 ⇒ 另一条模板，且**一个字符都不说**（没有 `{chars}` 可填）。
    let (empty_dir, empty_env) = env_with("mcp-token-empty", serde_json::json!({}));
    let empty = mcp_group(&empty_env);
    let missing = row(&empty, "agent.mcp.token");
    assert_eq!(
        missing.description_key.as_deref(),
        Some(codes::TOKEN_MISSING),
        "没配置 ⇒ 走「未配置」那一条"
    );
    assert_eq!(arg(missing, "chars"), "<缺参>", "未配置没有字符数可说");

    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(&empty_dir).ok();
}

/// 「生成新令牌」是**动作行**（按钮），且它的 `key` 是动作键而不是 schema 键。
///
/// 抓得住：有人把它写成只读行 / 写成 `Toggle`（按钮点不动，页面上就是一颗哑控件）。
#[test]
fn the_generate_row_is_an_action_row_with_its_own_code() {
    let (dir, env) = env_with("mcp-generate", serde_json::json!({}));
    let group = mcp_group(&env);

    let generate = row_by_label(&group, codes::TOKEN_GENERATE_LABEL);
    assert_eq!(generate.control, SettingControl::Action);
    assert_eq!(generate.action, "generate_token", "动作 id 给页面认这一行");
    assert_eq!(
        generate.key, "mcp.action.generate_token",
        "动作键不是 schema 键（`core::setting::keys` 里没有它）"
    );
    assert_eq!(
        generate.value_text, "",
        "动作行没有值（值会让它看起来像一行可回读的设置）"
    );

    std::fs::remove_dir_all(&dir).ok();
}
