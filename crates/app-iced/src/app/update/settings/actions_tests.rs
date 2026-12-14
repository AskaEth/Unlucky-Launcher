//! M625：设置页页头两个动作的判据（**真 `CoreHost` + 临时数据根**，断言落在磁盘字节上）。
//!
//! | 用例 | 抓得住 |
//! |---|---|
//! | [`save_commits_the_download_draft_into_the_file`] | 「保存」回到 `diag!` 兜底 / 只在 UI 上回显 / 提交了错的键值 |
//! | [`reset_section_restores_the_factory_value`] | 「重置本组」没接写回路径 / 只改局部状态 / 默认值取错 |
//! | [`groups_without_snapshot_rows_are_not_resettable`] | 页头把不可重置的组画成可点（假按钮的第二种形态） |
//!
//! 为什么用真 host：「保存断言真的落到设置文档」「重置断言恢复出厂值」这两条只能看文件。

use unlucky_design::color::SchemeFlavor;
use unlucky_presenter::backend::config_path;
use unlucky_presenter::dto::AppCommand;
use unlucky_presenter::host::{CoreHost, HostEnv};
use unlucky_presenter::router::Route;
use unlucky_presenter::settings_bridge::SettingsBridge;

use crate::app::state::App;
use crate::cli::Options;
use crate::pages;
use crate::pages::settings::download;
use crate::theme::Families;

const CONCURRENCY: &str = "download.concurrency";
const DOWNLOAD_GROUP: usize = 3;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

/// 真 host + 临时数据根（不碰用户的真配置）。
fn real_app(tag: &str) -> (App, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("ull-m625-settings-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".ULL/config")).expect("config 目录");
    let env = HostEnv::at_root(&dir);
    let app = App::with_presenter(
        Options {
            data_dir: Some(dir.clone()),
            ..Options::default()
        },
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(CoreHost::new(env)),
        SettingsBridge::with_path(config_path(&dir)),
    );
    (app, dir)
}

fn launcher_json(dir: &std::path::Path) -> String {
    std::fs::read_to_string(dir.join(".ULL/config/launcher.json")).unwrap_or_default()
}

fn send_download(app: &mut App, message: download::Message) {
    let _ = app.on_page(pages::Message::Settings(
        pages::settings::GroupMessage::Download(message),
    ));
}

#[test]
fn save_commits_the_download_draft_into_the_file() {
    let (mut app, dir) = real_app("save");
    app.dispatch(AppCommand::RefreshAll);
    app.state.navigate(Route::Settings);

    // 输入阶段只改草稿（与其它文本控件同一语义）：盘上不该有 4。
    send_download(
        &mut app,
        download::Message::Edit {
            key: CONCURRENCY.to_string(),
            value: "4".to_string(),
        },
    );
    assert!(
        !launcher_json(&dir).contains("\"concurrency\": 4"),
        "敲字阶段不许落盘：{}",
        launcher_json(&dir)
    );

    // 页头「保存」。
    let _ = app.on_page(pages::Message::Action(pages::Action::SaveSettings));

    let written = launcher_json(&dir);
    assert!(
        written.contains("\"concurrency\": 4"),
        "保存必须真的落到设置文档：{written}"
    );
    assert_eq!(
        download::current_value(app.settings_snapshot(), CONCURRENCY).as_deref(),
        Some("4"),
        "host 回的快照必须跟上（不做乐观回显）"
    );
}

#[test]
fn reset_section_restores_the_factory_value() {
    let (mut app, dir) = real_app("reset");
    app.dispatch(AppCommand::RefreshAll);
    app.state.navigate(Route::Settings);
    app.appearance.selected_group = DOWNLOAD_GROUP;

    // 先把它改离出厂值（出厂 = 16）。
    send_download(
        &mut app,
        download::Message::Set {
            key: CONCURRENCY.to_string(),
            value: "4".to_string(),
        },
    );
    assert!(
        launcher_json(&dir).contains("\"concurrency\": 4"),
        "前置：先真的写成 4"
    );

    let _ = app.on_page(pages::Message::Action(pages::Action::ResetSection));

    let written = launcher_json(&dir);
    assert!(
        written.contains("\"concurrency\": 16"),
        "重置本组必须把键写回 schema 出厂值：{written}"
    );
    assert_eq!(
        download::current_value(app.settings_snapshot(), CONCURRENCY).as_deref(),
        Some("16"),
        "快照也要回落到出厂值"
    );
}

#[test]
fn groups_without_snapshot_rows_are_not_resettable() {
    let (mut app, _dir) = real_app("disabled");
    app.dispatch(AppCommand::RefreshAll);

    // General 在 presenter 快照里没有组（快照只有 download / mcp / M697 的 account；account 是
    // 通用页取去画皮肤开关的那一格，不是 General 组本身）。
    app.appearance.selected_group = 0;
    assert!(
        app.resettable_keys().is_none(),
        "没有快照组的页头必须画成禁用态（不能是「点了弹一句没有可重置项」）"
    );

    app.appearance.selected_group = DOWNLOAD_GROUP;
    assert!(
        app.resettable_keys().is_some(),
        "Downloads 组在快照里有值行，应当可重置"
    );
}
