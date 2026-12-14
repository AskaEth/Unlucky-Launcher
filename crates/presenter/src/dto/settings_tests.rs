//! `dto/settings.rs` 的单测（M735 从那边搬出：加了凭据控件与三条码之后贴到 400 行）。
//!
//! 守的是行模型本身：一个构造器只出一种控件、`find_row` 跨组扫描、序列化往返。
//! 页面 / presenter 那两半的判据在 `host/settings/**` 与 `app-iced` 的对应用例里。

use super::*;

#[test]
fn rows_carry_exactly_one_control_kind() {
    let toggle = SettingRowView::toggle("agent.mcp.enabled", "MCP", "", true);
    assert_eq!(toggle.control, SettingControl::Toggle);
    assert!(toggle.flag);

    let choice = SettingRowView::choice("download.region", "地区", "", &["auto", "cn"], 1);
    assert_eq!(choice.options, vec!["auto", "cn"]);
    assert_eq!(choice.selected, 1);

    let action = SettingRowView::action("java.action", "检测", "", "detect_region");
    assert_eq!(action.action, "detect_region");
}

/// M735：凭据行只带「已配置」这一个布尔，**值那一格恒空**。
///
/// 抓得住：有人给 `secret` 加一个 `value` 形参并把值抄进 `value_text`（那时它会进
/// `CoreEvent::SettingsChanged` → JSONL / 日志）。
#[test]
fn a_secret_row_carries_only_the_configured_flag() {
    let secret = SettingRowView::secret("online.curseforge.api_key", "Key", "", true);
    assert_eq!(secret.control, SettingControl::Secret);
    assert!(secret.flag);
    assert!(secret.value_text.is_empty(), "凭据的值不许进行模型");
    assert!(secret.args.is_empty(), "也不许借 args 过边界");

    let absent = SettingRowView::secret("online.curseforge.api_key", "Key", "", false);
    assert!(!absent.flag);
}

#[test]
fn find_row_scans_all_groups() {
    let groups = vec![
        SettingGroupView::new("download", "下载").with(SettingRowView::text(
            "download.proxy_url",
            "代理",
            "",
            "",
        )),
        SettingGroupView::new("mcp", "MCP").with(SettingRowView::toggle(
            "agent.mcp.enabled",
            "开关",
            "",
            false,
        )),
    ];
    assert_eq!(
        find_row(&groups, "agent.mcp.enabled").map(|row| row.label.as_str()),
        Some("开关")
    );
    assert!(find_row(&groups, "nope").is_none());
}

#[test]
fn rows_are_serde_round_trip_safe() {
    let group = SettingGroupView::new("download", "下载").with(SettingRowView::choice(
        "download.concurrency",
        "并发",
        "",
        &["4", "8", "16"],
        1,
    ));
    let text = serde_json::to_string(&group).expect("序列化");
    let back: SettingGroupView = serde_json::from_str(&text).expect("反序列化");
    assert_eq!(back, group);
}
