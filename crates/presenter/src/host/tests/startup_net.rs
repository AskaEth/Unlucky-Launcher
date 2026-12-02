//! M653：启动联网三段的时点与失败聚合（真 `CoreHost` + 临时数据根）。
//!
//! | 用例 | 判据 | 变异 |
//! |---|---|---|
//! | [`construction_and_refresh_arm_but_do_not_start_network`] | 构造 + `RefreshAll` 后计数全 0，首个 `tick` 后各 1，且不重复 | 把任一 `spawn_*` 搬回 `refresh_all` |
//! | [`auto_check_off_starts_no_update_check`] | `update.auto_check=false` ⇒ update 计数 0 | 把 `should_check_on_start` 门控删掉 |
//! | [`offline_failures_become_exactly_one_toast`] | 版本清单 + 自更新都失败 ⇒ 只弹一条提示，文案带两条重试入口 | 逐条弹 / 只弹一条但不聚合 |
//!
//! 离线靠 `download.proxy_mode=manual` + `proxy_url=http://127.0.0.1:1` 注入（连接被拒，
//! 不依赖这台机器真断网）。版本清单的缓存命中零网络另有一条纯单测，见
//! `versions.rs::a_fresh_cache_answers_without_touching_the_network`。

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::dto::{AppCommand, AppEvent, Backend};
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
    let text = &toasts[0].text;
    assert!(text.contains("版本清单"), "提示要点名版本清单：{text}");
    assert!(text.contains("自更新检查"), "提示要点名自更新检查：{text}");
    assert!(text.contains("刷新"), "提示要给出版本页的重试入口：{text}");
    assert!(
        text.contains("立即检查"),
        "提示要给出设置页更新的重试入口：{text}"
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
