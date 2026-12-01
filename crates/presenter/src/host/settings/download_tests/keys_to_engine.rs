//! 「**键从文件走到引擎**」的两条：`download.gh_proxy` 三态（P3-3 选的那一支）与三个超时键（M292）——
//! 这一族的判据落在 `tuning_of` 与 `engine.config()` 上，不只落在行上。
//!
//! M531：从 `download_tests.rs` 搬出只为守 400 行硬线（与 `selection_and_proxy.rs` 同一理由），
//! 两条用例的属性、断言与正文一字未改；改什么去哪找见 `download_tests.rs` 文件头那张表。

use super::*;

/// **P3-3（选了「在下载设置页补一条 gh_proxy 端到端链」这一支）**：
/// 文件里的 `download.gh_proxy` → `store` → [`tuning_of`] → core 的三态 → 行上的值与那句
/// 「当前生效：…」。三档各走一遍。
///
/// 抓得住：① 键名读错（例如 `download.gh-proxy`）⇒ 三档全部退回 `Builtin`，`off`/`prefix` 两档红；
/// ② 三态翻译被拍平（`off` 也当 `Builtin`）⇒ 第二档红；③ 行上只画文件原文、不画生效档位
/// ⇒ 那一句文案红（页面上「填了 off 却没关」的那种谎正是它兜的）。
/// 抓不住：候选链里到底生成了什么（那是 `shared.rs` 的 `expand()`，core 侧已有用例），
/// 也抓不住真下载时是否走那条链（要网络）。
///
/// 为什么选这一支而不是拆 core 的 `gh_proxy_override_reaches_the_profile_and_the_chain`：
/// 那个文件不在本 mission 的 scope（`crates/core/**`），拆它得由 core 线另立 mission；
/// 而「设置文件 → 宿主 → 三态」这一段的缺口正是本 mission 要接的路，补在这里能证明整条链
/// 从用户手写的那串字节开始就是通的。
#[test]
fn the_gh_proxy_key_travels_from_the_file_to_the_core_tri_state() {
    use unlucky_core::download::config::KEY_GH_PROXY;

    // ① 留空 = 跟随内置默认（空串不是「关」）。
    let (empty_dir, empty_env) = env_with(
        "gh-empty",
        serde_json::json!({ "download": { "gh_proxy": "" } }),
    );
    let empty_group = group(&empty_env);
    let empty_row = row(&empty_group, KEY_GH_PROXY);
    assert_eq!(tuning_of(&empty_env).gh_proxy, GhProxyOverride::Builtin);
    assert_eq!(empty_row.value_text, "", "文件里的原文照旧回填");
    // M477：三档是**档位码**（句子在目录里），覆盖档把前缀放 args。
    assert_eq!(
        arg(empty_row, "state"),
        SettingRowView::CODE_GH_STATE_BUILTIN,
        "空串是「跟随内置默认」，不是「关闭」"
    );
    assert_eq!(empty_row.args.get("prefix"), None);

    std::fs::remove_dir_all(&empty_dir).ok();

    // ② 填 off = 关（不生成任何 gh-proxy 候选）。
    let (off_dir, off_env) = env_with(
        "gh-off",
        serde_json::json!({ "download": { "gh_proxy": "off" } }),
    );
    let off_group = group(&off_env);
    let off_row = row(&off_group, KEY_GH_PROXY);
    assert_eq!(tuning_of(&off_env).gh_proxy, GhProxyOverride::Off);
    assert_eq!(off_row.value_text, "off");
    assert_eq!(
        arg(off_row, "state"),
        SettingRowView::CODE_GH_STATE_OFF,
        "填了 off 就是关"
    );

    std::fs::remove_dir_all(&off_dir).ok();

    // ③ 填 URL 前缀 = 覆盖它。
    let (prefix_dir, prefix_env) = env_with(
        "gh-prefix",
        serde_json::json!({ "download": { "gh_proxy": "https://gh.example/" } }),
    );
    let prefix_group = group(&prefix_env);
    let prefix_row = row(&prefix_group, KEY_GH_PROXY);
    assert_eq!(
        tuning_of(&prefix_env).gh_proxy,
        GhProxyOverride::Prefix("https://gh.example/".to_string())
    );
    assert_eq!(prefix_row.value_text, "https://gh.example/");
    assert_eq!(
        arg(prefix_row, "state"),
        SettingRowView::CODE_GH_STATE_PREFIX
    );
    assert_eq!(
        arg(prefix_row, "prefix"),
        "https://gh.example/",
        "覆盖档必须把生效的前缀放进 args（句子由目录填）"
    );

    std::fs::remove_dir_all(&prefix_dir).ok();
}

/// **M292：三个超时键从文件走到引擎配置**（`download.throughput_floor_kib` /
/// `stall_timeout_secs` / `response_timeout_secs`）。
///
/// GUI 的每一条下载都经 `tuning_of` → `shared::set_tuning` → 引擎重建，所以这一段通了，慢链路用户
/// 手改 `launcher.json` 就有自救手段。这三个键**还没有界面行**（见本文件模块头）——`tuning_of` 是
/// 它们唯一的入口，也正是因此这里要逐字段断言，而不是只看「行上画了什么」。
///
/// 抓得住：① 宿主少读一个键（例如漏了 `KEY_THROUGHPUT_FLOOR`）⇒ 对应断言红；② KiB→字节换算写错
/// （少乘 1024）⇒ 吞吐下限那条红；③ 回落口径被改成「夹到边界」⇒ 越界那条红；④（M292 返工后补强）
/// `host::engine::engine` 这一跳 —— 它内部的 `apply_tuning` 没被调用、或 `shared` 装配点没用
/// `apply_to`，`engine.config()` 就是出厂值，三条断言全红。
/// 抓不住：真机慢链路的实际体验（离线环境，见 M292 报告的未验项）。
#[test]
fn the_three_timeout_keys_travel_from_the_file_to_the_engine_config() {
    use std::time::Duration;
    use unlucky_core::download::config::{
        KEY_CHUNK_STALL, KEY_RESPONSE_TIMEOUT, KEY_THROUGHPUT_FLOOR,
    };

    let (dir, env) = env_with(
        "timeouts",
        serde_json::json!({ "download": {
            "throughput_floor_kib": 16,
            "stall_timeout_secs": 300,
            "response_timeout_secs": 180,
        }}),
    );
    let tuning = tuning_of(&env);
    assert_eq!(tuning.min_avg_throughput, 16 * 1024);
    assert_eq!(tuning.chunk_stall_timeout, Duration::from_secs(300));
    assert_eq!(tuning.response_timeout, Duration::from_secs(180));

    // 引擎拿到的是同一组值 —— **走 GUI 的生产装配点**：`host::engine::engine`（内部先
    // `apply_tuning` → `shared::set_tuning` → 按数据根重建），不是本用例自己拼一个 `apply_to`。
    // 这一跳要是断了（宿主没把调优交给 core），下面的断言就红。
    std::fs::create_dir_all(env.layout.cache()).expect("cache 目录");
    let engine = crate::host::engine::engine(&env);
    let cfg = engine.config();
    assert_eq!(cfg.min_avg_throughput, 16 * 1024);
    assert_eq!(cfg.chunk_stall_timeout, Duration::from_secs(300));
    assert_eq!(cfg.response_timeout, Duration::from_secs(180));
    // 诊断行与配置同源（CLI 把它写进日志；GUI 侧这里是同一份字符串的来源）。
    assert!(
        tuning.summary().contains("吞吐下限=16KiB/s"),
        "{}",
        tuning.summary()
    );
    // 三个键名常量必须真的登记在 schema 里（写错 = 「用户设了没生效」的静默退化）。
    let schema = unlucky_core::setting::keys::launcher_schema();
    for key in [KEY_THROUGHPUT_FLOOR, KEY_CHUNK_STALL, KEY_RESPONSE_TIMEOUT] {
        assert!(schema.spec(key).is_some(), "{key} 没登记");
    }
    std::fs::remove_dir_all(&dir).ok();

    // 不设 = 出厂值（这三个键没有界面行，「不设」是最常见的状态）。
    let (dir, env) = env_with("timeouts-default", serde_json::json!({}));
    assert_eq!(tuning_of(&env), DownloadTuning::default());
    std::fs::remove_dir_all(&dir).ok();

    // 非法值（0 / 越界）回落出厂，不穿透、不 panic。
    let (dir, env) = env_with(
        "timeouts-bad",
        serde_json::json!({ "download": {
            "throughput_floor_kib": 0,
            "stall_timeout_secs": 0,
            "response_timeout_secs": 99_999,
        }}),
    );
    assert_eq!(tuning_of(&env), DownloadTuning::default());
    std::fs::remove_dir_all(&dir).ok();
}
