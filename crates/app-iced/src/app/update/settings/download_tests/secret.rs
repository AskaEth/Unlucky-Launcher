//! M735：CurseForge API Key 行的写回闭环（从 `download_tests.rs` 拆出：那边贴 400 行）。
//!
//! 三档判据（任务书 A / B / D）：
//!
//! | 用例 | 证明 |
//! |---|---|
//! | [`saving_the_key_writes_the_file_and_the_ui_only_keeps_a_mask`] | 输入 + 保存 ⇒ `launcher.json` 有值；快照只有「已配置」，`value_text` 恒空 |
//! | [`clearing_the_key_leaves_an_empty_value_and_the_missing_state`] | 清除 ⇒ 文件里的值是空串、快照回到「未配置」 |
//! | [`the_key_never_reaches_the_command_channel_or_any_debug_string`] | 明文不进 `AppCommand`（内存态设置桥下命令账本为空）、不进快照 JSON / `Debug` |
//!
//! **为什么写盘必须绕过 `AppCommand`**：它是可序列化的 DTO，明文进去就等于进事件日志 / 调试转储
//! （理由与 MCP 令牌行同一份，见 `pages/settings/download/secret.rs` 的模块头）。

use std::path::PathBuf;

use unlucky_design::color::SchemeFlavor;
use unlucky_presenter::dto::find_row;
use unlucky_presenter::settings_bridge::SettingsBridge;

use crate::cli::Options;
use crate::pages::settings::download::secret as page_secret;
use crate::theme::Families;

use super::*;

/// 真 `CoreHost` + 临时数据根 + 指向同一根的设置桥（不碰用户的真配置）。
fn real_app(label: &str) -> (App, PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "ull-m735-{label}-{}-{}",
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
        Families {
            text: "Segoe UI",
            display: "Segoe UI",
            mono: "Consolas",
        },
        SchemeFlavor::Light,
        Box::new(unlucky_presenter::host::CoreHost::new(env)),
        SettingsBridge::with_path(unlucky_presenter::backend::config_path(&dir)),
    );
    app.dispatch(AppCommand::RefreshAll);
    (app, config, dir)
}

/// 快照里 Key 行的状态（`flag` = 已配置；`value_text` 恒空）。
fn key_row(app: &App) -> (bool, String, Option<String>) {
    let row = find_row(app.settings_snapshot(), page_secret::KEY).expect("Key 行在下载组里");
    (
        row.flag,
        row.value_text.clone(),
        row.description_key.clone(),
    )
}

/// **A**：输入 + 保存 ⇒ schema 读到该值；界面只留掩码状态（不回显值）。
///
/// 抓得住：① handler 把明文派给 `AppCommand` 而不是页面侧 `SettingStore`（文件不会变）；
/// ② 保存后没请 host 重发快照（`flag` 停在 false）；③ presenter 把值塞回 `value_text`（掩码失效）。
/// 抓不住：输入框的像素（`secure` 的圆点由组件库负责，截图另出）。
#[test]
fn saving_the_key_writes_the_file_and_the_ui_only_keeps_a_mask() {
    let (mut app, config, dir) = real_app("key-save");
    // 取证用的假 Key：不进任何真实数据根，用例结束删目录。
    let key = "cf-demo-key-abcd";

    send(
        &mut app,
        pages::settings::download::Message::SecretEdit {
            key: page_secret::KEY.to_string(),
            value: key.to_string(),
        },
    );
    send(
        &mut app,
        pages::settings::download::Message::SecretSave {
            key: page_secret::KEY.to_string(),
        },
    );

    let written = std::fs::read_to_string(&config).expect("保存之后 launcher.json 必须存在");
    assert!(
        written.contains("\"api_key\": \"cf-demo-key-abcd\""),
        "盘上必须有这个值：{written}"
    );
    // 判据 A 的字面一半：**按 schema 读回来**就是那个值（不是只有字节像）。
    let store = unlucky_core::setting::store::SettingStore::load(
        &config,
        unlucky_core::setting::keys::launcher_schema(),
    );
    assert_eq!(
        store.doc().effective_str(page_secret::KEY),
        Some(key),
        "schema 必须读到刚保存的值"
    );
    let (flag, value_text, description) = key_row(&app);
    assert!(flag, "写完快照必须说「已配置」");
    assert!(value_text.is_empty(), "快照里不许回显值：{value_text:?}");
    assert_eq!(
        description.as_deref(),
        Some(unlucky_presenter::dto::SettingRowView::CODE_CF_KEY_SAVED)
    );
    assert_eq!(
        download::current_value(app.settings_snapshot(), page_secret::KEY).as_deref(),
        Some(""),
        "页面读回的「当前值」只能是空串（掩码来自输入框，不来自回传）"
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// **B**：清除 ⇒ 值为空、快照回到「缺 Key」那一档（CurseForge 源随后如实报 `cf_not_configured`）。
///
/// `cf_not_configured` 那一跳由 presenter 的 `missing_key_is_unavailable_without_touching_the_network`
/// 守着（它证明「没 Key ⇒ 不发请求、分类是缺 Key 而不是失败」）；本用例证明页面把设置真的清空了。
///
/// 抓得住：① 「清除」只清草稿不写盘；② 写 `null`（schema 的 `Text` 不收，会被拒）；③ 清除后没刷新快照。
#[test]
fn clearing_the_key_leaves_an_empty_value_and_the_missing_state() {
    let (mut app, config, dir) = real_app("key-clear");
    std::fs::create_dir_all(config.parent().expect("config 目录")).expect("config");
    std::fs::write(
        &config,
        r#"{"online":{"curseforge":{"api_key":"cf-old-key-1234"}}}"#,
    )
    .expect("预置 launcher.json");
    app.dispatch(AppCommand::RefreshAll);
    let (flag, _, _) = key_row(&app);
    assert!(flag, "预置的值要被读到（否则下面那条「清空」是空转）");

    send(
        &mut app,
        pages::settings::download::Message::SecretClear {
            key: page_secret::KEY.to_string(),
        },
    );

    let written = std::fs::read_to_string(&config).expect("清除之后文件还在");
    assert!(
        written.contains("\"api_key\": \"\""),
        "清除写的是空串（空白 = 没配）：{written}"
    );
    assert!(
        !written.contains("cf-old-key-1234"),
        "旧值必须消失：{written}"
    );
    let store = unlucky_core::setting::store::SettingStore::load(
        &config,
        unlucky_core::setting::keys::launcher_schema(),
    );
    assert_eq!(
        store.doc().effective_str(page_secret::KEY),
        Some(""),
        "清除之后 schema 读到的是空串（空白 = 没配）"
    );
    let (flag, value_text, description) = key_row(&app);
    assert!(!flag, "清除后快照必须回到「未配置」");
    assert!(value_text.is_empty());
    assert_eq!(
        description.as_deref(),
        Some(unlucky_presenter::dto::SettingRowView::CODE_CF_KEY_MISSING)
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// **D**：明文不进命令通道、不进任何 `Debug` / JSON 面。
///
/// 内存态设置桥没有文件路径 ⇒ 保存走失败分支（不派发刷新），于是命令账本**完全为空**：
/// 这证明「Key 写回没走 `AppCommand::SetSetting`」。成功路径用真 host 的用例（A）证明。
///
/// 抓得住：① 有人把明文塞进 `AppCommand`（命令账本里会出现它）；② 草稿进了裸 `String` 表
/// （`App.settings` 的 `Debug` 会印出来）；③ presenter 把值放进快照（JSON 扫描）。
/// 抓不住：第三方库 / 外部进程把 Key 打到它自己的日志里（不在本进程的可测面）。
#[test]
fn the_key_never_reaches_the_command_channel_or_any_debug_string() {
    let key = "cf-debug-scan-9876";
    let (mut app, commands) = app();
    // 先让快照里有本组（`app()` 已经灌过一份）——本用例只关心「值走哪条路」。
    app.settings
        .download
        .edit(page_secret::KEY, key.to_string());
    send(
        &mut app,
        pages::settings::download::Message::SecretSave {
            key: page_secret::KEY.to_string(),
        },
    );

    assert!(
        commands.borrow().is_empty(),
        "Key 保存不许走 `AppCommand`（明文会进命令通道）：{:?}",
        commands.borrow()
    );
    for (what, text) in [
        ("命令账本 Debug", format!("{:?}", commands.borrow())),
        ("快照 Debug", format!("{:?}", app.settings_snapshot())),
        (
            "快照 JSON",
            serde_json::to_string(app.settings_snapshot()).expect("快照可序列化"),
        ),
        ("组状态 Debug", format!("{:?}", app.settings.download)),
        ("全组状态 Debug", format!("{:?}", app.settings)),
    ] {
        assert!(!text.contains(key), "{what} 里出现了 Key 明文：{text}");
    }
}
