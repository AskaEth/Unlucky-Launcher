//! M653：离线启动在**界面这一侧**的判据（真 `CoreHost` + 临时数据根）。
//!
//! | 用例 | 判据 |
//! |---|---|
//! | [`offline_boot_draws_the_first_frame_before_any_network`] | 构造 + `Boot` 后计数全 0、首帧可建、实例/设置可读；推进一拍后版本清单从**缓存**到货（零 HTTP），`auto_check=false` 时更新计数 0 |
//! | [`offline_failure_batch_is_one_toast_and_no_modal`] | 版本清单 + 自更新都失败 ⇒ 界面上只有一条提示、没有模态、不阻塞后续拍 |
//!
//! 离线靠 `download.proxy_mode=manual` + `proxy_url=http://127.0.0.1:1` 注入；缓存命中
//! 零网络由 `versions.rs` 的纯单测直接钉住（freshness = `Cached`）。

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use unlucky_design::color::SchemeFlavor;
use unlucky_presenter::dto::AppCommand;
use unlucky_presenter::host::{CoreHost, HostEnv, StartupNetProbe};
use unlucky_presenter::settings_bridge::SettingsBridge;
use unlucky_presenter::toast::ToastKind;

use crate::app::message::Message;
use crate::app::state::App;
use crate::cli::Options;
use crate::pages::model::ScanPhase;
use crate::theme::Families;

const FAMILIES: Families = Families {
    text: "Segoe UI",
    display: "Segoe UI",
    mono: "Consolas",
};

/// 必失败的传输：所有 HTTP 走一个必然拒绝连接的本地代理。
const OFFLINE_PROXY: &str =
    r#""download":{"proxy_mode":"manual","proxy_url":"http://127.0.0.1:1"}"#;

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("ull-m653-ui-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

/// 一个盘上有实例、有新鲜清单缓存的数据根。
fn seed_env(root: &Path, auto_check: bool) -> HostEnv {
    let config = unlucky_presenter::backend::config_path(root);
    std::fs::create_dir_all(config.parent().expect("config 目录")).expect("建 config");
    let json = format!(
        r#"{{"update":{{"auto_check":{auto_check}}},{OFFLINE_PROXY}}}"#,
        auto_check = auto_check,
        OFFLINE_PROXY = OFFLINE_PROXY,
    );
    std::fs::write(&config, json).expect("写 launcher.json");

    let env = HostEnv::at_root(root);
    // 一条外部实例：`versions/1.20.1/1.20.1.json` 能解析就算实例。
    let version = env.game.version_json("1.20.1");
    std::fs::create_dir_all(version.parent().expect("版本目录")).expect("建版本目录");
    std::fs::write(&version, r#"{"id":"1.20.1"}"#).expect("写版本 JSON");
    // 未过期的清单缓存：版本段因此零 HTTP。
    let cache = env
        .layout
        .meta_cache()
        .join(unlucky_core::game::install::source::MANIFEST_CACHE_FILE);
    std::fs::create_dir_all(cache.parent().expect("缓存目录")).expect("建缓存目录");
    let body = serde_json::json!({
        "fetched_at_ms": unlucky_core::download::cache::now_ms(),
        "list": {
            "versions": [
                {"id": "1.20.1", "type": "release", "url": "http://127.0.0.1:1/never"}
            ]
        }
    });
    std::fs::write(&cache, serde_json::to_vec(&body).expect("序列化")).expect("写缓存");
    env
}

fn app_on(root: &Path, auto_check: bool) -> (App, StartupNetProbe) {
    let env = seed_env(root, auto_check);
    let host = CoreHost::new(env);
    let probe = host.startup_net_probe();
    let config = unlucky_presenter::backend::config_path(root);
    let app = App::with_presenter(
        Options {
            data_dir: Some(root.to_path_buf()),
            ..Options::default()
        },
        FAMILIES,
        SchemeFlavor::Light,
        Box::new(host),
        SettingsBridge::with_path(&config),
    );
    (app, probe)
}

fn advance_until(app: &mut App, done: impl Fn(&App) -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if done(app) {
            return true;
        }
        app.advance(Duration::from_millis(33));
        std::thread::sleep(Duration::from_millis(5));
    }
    done(app)
}

/// 本批启动联网的失败提示是否已经出现（等待用；判据仍看总条数）。
fn startup_failure_seen(app: &App) -> bool {
    app.state
        .toasts
        .items()
        .iter()
        .any(|toast| toast.text.contains("启动联网检查未完成"))
}

/// 界面上的**启动联网失败** Toast 总条数（Warn/Error + 两段的领域词）。
///
/// 判据是「本批失败提示总条数 = 1」，不是「含某句文案的条数 = 1」——额外弹一条
/// 不同文案的失败（例如走 `handle.rs` 的「拉取版本清单失败：…」）也会被这条抓住。
/// 用领域词（版本清单 / 更新）而不是整句：并行用例若把进程级字体状态改成失败，
/// 那条字体 Error Toast 不该算进本批。
fn failure_toasts(app: &App) -> usize {
    app.state
        .toasts
        .items()
        .iter()
        .filter(|toast| {
            matches!(toast.kind, ToastKind::Warn | ToastKind::Error)
                && (toast.text.contains("版本清单") || toast.text.contains("更新"))
        })
        .count()
}

/// 离线（缓存命中 + 关掉自动更新）启动：首帧先出，网络动作在推进之后才发。
#[test]
fn offline_boot_draws_the_first_frame_before_any_network() {
    let root = temp_root("first-frame");
    let (mut app, probe) = app_on(&root, false);

    assert_eq!(
        (probe.version(), probe.update(), probe.skin()),
        (0, 0, 0),
        "构造 App 不许发起任何启动联网动作"
    );

    let _ = app.update(Message::Boot);

    // 首帧：Boot 返回时网络计数仍是 0（三段要等首个 tick），窗口内容已经能建出来。
    assert_eq!(
        (probe.version(), probe.update(), probe.skin()),
        (0, 0, 0),
        "Boot 拍只记账；同步发网络会让这条断言红"
    );
    assert_eq!(app.view.screen, crate::pages::Screen::Instances);
    assert_eq!(app.view.instances.scan, ScanPhase::Scanning);
    assert!(!app.view.settings.is_empty(), "设置分组首帧就可读");
    let _ = app.view();

    // 设置可改：离线不影响一次真实的设置写入（走 host 的 `SetSetting`）。
    app.dispatch(AppCommand::SetSetting {
        key: "appearance.theme_mode".to_string(),
        value: "dark".to_string(),
    });
    let saved = std::fs::read_to_string(unlucky_presenter::backend::config_path(&root))
        .expect("读回 launcher.json");
    assert!(
        saved.contains("theme_mode") && saved.contains("dark"),
        "离线时设置写入必须落盘：{saved}"
    );

    // 推进：版本清单从缓存到货（零 HTTP），实例扫描落地。
    assert!(
        advance_until(&mut app, |app| {
            app.view.instances.scan == ScanPhase::Ready
                && !app.state.instances.is_empty()
                && app
                    .state
                    .versions
                    .iter()
                    .any(|version| version.id == "1.20.1")
        }),
        "20 s 内实例/版本没落地：scan={:?} instances={} versions={}",
        app.view.instances.scan,
        app.state.instances.len(),
        app.state.versions.len()
    );
    assert_eq!(probe.version(), 1, "版本清单在首帧之后发起一次");
    assert_eq!(probe.update(), 0, "auto_check=false 时一次都不发");
    assert_eq!(
        probe.skin(),
        1,
        "皮肤批次发起一次（没有 authlib 账户 ⇒ 零 HTTP）"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// 离线失败：两段都失败也只出现**一条**界面提示，没有模态，后续拍照常推进。
#[test]
fn offline_failure_batch_is_one_toast_and_no_modal() {
    let root = temp_root("failure");
    let (mut app, probe) = app_on(&root, true);

    let _ = app.update(Message::Boot);
    assert_eq!(probe.update(), 0, "Boot 拍只记账，自更新检查还没发");
    assert!(
        advance_until(&mut app, startup_failure_seen),
        "20 s 内没有出现启动联网失败提示"
    );
    assert_eq!(probe.update(), 1, "auto_check 出厂 true ⇒ 首帧之后发起一次");
    assert_eq!(
        failure_toasts(&app),
        1,
        "本批启动联网只许产生一条失败提示：{:?}",
        app.state
            .toasts
            .items()
            .iter()
            .map(|toast| toast.text.clone())
            .collect::<Vec<_>>()
    );
    assert!(
        app.state.dialogs.is_empty(),
        "离线失败不许弹模态 / 阻塞界面"
    );
    assert!(
        app.state.update.outcome.failure().is_some(),
        "静默检查失败不弹 banner，但结论必须留在更新状态里可查"
    );

    // 界面照常推进：再跑几拍不会多出一条，也不 panic。
    for _ in 0..5 {
        app.advance(Duration::from_millis(33));
    }
    assert_eq!(failure_toasts(&app), 1, "同一批失败不许重复刷屏");

    let _ = std::fs::remove_dir_all(&root);
}
