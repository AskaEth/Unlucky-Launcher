//! M653：启动联网三段的时点与失败聚合（真 `CoreHost` + 临时数据根）。
//!
//! | 用例 | 判据 | 变异 |
//! |---|---|---|
//! | [`construction_and_refresh_arm_but_do_not_start_network`] | 构造 + `RefreshAll` 后计数全 0，首个 `tick` 后各 1，且不重复 | 把任一 `spawn_*` 搬回 `refresh_all` |
//! | [`auto_check_off_starts_no_update_check`] | `update.auto_check=false` ⇒ update 计数 0 | 把 `should_check_on_start` 门控删掉 |
//! | [`prefetch_off_skips_the_startup_version_list`] | `download.prefetch_versions=false` ⇒ 启动段 version 计数 0；进页的 `ListVersions` 照常计数 1 | 把预取门控删掉 / 让补拉绕开 `spawn_list` |
//! | [`skin_off_skips_the_batch_and_switching_back_on_refetches`] | `account.skin_fetch=false` ⇒ skin 计数 0 且「已抓过」集合被清空；重开 ⇒ 再发一次 | 把开关判据删掉 / 关时不清集合 |
//! | [`offline_failures_become_exactly_one_toast`] | 版本清单 + 自更新都失败 ⇒ 只弹一条提示；断 `both` 码 + `args` 为空 + `text` 无 CJK（中文逐字在 app-iced 侧） | 逐条弹 / 只弹一条但不聚合 / 把中文塞回 args |
//!
//! 离线靠 `download.proxy_mode=manual` + `proxy_url=http://127.0.0.1:1` 注入（连接被拒，
//! 不依赖这台机器真断网）。版本清单的缓存命中零网络另有一条纯单测，见
//! `versions.rs::a_fresh_cache_answers_without_touching_the_network`。

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::dto::{
    AccountKind, AccountView, AppCommand, AppEvent, Backend, VersionCategory,
    STARTUP_NET_BOTH_CODE, STARTUP_NET_UPDATE_CODE,
};
use crate::host::{CoreHost, HostEnv};
use crate::toast::ToastKind;

use super::StartupNetProbe;

/// 必失败的传输：所有 HTTP 走一个必然拒绝连接的本地代理。
const OFFLINE: &str = r#"{"download":{"proxy_mode":"manual","proxy_url":"http://127.0.0.1:1"}}"#;

/// 临时数据根。
fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("ull-m653-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    root
}

/// 一个带配置的数据根（缺省 `launcher.json` 时 `update.auto_check` 是出厂 true）。
fn env_with_config(root: &Path, json: &str) -> HostEnv {
    let env = HostEnv::at_root(root);
    std::fs::create_dir_all(env.layout.config()).expect("config 目录");
    std::fs::create_dir_all(env.layout.auth_data()).expect("auth 目录");
    std::fs::write(env.launcher_config(), json).expect("写 launcher.json");
    env
}

/// 造一份**未过期**的清单缓存（版本段因此零 HTTP）。
fn seed_fresh_manifest(env: &HostEnv) {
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

fn counts(probe: &StartupNetProbe) -> [u64; 3] {
    [probe.version(), probe.update(), probe.skin()]
}

/// 是否 CJK 字符（码位区间与 `packaging/check_cjk_literals.py` 一致）。
fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// 构造 + `RefreshAll` 只记账；首个 `tick` 才发车，之后不再重复。
#[test]
fn construction_and_refresh_arm_but_do_not_start_network() {
    let root = temp_root("arm");
    let env = env_with_config(&root, OFFLINE);
    seed_fresh_manifest(&env);

    let host = CoreHost::new(env);
    let probe = host.startup_net_probe();
    assert_eq!(
        counts(&probe),
        [0, 0, 0],
        "构造期一条网络动作都不许起（M641/M648 的口径，本单钉住它）"
    );

    let mut host = host;
    host.dispatch(AppCommand::RefreshAll);
    assert_eq!(
        counts(&probe),
        [0, 0, 0],
        "RefreshAll 只许记账：把任一 spawn 搬回这里，本断言当场红"
    );

    host.tick(Duration::from_millis(33));
    assert_eq!(
        counts(&probe),
        [1, 1, 1],
        "首个 tick 之后版本清单 / 自更新 / 皮肤各发起一次"
    );

    host.tick(Duration::from_millis(33));
    host.tick(Duration::from_millis(33));
    assert_eq!(
        counts(&probe),
        [1, 1, 1],
        "后续 tick 不许重复发车（每轮启动只各一次）"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// `update.auto_check=false` ⇒ 自更新检查一次都不发（时点变了，开关语义不变）。
#[test]
fn auto_check_off_starts_no_update_check() {
    let root = temp_root("autocheck");
    let json = r#"{"update":{"auto_check":false},"download":{"proxy_mode":"manual","proxy_url":"http://127.0.0.1:1"}}"#;
    let env = env_with_config(&root, json);
    seed_fresh_manifest(&env);

    let mut host = CoreHost::new(env);
    let probe = host.startup_net_probe();
    host.dispatch(AppCommand::RefreshAll);
    host.tick(Duration::from_millis(33));

    assert_eq!(probe.version(), 1, "版本清单照常后置发起");
    assert_eq!(probe.update(), 0, "关掉开关后自更新检查一次都不许发");
    assert_eq!(
        probe.skin(),
        1,
        "皮肤批次照常发起（没有 authlib 账户时零 HTTP）"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// `download.prefetch_versions=false` ⇒ 启动段不拉清单；用户进版本管理页时走的
/// `ListVersions` 仍落在同一条 `spawn_list`（计数端口证明它是既有路径，不是新造的一条）。
#[test]
fn prefetch_off_skips_the_startup_version_list() {
    let root = temp_root("prefetch");
    let json = r#"{"download":{"prefetch_versions":false,"proxy_mode":"manual","proxy_url":"http://127.0.0.1:1"}}"#;
    let env = env_with_config(&root, json);
    seed_fresh_manifest(&env);

    let mut host = CoreHost::new(env);
    let probe = host.startup_net_probe();
    host.dispatch(AppCommand::RefreshAll);
    host.tick(Duration::from_millis(33));

    assert_eq!(
        probe.version(),
        0,
        "关掉预取后启动段不许发清单请求（缓存命中也不许记这一笔）"
    );
    assert_eq!(probe.update(), 1, "自更新照常");
    assert_eq!(probe.skin(), 1, "皮肤批次照常（M697 的皮肤开关默认开）");

    // 用户第一次进版本管理页：app 派的就是既有的 `ListVersions`。
    host.dispatch(AppCommand::ListVersions(VersionCategory::Release));
    assert_eq!(
        probe.version(),
        1,
        "补拉必须走 `versions::spawn_list`（否则这里的计数不会动）"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// **复审 P1**：运行中把 `download.prefetch_versions` 从 false 改成 true，必须立刻补一次清单
/// 请求（不需要 `RefreshAll`，下一拍 `tick` 也不重复）；本来就是 true 时 set true 不重复发。
///
/// 变异证明：删掉 `dispatch/prefs.rs` 里 false→true 的补拉 ⇒ 第一条 `version()==1` 红；把条件
/// 里的 `!prefetch_was_on` 删掉 ⇒ 最后一条 `true→true 仍是 1` 红。
#[test]
fn switching_prefetch_on_refetches_without_a_refresh_all() {
    let root = temp_root("prefetch-toggle");
    let json = r#"{"download":{"prefetch_versions":false,"proxy_mode":"manual","proxy_url":"http://127.0.0.1:1"}}"#;
    let env = env_with_config(&root, json);
    seed_fresh_manifest(&env);

    let mut host = CoreHost::new(env);
    let probe = host.startup_net_probe();
    host.dispatch(AppCommand::RefreshAll);
    host.tick(Duration::from_millis(33));
    assert_eq!(probe.version(), 0, "预取关着：启动段不拉清单");

    // false → true：写成功之后立刻补一次（复用既有的 ListVersions 派发）。
    host.dispatch(AppCommand::SetSetting {
        key: "download.prefetch_versions".to_string(),
        value: "true".to_string(),
    });
    assert_eq!(
        probe.version(),
        1,
        "运行中打开预取必须立刻补一次清单请求（复审 P1）"
    );

    // 下一拍（没有 RefreshAll）不许因为「启动段」再发一次。
    host.tick(Duration::from_millis(33));
    assert_eq!(probe.version(), 1, "tick 不该重复发启动段请求");

    // 本来就是 true 再 set true：值没变，不许多发。
    host.dispatch(AppCommand::SetSetting {
        key: "download.prefetch_versions".to_string(),
        value: "true".to_string(),
    });
    assert_eq!(probe.version(), 1, "true→true 不许重发");

    let _ = std::fs::remove_dir_all(&root);
}

/// **复审 P2**：预取关掉时 `version_pending` 必须保持 `None`，否则本批永远不 `settled`、
/// 自更新失败的聚合提示也永远不弹。
///
/// 预取关 + 自更新离线：版本段零请求，失败只剩自更新一条 ⇒ 仍应弹出恰好一条 `update` 码的
/// 聚合提示。把 `begin_version` 挪到 `if` 外（置位不 spawn）⇒ 本用例在
/// `failure_toasts()==1` 那条断言上红（等到 30s 超时仍是 0）。
#[test]
fn prefetch_off_still_settles_the_update_failure_batch() {
    let root = temp_root("prefetch-settle");
    let json = r#"{"download":{"prefetch_versions":false,"proxy_mode":"manual","proxy_url":"http://127.0.0.1:1"}}"#;
    let env = env_with_config(&root, json);

    let mut host = CoreHost::new(env);
    let probe = host.startup_net_probe();
    host.dispatch(AppCommand::RefreshAll);
    host.tick(Duration::from_millis(33));
    assert_eq!(probe.version(), 0, "预取关着：版本段零请求");

    let deadline = Instant::now() + Duration::from_secs(30);
    while probe.failure_toasts() == 0 && Instant::now() < deadline {
        host.tick(Duration::from_millis(33));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        probe.failure_toasts(),
        1,
        "version_pending 不许悬着：自更新失败后本批仍要 settle 并弹一条聚合提示"
    );

    let toasts: Vec<_> = host
        .drain_events()
        .into_iter()
        .filter_map(|event| match event {
            AppEvent::Toast(toast) if matches!(toast.kind, ToastKind::Warn | ToastKind::Error) => {
                Some(toast)
            }
            _ => None,
        })
        .collect();
    assert_eq!(toasts.len(), 1, "本批只许一条失败提示：{toasts:?}");
    assert_eq!(
        toasts[0].key.as_deref(),
        Some(STARTUP_NET_UPDATE_CODE),
        "版本段没发 ⇒ 失败来源只有自更新：{toasts:?}"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// `account.skin_fetch=false` ⇒ 皮肤批次不发起、也不把账户记成「已抓过」；重开之后
/// 走既有的 `SetSetting` 闭环再刷一次账户，批次与集合都恢复。
///
/// 变异证明：删掉 `request_skins` 里的开关判据 ⇒ 第一次断言红；关时不清 `skin_requested`
/// ⇒ 重开后的集合断言红（已抓过的账户永远不会再抓，正是本单要修的那条路）。
#[test]
fn skin_off_skips_the_batch_and_switching_back_on_refetches() {
    let root = temp_root("skinoff");
    let json = r#"{"account":{"skin_fetch":false},"download":{"proxy_mode":"manual","proxy_url":"http://127.0.0.1:1"}}"#;
    let env = env_with_config(&root, json);
    seed_fresh_manifest(&env);

    let mut host = CoreHost::new(env);
    let probe = host.startup_net_probe();
    host.dispatch(AppCommand::RefreshAll);
    host.tick(Duration::from_millis(33));

    assert_eq!(
        probe.skin(),
        0,
        "关掉皮肤开关后连批次计数都不记（note_skin 在闸门之后）"
    );

    // 模拟「本进程里已经抓过某个账户」，再在当前（关闭）配置下刷一次：集合必须被清空。
    host.skin_requested.insert("account:skin".to_string());
    host.request_skins();
    assert!(
        host.skin_requested.is_empty(),
        "关闭期间不许留着「已抓过」的标记：留着会让重开后本进程永远不再抓"
    );

    // 重开：走 app 用的同一条 `SetSetting` 闭环（落盘 → 刷账户 → request_skins）。
    host.dispatch(AppCommand::SetSetting {
        key: "account.skin_fetch".to_string(),
        value: "true".to_string(),
    });
    assert_eq!(probe.skin(), 1, "重开之后批次再发一次");

    // 有了 authlib 账户之后，重开（集合已清空）会重新记账并起抓取。
    host.accounts.push(AccountView {
        id: "account:skin".to_string(),
        name: "Skin".to_string(),
        kind: AccountKind::Authlib,
        profile_id: "00000000-0000-0000-0000-000000000000".to_string(),
        login_name: String::new(),
        created: String::new(),
        active: false,
        server_url: "http://127.0.0.1:1".to_string(),
        skin: None,
    });
    host.request_skins();
    assert!(
        host.skin_requested.contains("account:skin"),
        "集合被清空过 ⇒ 重开后这个账户会被重新抓一次"
    );

    let _ = std::fs::remove_dir_all(&root);
}

/// 离线：版本清单与自更新都失败 ⇒ **一条**提示，文案给出两条既有重试入口。
///
/// 抓得住：逐条弹（版本一条 + 更新一条）/ 不聚合 / 失败静默。
#[test]
fn offline_failures_become_exactly_one_toast() {
    let root = temp_root("offline");
    let env = env_with_config(&root, OFFLINE);

    let mut host = CoreHost::new(env);
    let probe = host.startup_net_probe();
    host.dispatch(AppCommand::RefreshAll);
    host.tick(Duration::from_millis(33));

    let deadline = Instant::now() + Duration::from_secs(30);
    while probe.failure_toasts() == 0 && Instant::now() < deadline {
        host.tick(Duration::from_millis(33));
        std::thread::sleep(Duration::from_millis(10));
    }

    // 判据是「本批失败 Toast 的**总条数** = 1」，不是「含某句文案的条数 = 1」：
    // 若有人额外弹一条不同文案的失败（例如走 `handle.rs` 的「拉取版本清单失败：…」），
    // 这里也会红。
    let toasts: Vec<_> = host
        .drain_events()
        .into_iter()
        .filter_map(|event| match event {
            AppEvent::Toast(toast) if matches!(toast.kind, ToastKind::Warn | ToastKind::Error) => {
                Some(toast)
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        toasts.len(),
        1,
        "离线时两段失败只许产生一条失败提示（实际 {:?}）",
        toasts
            .iter()
            .map(|toast| toast.text.clone())
            .collect::<Vec<_>>()
    );
    // M687：句子（含两条重试入口）全在目录，失败段由三条码承载。presenter 不依赖 i18n，
    // 中文逐字在 app-iced 的 `app/tests/startup_net.rs` 断；这里只钉码与「args 为空」。
    let toast = &toasts[0];
    assert_eq!(
        toast.key.as_deref(),
        Some(STARTUP_NET_BOTH_CODE),
        "离线时两段都失败 ⇒ 取 both 那条码：{toast:?}"
    );
    assert!(
        toast.args.is_empty(),
        "M687：句子外壳全在目录，参数为空（中文不再进 args）：{:?}",
        toast.args
    );
    assert!(
        !toast.text.chars().any(is_cjk),
        "text 落的是稳定码本身，不许有中文：{}",
        toast.text
    );

    // 继续跑若干拍：同一批失败不许再弹（任何 Warn/Error 都算）。
    for _ in 0..5 {
        host.tick(Duration::from_millis(33));
    }
    let more: Vec<_> = host
        .drain_events()
        .into_iter()
        .filter_map(|event| match event {
            AppEvent::Toast(toast) if matches!(toast.kind, ToastKind::Warn | ToastKind::Error) => {
                Some(toast.text)
            }
            _ => None,
        })
        .collect();
    assert!(more.is_empty(), "同一批失败不许再弹：{more:?}");

    let _ = std::fs::remove_dir_all(&root);
}
