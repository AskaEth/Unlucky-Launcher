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
use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::{
    AppCommand, STARTUP_NET_BOTH_CODE, STARTUP_NET_UPDATE_CODE, STARTUP_NET_VERSIONS_CODE,
};
use unlucky_presenter::host::{CoreHost, HostEnv, StartupNetProbe};
use unlucky_presenter::settings_bridge::SettingsBridge;
use unlucky_presenter::toast::{Toast, ToastKind, VERSION_LIST_FAILED_CODE};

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

/// 一个盘上有实例、可选新鲜清单缓存的数据根。
fn seed_env(root: &Path, auto_check: bool, fresh_cache: bool) -> HostEnv {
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
    // 未过期的清单缓存：版本段因此零 HTTP（`fresh_cache=false` 时删掉它，让版本段也走网络失败）。
    if fresh_cache {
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
    }
    env
}

fn app_on(root: &Path, auto_check: bool, fresh_cache: bool) -> (App, StartupNetProbe) {
    let env = seed_env(root, auto_check, fresh_cache);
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

/// 启动联网失败的三条稳定码（M687：按「哪一段失败」分）。
const STARTUP_NET_CODES: [&str; 3] = [
    STARTUP_NET_VERSIONS_CODE,
    STARTUP_NET_UPDATE_CODE,
    STARTUP_NET_BOTH_CODE,
];

/// 这条码是否属于启动联网失败提示。
fn is_startup_net_code(code: &str) -> bool {
    STARTUP_NET_CODES.contains(&code)
}

/// 本批启动联网的失败提示是否已经出现（等待用；按**稳定码**判，M673 键化后 `text` 是码本身）。
fn startup_failure_seen(app: &App) -> bool {
    app.state
        .toasts
        .items()
        .iter()
        .any(|toast| toast.key.as_deref().is_some_and(is_startup_net_code))
}

/// 本批启动联网失败提示（并行字体失败 Toast 的码不同，不会命中）。
fn startup_failure_toast(app: &App) -> &Toast {
    app.state
        .toasts
        .items()
        .iter()
        .find(|toast| toast.key.as_deref().is_some_and(is_startup_net_code))
        .expect("本批失败提示必须带稳定码")
}

/// 选中码 → 经**生产接线**（`view/toast/keys`）渲染出的中文，逐字断言。
fn assert_startup_net_chinese(toast: &Toast, expected: &str) {
    assert!(
        toast.args.is_empty(),
        "M687：句子外壳全在目录，参数为空（中文不再进 args）：{:?}",
        toast.args
    );
    let code = toast.key.as_deref().expect("失败提示必须带稳定码");
    let key = crate::app::view::toast::key_of(code)
        .unwrap_or_else(|| panic!("{code} 在接线表里没有落点 ⇒ 只会画出码本身"));
    let rendered = Catalog::of(Lang::ZhCn).render(key, &[]);
    assert_eq!(rendered, expected, "{code} 的中文渲染必须逐字等于预期");
    assert!(!rendered.contains(code), "画出了码本身：{rendered}");
    assert!(!rendered.contains('⟪'), "缺译占位符：{rendered}");
}

/// 本批启动联网失败的**全部**稳定码：聚合那条 + `handle.rs` 给版本清单单独弹的那条。
///
/// M687 之前判据是 `text` 里的「版本清单 / 更新」领域词；键化之后两种失败都只剩码，所以聚合的
/// 三条码 + 版本清单那条都要算进「这一批」。`handle.rs` 额外弹一条 `VERSION_LIST_FAILED_CODE` 时，
/// 下面的 `assert_eq!(failure_toasts(..), 1)` 必须红——这正是旧用例守的场景。
const BATCH_FAILURE_CODES: [&str; 4] = [
    STARTUP_NET_VERSIONS_CODE,
    STARTUP_NET_UPDATE_CODE,
    STARTUP_NET_BOTH_CODE,
    VERSION_LIST_FAILED_CODE,
];

/// `batch` 里算作「本批失败提示」的条数（Warn/Error + 上面两条码）。
fn batch_failure_toasts(toasts: &[Toast]) -> usize {
    toasts
        .iter()
        .filter(|toast| {
            matches!(toast.kind, ToastKind::Warn | ToastKind::Error)
                && toast
                    .key
                    .as_deref()
                    .is_some_and(|code| BATCH_FAILURE_CODES.contains(&code))
        })
        .count()
}

/// 界面上的**启动联网失败** Toast 总条数（判据是「本批恰好一条」）。
///
/// 并行用例若把进程级字体状态改成失败，那条字体 Error Toast 的码不同，不会算进本批。
fn failure_toasts(app: &App) -> usize {
    batch_failure_toasts(app.state.toasts.items())
}

/// 反例：同一批里出现两条**不同码**的失败提示 ⇒ 计数是 2，主用例的「恰好一条」必红。
#[test]
fn two_different_failure_codes_in_one_batch_count_as_two() {
    let toasts = [
        Toast::keyed(ToastKind::Warn, STARTUP_NET_BOTH_CODE, Vec::new()),
        Toast::keyed(ToastKind::Warn, VERSION_LIST_FAILED_CODE, Vec::new()),
        // 本批之外的码 / Info 级不算。
        Toast::keyed(ToastKind::Info, STARTUP_NET_UPDATE_CODE, Vec::new()),
        Toast::keyed(ToastKind::Warn, "toast.delete.done", Vec::new()),
    ];
    assert_eq!(
        batch_failure_toasts(&toasts),
        2,
        "两条不同码的 Warn/Error 各算一条（多弹一条就该让「恰好一条」红）"
    );
}

/// M687 场景一：`auto_check=false` + 无清单缓存 ⇒ **只有版本清单**失败，选中 versions 码。
#[test]
fn versions_only_failure_selects_the_versions_code() {
    let root = temp_root("versions-only");
    let (mut app, _probe) = app_on(&root, false, false);

    let _ = app.update(Message::Boot);
    assert!(
        advance_until(&mut app, startup_failure_seen),
        "20 s 内没有出现启动联网失败提示"
    );
    let toast = startup_failure_toast(&app);
    assert_eq!(
        toast.key.as_deref(),
        Some(STARTUP_NET_VERSIONS_CODE),
        "只失败版本清单时不许选 update / both"
    );
    assert_startup_net_chinese(
        toast,
        "启动联网检查未完成：版本清单没取到。界面照常可用；重试请在「版本管理」页点「刷新」",
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// M687 场景二：新鲜缓存 + `auto_check=true` ⇒ **只有自更新**失败，选中 update 码。
#[test]
fn update_only_failure_selects_the_update_code() {
    let root = temp_root("update-only");
    let (mut app, probe) = app_on(&root, true, true);

    let _ = app.update(Message::Boot);
    assert!(
        advance_until(&mut app, startup_failure_seen),
        "20 s 内没有出现启动联网失败提示"
    );
    assert_eq!(probe.update(), 1, "auto_check 出厂 true ⇒ 首帧之后发起一次");
    let toast = startup_failure_toast(&app);
    assert_eq!(
        toast.key.as_deref(),
        Some(STARTUP_NET_UPDATE_CODE),
        "版本清单走缓存成功、只有自更新失败时必须选 update"
    );
    assert_startup_net_chinese(
        toast,
        "启动联网检查未完成：自更新检查没跑完。界面照常可用；重试请在设置 → 更新里点「立即检查」",
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// 离线（缓存命中 + 关掉自动更新）启动：首帧先出，网络动作在推进之后才发。
#[test]
fn offline_boot_draws_the_first_frame_before_any_network() {
    let root = temp_root("first-frame");
    let (mut app, probe) = app_on(&root, false, true);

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
    let (mut app, probe) = app_on(&root, true, false);

    let _ = app.update(Message::Boot);
    assert_eq!(probe.update(), 0, "Boot 拍只记账，自更新检查还没发");
    assert!(
        advance_until(&mut app, startup_failure_seen),
        "20 s 内没有出现启动联网失败提示"
    );
    assert_eq!(probe.update(), 1, "auto_check 出厂 true ⇒ 首帧之后发起一次");

    // 码 → 目录：只匹配 `key` 证明不了「画得出字」——选中码经**生产接线**渲染，中文逐字命中。
    let toast = startup_failure_toast(&app);
    assert_eq!(
        toast.key.as_deref(),
        Some(STARTUP_NET_BOTH_CODE),
        "离线时两段都失败 ⇒ both 那条码"
    );
    assert_startup_net_chinese(
        toast,
        "启动联网检查未完成：版本清单没取到，自更新检查也没跑完。界面照常可用；重试请在「版本管理」页点「刷新」，或在设置 → 更新里点「立即检查」",
    );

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
