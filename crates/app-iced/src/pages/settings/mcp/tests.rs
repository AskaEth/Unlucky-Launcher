//! 「MCP server」分组自己的断言（M482，**新增**）。
//!
//! 本文件守页面这一侧的五件事：① 本组在注册表里的**位置与形状**（只追加、`body` 挂着）；
//! ② 快照的 `SettingControl` 各自落到哪一种画法；③ 稳定码 → 目录 key 那张表；④ 端口草稿的
//! 本地判定与「拒绝时草稿不丢」；⑤（M483）令牌的**一次性明文**：只在页面内存里、`Debug` 掩码、
//! 离开本组即丢。
//!
//! 写回闭环（点了以后盘上真的变了、地址行跟着回读、生成的令牌真的落盘）不在本文件：那要一个真
//! `CoreHost` + `App`，在 `app/update/settings/mcp_tests.rs`。像素在 `DevDocs/artifacts/mcptoken/`。

use unlucky_design::icons::IconKind;
use unlucky_i18n::{Key, Lang};
use unlucky_presenter::dto::{SettingControl, SettingGroupView, SettingRowView};

use super::{keys, refusal_of, Refusal, State, GROUP, GROUP_ID};

/// 一份照 presenter 的 `host/settings/mcp.rs` 形状搭的快照（键、控件种类、值同序）。
///
/// 为什么自己搭而不是问 presenter 要：那个 builder 要 `HostEnv` 且不在 `host` 的公开面上（`mod
/// settings` 是私有的）。本文件守的是**页面按 `control` 字段分发**；「真快照里的码能不能认出来」
/// 由 app 层那条真 host 用例守（它拿得到真快照）。
fn snapshot() -> Vec<SettingGroupView> {
    vec![SettingGroupView::new(GROUP_ID, "")
        .keyed("settings.mcp.title")
        .with(
            SettingRowView::toggle("agent.mcp.enabled", "", "", false).keyed(
                "settings.mcp.row.enabled.label",
                "settings.mcp.row.enabled.hint",
            ),
        )
        .with(
            SettingRowView::text("agent.mcp.port", "", "", "47823")
                .keyed("settings.mcp.row.port.label", "settings.mcp.row.port.hint"),
        )
        .with(
            SettingRowView::toggle("agent.mcp.allow_write", "", "", false).keyed(
                "settings.mcp.row.allow_write.label",
                "settings.mcp.row.allow_write.hint",
            ),
        )
        .with(
            SettingRowView::read_only("", "http://127.0.0.1:47823/mcp").keyed(
                "settings.mcp.row.address.label",
                "settings.mcp.row.address.hint",
            ),
        )
        // M483：令牌行（值恒空）+ 生成动作行。
        .with(
            SettingRowView::text("agent.mcp.token", "", "", "")
                .keyed(
                    "settings.mcp.row.token.label",
                    "settings.mcp.row.token.configured",
                )
                .arg("chars", "64"),
        )
        .with(
            SettingRowView::action(
                "mcp.action.generate_token",
                "",
                "",
                "generate_token",
            )
            .keyed(
                "settings.mcp.row.token.generate.label",
                "settings.mcp.row.token.generate.hint",
            ),
        )]
}

/// 本组在注册表里的位置：**最后一行**，而且左列有它自己的译文。
///
/// 抓得住：① 谁把本组插到中间（`APPEARANCE_GROUP` / `GENERAL_GROUP` / `AI_GROUP` 全部失效，
/// 真控件会画到别的组上）；② 谁忘了给 `GROUP_LABELS` 补一行（左列会长出 `Group.name` 那个 id）；
/// ③ 谁把本组从 `GROUPS` 里删掉（`position` 返回 `None`）。
#[test]
fn the_mcp_group_is_appended_last_in_the_registry() {
    let index = super::super::GROUPS
        .iter()
        .position(|group| group.name == "MCP")
        .expect("MCP 组必须在 `GROUPS` 里：不在就是「做了功能但没接线」本身");
    assert_eq!(
        index,
        super::super::GROUPS.len() - 1,
        "MCP 必须**追加在末尾**：插在中间会让几个下标常量全部失效"
    );
    assert_eq!(
        super::super::GROUP_LABELS.get(index).copied(),
        Some(Key::SettingsMcpRowTitle),
        "左列与卡片标题同一词源（`GROUP_LABELS`）"
    );
    assert_eq!(GROUP.icon, IconKind::Expand);
    assert!(
        GROUP.body.is_some(),
        "本组必须挂着真控件渲染器：`body = None` 就是「设置页里摸不到 MCP」的回归"
    );
}

/// `mcp::GROUP_INDEX` 必须就是注册表给本组的那个位置（M483 r1 复审 P3-4）。
///
/// 为什么要有这条：`is_mcp_group` 现在**按下标**判（按名字比会「改名即静默失效」，而失效方向正是
/// 「不清场」——一次性令牌明文留在内存里）。下标是个数字，改了组序编译器不会说话 ⇒ 由这条用例说：
/// 名字比较只活在**用例**里，错了红在这里，不静默放行。
#[test]
fn the_group_index_is_the_one_the_registry_puts_mcp_at() {
    let position = super::super::GROUPS
        .iter()
        .position(|group| group.name == "MCP")
        .expect("MCP 组必须在 `GROUPS` 里");
    assert_eq!(
        super::GROUP_INDEX,
        position,
        "`mcp::GROUP_INDEX` 与 `GROUPS` 的实际位置不一致：切组钩子会按错的下标判「还在不在本组」"
    );
    assert!(super::is_mcp_group(position));
    for other in 0..super::super::GROUPS.len() {
        if other != position {
            assert!(
                !super::is_mcp_group(other),
                "第 {other} 组被当成了 MCP 组（清场钩子会在错误的组上生效）"
            );
        }
    }
}

/// 演示行（**没有快照时**才画）的标签两套语言都有译文、值都是 locale 中立的数据。
///
/// 抓得住：① 演示行的标签用了新 key 却没进目录（`⟪missing⟫`）；② 值里塞中文散文（M314 r1：
/// 值列是数据，locale 中立）；③ 行少了/多了（MCP 是六行）。
#[test]
fn the_mcp_demo_rows_speak_both_languages_and_hold_data_only() {
    assert_eq!(
        GROUP.rows.len(),
        6,
        "MCP 是六行（M483 加了令牌 + 生成新令牌）"
    );
    for (label, value) in GROUP.rows {
        for lang in Lang::ALL {
            let text = lang.catalog().text(*label);
            assert!(
                !text.is_empty() && text != unlucky_i18n::catalog::MISSING,
                "{} 缺译文",
                label.name()
            );
        }
        assert!(!value.is_empty(), "值列不许留空");
        assert!(
            !value.chars().any(|ch| matches!(ch as u32, 0x2E80..=0x9FFF)),
            "值列是数据，不该有中文：{value}"
        );
    }
}

/// **控件映射**：快照里每一种 `SettingControl` 各自落到自己的画法。
///
/// 抓得住：① 渲染器只认一种控件（别的行整段消失）；② 把 `Text` 落到只读一行上（那时输入框没了，
/// 端口再也改不了——本 mission 的整件事就白做了）；③ presenter 那边换了行序/控件种类而这里没跟；
/// ④（M483）动作行被画成只读一行（「生成新令牌」那颗按钮点不动）。
/// 抓不住：画出来的像素（截图的事），也抓不住每种控件是否真的连了消息（app 层用例 + 真机截图）。
#[test]
fn the_mcp_body_follows_the_control_kind() {
    assert_eq!(
        super::controls_of(&snapshot()),
        vec![
            SettingControl::Toggle,
            SettingControl::Text,
            SettingControl::Toggle,
            SettingControl::ReadOnly,
            SettingControl::Text,
            SettingControl::Action,
        ],
        "六种控件、六行，一个不许少：少了哪一行，用户就少一个入口"
    );
}

/// 没有快照（harness / 首帧）**不许编值**：`controls_of` 空 ⇒ 退回 `GROUP.rows` 的语义行。
#[test]
fn an_empty_snapshot_lists_no_controls() {
    assert!(super::controls_of(&[]).is_empty());
    // 别的组在场、本组缺席：同样一条控件都不该画（不许拿别人的行凑数）。
    let other = vec![
        SettingGroupView::new("download", "").with(SettingRowView::toggle(
            "download.concurrency",
            "",
            "",
            true,
        )),
    ];
    assert!(super::controls_of(&other).is_empty());
}

/// 十四条稳定码全部接线，而且**码名与 key 名是同构的**。
///
/// 判据不是「表里抄了十四行」（那是自证），而是名字推导：`settings.mcp.row.port.label` 必须落到
/// `SettingsMcpRowPortLabel`。抓得住：① 写错一个字母（那一格当场画空）；② 把 label / hint 两行
/// 抄串（两个 key 名不同，推理当场不等）；③ 漏掉一条码。
#[test]
fn every_stable_code_maps_to_the_key_of_the_same_name() {
    assert_eq!(
        keys::TABLE.len(),
        14,
        "六行 × (标题 + 说明) + 组标题 + 令牌的第二条说明"
    );
    for (code, key) in keys::TABLE {
        assert_eq!(key.name(), expected_key_name(code), "码 {code} 接错了 key");
        for lang in Lang::ALL {
            let text = lang.catalog().text(*key);
            assert!(
                !text.is_empty() && text != unlucky_i18n::catalog::MISSING && text != *code,
                "{} 在 {} 下没有译文",
                key.name(),
                lang.tag()
            );
        }
    }
}

/// 认不出的码 ⇒ **那一格画空**（契约 (a)）：不画码、不画 `⟪missing⟫`、不退中文 prose。
///
/// 抓得住：渲染器把 `label_key` 丢了直接画码（那是把协议摊给用户看）。
#[test]
fn an_unrecognised_code_paints_nothing() {
    let catalog = Lang::En.catalog();
    // 迁移后的行：prose 是空串（presenter 契约 (a)）。
    let row = SettingRowView::text("agent.mcp.port", "", "", "47823")
        .keyed("settings.mcp.row.port.lable", "settings.mcp.row.port.hint");
    assert_eq!(keys::label(catalog, &row), "");
    assert_eq!(
        keys::static_label(catalog, row.label_key.as_deref(), ""),
        ""
    );

    // 老快照（没有 key）：退回 prose，那是真散文。
    let legacy = SettingRowView::text("agent.mcp.port", "端口", "1024~65535", "47823");
    assert_eq!(keys::label(catalog, &legacy), "端口");
    assert_eq!(keys::description(catalog, &legacy), "1024~65535");
}

/// 端口草稿的本地判定：四档反例各归各档，区间内的一律放行。
///
/// 判据与 core 的 `SettingSpec::int("agent.mcp.port", 47_823, (1024, 65535), …)` 同源：两端都算合法。
#[test]
fn the_port_draft_is_refused_by_the_same_bounds_the_schema_uses() {
    for (draft, expected) in [
        ("", Refusal::Empty),
        ("   ", Refusal::Empty),
        ("abc", Refusal::NotNumber),
        ("47823.5", Refusal::NotNumber),
        ("0", Refusal::Zero),
        ("1", Refusal::OutOfRange),
        ("1023", Refusal::OutOfRange),
        ("65536", Refusal::OutOfRange),
        ("-1", Refusal::OutOfRange),
        ("99999999999999999999", Refusal::NotNumber),
    ] {
        assert_eq!(
            refusal_of("agent.mcp.port", draft),
            Some(expected),
            "端口草稿 {draft:?} 该被拒成 {expected:?}"
        );
    }
    for draft in ["1024", "47823", "65535", " 48000 "] {
        assert_eq!(refusal_of("agent.mcp.port", draft), None, "{draft:?} 合法");
    }
    // 别的键不在本地判定的范围内：权威是 schema（判两遍、判得不一样比不判更糟）。
    assert_eq!(refusal_of("agent.mcp.enabled", "not-a-bool"), None);
}

/// 提交：非法 ⇒ **不给出可写回的值**、草稿留着、键进拒绝态；改了草稿就清掉拒绝态。
///
/// 抓得住：① 拒绝时也把值交出去（那就写盘了）；② 拒绝时把草稿删掉（用户敲的那串当场消失——
/// 「不能静默丢掉用户输入」）；③ 拒绝态粘着不放（用户改对了还标红）。
#[test]
fn a_refused_draft_is_kept_and_cleared_only_by_editing() {
    let row = SettingRowView::text("agent.mcp.port", "", "", "47823");
    let mut state = State::default();

    // 没有草稿：点「应用」什么都不做（不是「用快照值再写一遍」）。
    assert!(state.commit("agent.mcp.port").is_none());

    state.edit("agent.mcp.port", "65536".to_string());
    assert_eq!(
        state.commit("agent.mcp.port"),
        Some(Err(Refusal::OutOfRange))
    );
    assert!(state.is_refused("agent.mcp.port"), "行上要转成拒绝态");
    assert_eq!(state.text_of(&row), "65536", "草稿必须留着");
    assert_eq!(
        state.commit("agent.mcp.port"),
        Some(Err(Refusal::OutOfRange)),
        "再点一次仍然是拒（草稿没改）"
    );

    // 一动手就清掉拒绝态：用户该看到「红字没了」，而不是等下一次提交。
    state.edit("agent.mcp.port", "48000".to_string());
    assert!(!state.is_refused("agent.mcp.port"));
    assert_eq!(
        state.commit("agent.mcp.port"),
        Some(Ok("48000".to_string())),
        "合法值才交得出去"
    );
    assert!(!state.is_refused("agent.mcp.port"));
    assert_eq!(
        state.text_of(&row),
        "47823",
        "提交之后草稿丢掉：快照重新成为唯一真值"
    );
}

/// `settings.mcp.row.allow_write.label` → `SettingsMcpRowAllowWriteLabel`
/// （码名与 key 名同构：`.` 与 `_` 都是词界，见上面那条用例）。
fn expected_key_name(code: &str) -> String {
    let tail = code
        .strip_prefix("settings.mcp.")
        .unwrap_or_else(|| panic!("码 {code} 的前缀变了"));
    let tail = tail.strip_prefix("row.").unwrap_or(tail);
    let mut out = String::from("SettingsMcpRow");
    for part in tail.split(['.', '_']) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    out
}

/// 令牌的**掩码**走 key：页面把 `{chars}` 填进说明，明文一个字都不出现。
#[test]
fn the_token_row_renders_the_character_count_not_the_token() {
    let catalog = Lang::En.catalog();
    let row = &snapshot()[0].rows[4];
    assert_eq!(row.key, "agent.mcp.token");
    assert_eq!(
        row.value_text, "",
        "输入框里不放任何东西（明文与掩码散文都不放）"
    );
    let hint = keys::description(catalog, row);
    assert!(hint.contains("64"), "说明里要说已配置多少个字符：{hint}");
    assert!(
        keys::label(catalog, row).contains("token") || keys::label(catalog, row).contains("Token"),
        "标题走 key：{}",
        keys::label(catalog, row)
    );
}
