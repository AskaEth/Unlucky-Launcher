//! MCP 组的**写回闭环**（M482）：`控件 → Message → AppCommand::SetSetting → 真 host 写盘 →
//! CoreEvent::SettingsChanged → App 的快照与页面模型`。
//!
//! 为什么这条断言必须在 app 层：链子的两头都是「有状态的东西」——中间断在任何一环，页面层都看不见
//! （它只拿到一份已经画好的模型）。要问的是「用户点了以后，**盘上和 App 认的值**变了吗」。
//!
//! 四条用例各证明一件事：
//!
//! | 用例 | 证明 |
//! |---|---|
//! | [`toggling_a_switch_writes_the_real_settings_file`] | 开关 → `launcher.json` 真的变了，快照/模型跟着走 |
//! | [`changing_the_port_recomputes_the_address_on_the_same_page`] | **真值回读**：端口改完，同一页的地址行（presenter 现算）就是新端口 |
//! | [`an_invalid_port_is_refused_and_not_a_byte_reaches_the_disk`] | 四档非法输入 → 不派发、文件逐字节不变、草稿不丢 |
//! | [`every_code_in_the_real_snapshot_is_wired`] | presenter 那十四条码全在 `mcp/keys.rs` 的表里（页面上不会出现空白格；令牌的两条说明二选一，所以要两趟取并集） |
//!
//! M483 又加了三条（令牌）：生成 → 落盘 + **明文只在页面内存**、切组 → 明文消失而掩码留着、粘贴 →
//! 落盘但不再显示。它们证明的是本 mission 那条最重的边界：**秘密不进快照 / 模型 / 事件 / `Debug`**。

use std::collections::BTreeSet;

use unlucky_design::color::SchemeFlavor;
use unlucky_presenter::dto::AppCommand;
use unlucky_presenter::settings_bridge::SettingsBridge;

use crate::cli::Options;
use crate::pages;
use crate::pages::settings::mcp;
use crate::theme::Families;

use super::*;

/// 这一组那三个 schema 键（与 presenter 快照里的键同名）。
const ENABLED: &str = "agent.mcp.enabled";
const PORT: &str = "agent.mcp.port";
const ALLOW_WRITE: &str = "agent.mcp.allow_write";

pub(super) const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

/// 一个**真 `CoreHost`** + 临时数据根的 App，加上那份 `launcher.json` 的路径与临时目录。
///
/// 首屏派 `AppCommand::RefreshAll`：产品路径 `on_boot` 派的就是这一条，真 host 会回一份
/// `SettingsChanged`（临时根里没有配置 ⇒ 快照给的是出厂值）。
///
/// 行号取**调用点**（M517）：`line!()` 写在这里是常量，目录名实际只靠 `label` 区分。
#[track_caller]
pub(super) fn real_app(label: &str) -> (App, std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "ull-m482-{label}-{}-{}",
        std::process::id(),
        std::panic::Location::caller().line()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".ULL/config")).expect("config 目录");
    let config = dir.join(".ULL/config/launcher.json");

    let env = unlucky_presenter::host::HostEnv::at_root(&dir);
    let mut app = App::with_presenter(
        Options {
            data_dir: Some(dir.clone()),
            ..Options::default()
        },
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(unlucky_presenter::host::CoreHost::new(env)),
        // 设置桥也指向同一个根：不碰用户的真配置。
        SettingsBridge::with_path(unlucky_presenter::backend::config_path(&dir)),
    );
    app.dispatch(AppCommand::RefreshAll);
    (app, config, dir)
}

/// **M517 判据**：同 label 的两个调用点必须拿到两个数据根（`line!()` 留在函数体里 ⇒ 同一个，
/// 后一条开头那句「用前清整」会把前一条正在用的根整个抹掉）。
#[test]
fn two_call_sites_with_the_same_label_do_not_share_a_dir() {
    let (_first_app, _first_config, first) = real_app("same-label");
    let (_second_app, _second_config, second) = real_app("same-label");
    assert_ne!(first, second, "两个调用点拼出了同一个目录：{first:?}");
    std::fs::remove_dir_all(&first).ok();
    std::fs::remove_dir_all(&second).ok();
}

/// 一条设置页消息走完漏斗。
pub(super) fn send(app: &mut App, message: mcp::Message) {
    let message = pages::Message::Settings(pages::settings::GroupMessage::Mcp(message));
    let _ = app.on_page(message);
}

/// 拨开关 ⇒ 盘上真的变了 ⇒ 快照与页面模型都跟着走。
///
/// 抓得住：① handler 不派发（写回那一支被删）；② 派发了但键/值写错；③ 快照没回读（`view.settings`
/// 还是旧值，下一帧就画回旧态）；④ 写盘被绕过（`settings::set` 不 `save()`）。
/// 抓不住：真实鼠标点击（`Switch` 的 `on_toggle` 不在本用例里）、MCP server 是否真的起得来
/// （那是 `crates/agent` 的事，本 mission 不承诺）。
#[test]
fn toggling_a_switch_writes_the_real_settings_file() {
    let (mut app, config, dir) = real_app("toggle");
    assert_eq!(
        mcp::current_value(app.settings_snapshot(), ENABLED).as_deref(),
        Some("false"),
        "临时根里没有这个键 ⇒ 快照给的是出厂「关」"
    );
    assert_eq!(
        mcp::current_value(app.settings_snapshot(), ALLOW_WRITE).as_deref(),
        Some("false"),
        "写权限默认也是关（默认只读，这是 M39 的安全口径）"
    );

    send(
        &mut app,
        mcp::Message::Set {
            key: ENABLED.to_string(),
            value: "true".to_string(),
        },
    );

    let written = std::fs::read_to_string(&config).expect("写回之后 launcher.json 必须存在");
    assert!(
        written.contains("true"),
        "磁盘上必须真的有 true（这才是「设置页里改了就生效」）：{written}"
    );
    assert_eq!(
        mcp::current_value(app.settings_snapshot(), ENABLED).as_deref(),
        Some("true"),
        "App 的设置快照必须跟着 host 回来那份变（不是本地 State 变）"
    );
    assert_eq!(
        mcp::current_value(&app.view.settings, ENABLED).as_deref(),
        Some("true"),
        "页面模型（这一帧要画的值）也必须是 true：开关画的是 `Model.settings` 的 `flag`"
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// **真值回读**：端口改完，同一页的地址行就是新端口。
///
/// 地址行是 `ReadOnly`，它的值由 presenter 现算（`http://127.0.0.1:<生效端口>/mcp`）。所以这条用例
/// 证明的是：**控件这一侧一个字符都没拼** —— 新 URL 是 host 回的快照给的。抓得住：谁在页面里自己
/// 拼一遍地址（那就成了第二份真相，改端口后要么不更新、要么与真值不一致）。
#[test]
fn changing_the_port_recomputes_the_address_on_the_same_page() {
    let (mut app, config, dir) = real_app("port");
    assert_eq!(
        mcp::address(app.settings_snapshot()).as_deref(),
        Some("http://127.0.0.1:47823/mcp"),
        "出厂端口 47823（core 的 `SettingSpec::int` 默认值）"
    );

    send(
        &mut app,
        mcp::Message::Edit {
            key: PORT.to_string(),
            value: "48000".to_string(),
        },
    );
    send(
        &mut app,
        mcp::Message::Commit {
            key: PORT.to_string(),
        },
    );

    let written = std::fs::read_to_string(&config).expect("写回之后 launcher.json 必须存在");
    assert!(written.contains("48000"), "盘上要有新端口：{written}");
    assert_eq!(
        mcp::address(&app.view.settings).as_deref(),
        Some("http://127.0.0.1:48000/mcp"),
        "同一页的地址行必须换成新端口：地址是 presenter 现算的，页面不许自己拼"
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// 四档非法端口（空 / 0 / 65536 / 非数字）⇒ **不派发、不落盘、草稿不丢**。
///
/// 抓得住：① 拒绝时也把值交给 host（那时盘上会多出一次无效写，或 host 报错弹一串 Toast）；
/// ② 拒绝时把草稿删掉（用户敲的那串当场消失，等于静默丢输入）；③ 拒绝态不出现（用户看不出为什么
/// 没生效——行上该标红，见 `mcp/rows.rs` 文件头）。
/// 抓不住：红字与红框的像素（截图），也抓不住「换一个非法值写法」的新档（判据在页面层的
/// `the_port_draft_is_refused_by_the_same_bounds_the_schema_uses`，四档都在那里）。
#[test]
fn an_invalid_port_is_refused_and_not_a_byte_reaches_the_disk() {
    let (mut app, config, dir) = real_app("refused");
    let before = std::fs::read(&config).ok();
    assert!(before.is_none(), "首屏不该写任何东西");

    for draft in ["", "0", "65536", "abc"] {
        send(
            &mut app,
            mcp::Message::Edit {
                key: PORT.to_string(),
                value: draft.to_string(),
            },
        );
        send(
            &mut app,
            mcp::Message::Commit {
                key: PORT.to_string(),
            },
        );

        assert!(
            app.settings.mcp.is_refused(PORT),
            "草稿 {draft:?} 被拒之后这一行要进拒绝态（否则用户看不出为什么没生效）"
        );
        assert_eq!(
            std::fs::read(&config).ok(),
            before,
            "草稿 {draft:?} 被拒之后 launcher.json 必须逐字节不变"
        );
        assert_eq!(
            mcp::current_value(app.settings_snapshot(), PORT).as_deref(),
            Some("47823"),
            "快照里的端口仍然是出厂值（没有任何写回发生）"
        );
    }

    // 改成合法值 ⇒ 拒绝态消失、盘上真的有新端口（证明上一条的「不变」不是「根本写不进去」）。
    send(
        &mut app,
        mcp::Message::Edit {
            key: PORT.to_string(),
            value: " 48001 ".to_string(),
        },
    );
    assert!(!app.settings.mcp.is_refused(PORT), "一动手就该清掉拒绝态");
    send(
        &mut app,
        mcp::Message::Commit {
            key: PORT.to_string(),
        },
    );
    let written = std::fs::read_to_string(&config).expect("合法值要写得进去");
    assert!(written.contains("48001"), "写回的是 trim 过的值：{written}");

    std::fs::remove_dir_all(&dir).ok();
}

/// presenter 那十四条码全在接线表里 —— 页面上**不会出现空白格**。
///
/// 为什么只有 app 层做得到：真快照只能从 `CoreHost` 拿（`presenter::host::settings` 是私有模块）。
/// 这条用例因此是「表与 presenter 同步」的唯一判据：谁把 `host/settings/mcp.rs` 的码改了名，
/// 页面那一格会变空白，而这条会红。
///
/// **M483 之后要两趟**：令牌那一行的说明是**二选一**的（`…token.missing` / `…token.configured`），
/// 一份快照只会给其中一条。所以先收空配置那一趟（13 条），写一个令牌再收一趟，两趟的并集必须是
/// 表里的全部 14 条——否则「配置了令牌之后那一句没人接线」这条洞会一直绿。
#[test]
fn every_code_in_the_real_snapshot_is_wired() {
    let (mut app, config, dir) = real_app("codes");

    let mut codes: BTreeSet<String> = BTreeSet::new();
    collect_codes(app.settings_snapshot(), &mut codes);
    assert_eq!(
        codes.len(),
        13,
        "空配置那一趟：六行 × (标题 + 说明) + 组标题"
    );

    // 令牌只认「有没有 / 多少个字符」：写一个进去，再让 host 重发一份快照。
    std::fs::write(&config, r#"{"agent":{"mcp":{"token":"deadbeef"}}}"#)
        .expect("写一份带令牌的 launcher.json");
    app.dispatch(AppCommand::RefreshAll);
    collect_codes(app.settings_snapshot(), &mut codes);

    assert_eq!(
        codes.len(),
        14,
        "两趟并集必须是表里的全部码（令牌的两条说明二选一）：{codes:?}"
    );
    for code in &codes {
        assert!(
            mcp::is_code_wired(code),
            "稳定码 {code} 没有接线：页面上那一格会是空白（契约 (a) 的既定代价，不是意外）"
        );
    }

    std::fs::remove_dir_all(&dir).ok();
}

/// 从一份真快照里把本组所有稳定码收进 `into`（标题 + 每行的标题/说明/第二段）。
fn collect_codes(
    settings: &[unlucky_presenter::dto::SettingGroupView],
    into: &mut BTreeSet<String>,
) {
    let Some(group) = settings.iter().find(|group| group.id == "mcp") else {
        return;
    };
    into.extend(group.title_key.clone());
    for row in &group.rows {
        into.extend(row.label_key.clone());
        into.extend(row.description_key.clone());
        into.extend(row.note_key.clone());
    }
}
