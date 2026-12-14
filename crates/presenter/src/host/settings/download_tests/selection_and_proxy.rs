//! **最近两轮接进来的两个键族**的守门：源选择（M294）与代理（M295）。
//!
//! 从 `download_tests.rs` 搬出只为守 400 行硬线（与 `support/server.rs` 拆出同一理由）：那条文件
//! 里这一族是最后两段，搬过来正文一字未改，只是多了一句「搬家原因」。
//!
//! ## 代理两键（M295）：`download.proxy_mode` / `download.proxy_url`
//!
//! 从文件走到**引擎配置**，走的是 GUI 的生产装配点 `host::engine::engine`（内部 `apply_tuning` →
//! `shared::set_tuning` → 按数据根重建）。
//!
//! 抓得住：① `tuning_of` 少读一个键（`proxy_mode` 或 `proxy_url`）⇒ 第一、三条红；② 非 manual 档
//! 也把地址塞进 `Manual` ⇒ 第一条红；③ `manual` + 空地址落成 `Direct`（设置页承诺的是「用系统代理」）
//! ⇒ 第四条红；④ 非法地址让引擎构造 panic ⇒ 最后一段红；⑤ 两行文案与三档语义脱钩 ⇒ 文案断言红。
//!
//! 抓不住：请求是不是**真的**经由代理（那是 core 的 `tests/download/engine_mock/proxy.rs`：本地假
//! 代理 + `.invalid` 目标 + 绝对 URI 请求行）；也抓不住发布版 GUI 的「下载 JDK」页——那条路径仍用
//! `EngineConfig::default()`（见 `docs/download-settings.md` §3.1.1 的 ❌ 一行）。

use super::*;
use unlucky_core::download::proxy::{ProxyProblem, ProxySetting};

/// 写文件 → 走生产装配点 → 返回「引擎拿到的代理档 + 引擎自报的问题」。
fn applied(tag: &str, document: serde_json::Value) -> (ProxySetting, Option<String>) {
    let (dir, env) = env_with(tag, document);
    std::fs::create_dir_all(env.layout.cache()).expect("cache 目录");
    let engine = crate::host::engine::engine(&env);
    let seen = (
        engine.config().proxy.clone(),
        engine.proxy_problem().map(str::to_string),
    );
    std::fs::remove_dir_all(&dir).ok();
    seen
}

#[test]
fn the_proxy_keys_travel_from_the_file_to_the_engine_config() {
    use unlucky_core::download::config::{EngineConfig, KEY_PROXY_MODE, KEY_PROXY_URL};

    // ① none（也是 schema 出厂值）：直连；**非 manual 档的地址被忽略**。
    assert_eq!(
        applied(
            "proxy-none",
            serde_json::json!({ "download": { "proxy_mode": "none", "proxy_url": "http://127.0.0.1:7890" } })
        ),
        (ProxySetting::Direct, None),
        "none 档必须是真直连，且地址不参与"
    );

    // ② system：跟随环境变量（同样是「不调代理 API」那一档，地址仍被忽略）。
    assert_eq!(
        applied(
            "proxy-system",
            serde_json::json!({ "download": { "proxy_mode": "system", "proxy_url": "http://127.0.0.1:7890" } })
        ),
        (ProxySetting::System, None)
    );

    // ③ manual：地址进结构（去空白）。
    assert_eq!(
        applied(
            "proxy-manual",
            serde_json::json!({ "download": { "proxy_mode": "manual", "proxy_url": " http://127.0.0.1:7890 " } })
        ),
        (
            ProxySetting::Manual {
                url: "http://127.0.0.1:7890".to_string()
            },
            None
        )
    );

    // ④ manual + 空地址 ⇒ 设置页那行文案承诺的「用系统代理」。
    assert_eq!(
        applied(
            "proxy-manual-empty",
            serde_json::json!({ "download": { "proxy_mode": "manual", "proxy_url": "" } })
        ),
        (ProxySetting::System, None)
    );

    // ⑤ 非法地址：不 panic、有可读原因、配置不撒谎（仍是用户写的 manual）。
    let (proxy, problem) = applied(
        "proxy-broken",
        serde_json::json!({ "download": { "proxy_mode": "manual", "proxy_url": "http://127.0.0.1:99999" } }),
    );
    assert_eq!(
        proxy,
        ProxySetting::Manual {
            url: "http://127.0.0.1:99999".to_string()
        }
    );
    let problem = problem.expect("解析不了必须留下原因（否则用户只会觉得「填了没用」）");
    assert!(problem.contains("http://127.0.0.1:99999"), "{problem}");

    // 两行文案必须与新语义一致（否则界面又回到「填了不知道算不算数」）。
    let (dir, env) = env_with("proxy-rows", serde_json::json!({}));
    let group_view = group(&env);
    let mode_row = row(&group_view, KEY_PROXY_MODE);
    // M477：三档的具体说法搬进了目录（中英各一份），presenter 只交模板码 + 参数。
    // 三档文案本身由 `catalog/settings/download.rs` 的用例与金表守——这边断的是「哪条模板」。
    assert_eq!(
        mode_row.description_key.as_deref(),
        Some(SettingRowView::CODE_PROXY_MODE_HINT),
        "代理模式那行必须挂着「三档」那条模板"
    );
    let url_row = row(&group_view, KEY_PROXY_URL);
    assert_eq!(
        url_row.description_key.as_deref(),
        Some(SettingRowView::CODE_PROXY_URL_HINT),
        "地址那行必须挂着「只在 manual 生效」那条模板"
    );
    assert!(
        url_row.note_key.is_none(),
        "合规地址不该有「已回落」那段：{:?}",
        url_row.note_key
    );
    // 加强（M477）：这两行的 prose 通道里**一个汉字都不许有**——英文界面一旦退回 prose 就漏中文。
    for row in [mode_row, url_row] {
        for text in [row.label.as_str(), row.description.as_str()] {
            assert!(
                !text.chars().any(is_cjk),
                "{} 的 prose 里还有中文：{text}",
                row.key
            );
        }
    }
    assert_eq!(
        EngineConfig::default().proxy,
        ProxySetting::System,
        "「没读设置」的档仍是跟随环境变量（auth / JDK 页走它），与本文件的三档翻译是两件事"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// **M294**：两个「源选择」键真的进了 `DownloadTuning`（删掉 `with_source_selection` ⇒ 两断言红）。
#[test]
fn the_two_source_selection_keys_reach_the_tuning() {
    use unlucky_core::download::{MirrorPreference, RegionPreference};
    let (dir, env) = env_with(
        "source-selection",
        serde_json::json!({ "download": { "region": "global", "mirror_preference": "official" } }),
    );
    let tuning = tuning_of(&env);
    assert_eq!(tuning.region, RegionPreference::Global);
    assert_eq!(tuning.mirror_preference, MirrorPreference::Official);
    std::fs::remove_dir_all(&dir).ok();
}

/// **回落必须被用户看见**（r1 复审 p2-2 的 GUI 侧判据）。
///
/// 断的是**这一行交给界面的东西**（设置页「HTTP 代理」那一行）：有第二段、那一段的码是
/// `CODE_PROXY_FALLBACK`、`args["problem"]` 是 core 的**问题码**、`args["raw"]` 是（脱敏后的）地址，
/// 而且这一整组 args 里**零 CJK**。合规地址那一行**没有**这句（否则天天挂一条假警告）。
///
/// 同源证明：这一行的码与引擎的 `proxy_problem()` 是同一个判定（宿主调
/// `ProxySetting::problem_detail`，引擎走 `apply`，两者共用 `manual_proxy` 那一个函数）。
///
/// 变异：删掉 `group()` 里那个 `match proxy_problem` ⇒ 第一段红（没有第二段）；让宿主把 core 的
/// **prose**（中文）塞进 args（M477 的老形状）⇒ 第三段的零 CJK 断言红。
#[test]
fn a_broken_proxy_url_is_shown_as_falling_back_to_direct() {
    use unlucky_core::download::config::KEY_PROXY_URL;

    const SECRET: &str = "PWMUSTNOTLEAK";
    let address = format!("http://user:{SECRET}@127.0.0.1:99999");
    let (dir, env) = env_with(
        "proxy-hint-broken",
        serde_json::json!({ "download": {
            "proxy_mode": "manual",
            "proxy_url": address,
        }}),
    );
    let group_view = group(&env);
    let url_row = row(&group_view, KEY_PROXY_URL);
    // M477：那段提示是**条件第二段**（`note_key` + args），句子在目录里。
    // M480：`args["problem"]` 从「core 拼好的中文句子」换成「core 的**码**」——界面靠它做第二跳。
    assert_eq!(
        url_row.note_key.as_deref(),
        Some(SettingRowView::CODE_PROXY_FALLBACK),
        "用不了的代理地址必须在设置页说出来：{:?}",
        url_row.note_key
    );
    assert_eq!(
        arg(url_row, "problem"),
        ProxyProblem::CODE_PORT_NOT_NUMBER,
        "端口越界必须走「端口不是 1–65535 之间的数字」那条模板"
    );
    let shown = arg(url_row, "raw");
    assert!(
        shown.contains("99999"),
        "提示里要带上用户写的那个地址（脱敏后）：{shown}"
    );
    assert!(!shown.contains(SECRET), "提示里泄漏了代理口令：{shown}");
    // 加强（M480）：交给界面的**每一个** args 值都零 CJK（中文只许出现在目录里）。
    for (name, value) in &url_row.args {
        assert!(
            !value.chars().any(is_cjk),
            "{} 的 args[{name}] 里还有中文：{value}",
            url_row.key
        );
    }
    for text in [url_row.label.as_str(), url_row.description.as_str()] {
        assert!(
            !text.chars().any(is_cjk),
            "{} 的 prose 里还有中文：{text}",
            url_row.key
        );
    }

    // 与引擎同源：宿主这一行说的就是引擎实际记录的那条结论（同一个判定函数）。
    std::fs::create_dir_all(env.layout.cache()).expect("cache 目录");
    let engine = crate::host::engine::engine(&env);
    let problem = engine
        .proxy_problem()
        .map(str::to_string)
        .expect("引擎侧也该记录这条原因");
    let core_problem = tuning_of(&env)
        .proxy
        .problem_detail()
        .expect("翻译层同一个判定");
    assert_eq!(
        core_problem.code(),
        arg(url_row, "problem"),
        "行上的码与 core 的判定必须是同一个"
    );
    assert_eq!(
        core_problem.prose(),
        problem,
        "设置页那一行的判定与引擎记录的那句必须是同一个结论：{problem}"
    );
    std::fs::remove_dir_all(&dir).ok();

    // 合规地址 ⇒ 不许有这条提示（假警告会让真的那条失效）。
    let (dir, env) = env_with(
        "proxy-hint-ok",
        serde_json::json!({ "download": { "proxy_mode": "manual", "proxy_url": "http://127.0.0.1:7890" } }),
    );
    let ok_group = group(&env);
    let ok_row = row(&ok_group, KEY_PROXY_URL);
    assert_eq!(ok_row.note_key, None, "合规地址不该有第二段");
    assert!(
        ok_row.description.is_empty() && !ok_row.args.contains_key("problem"),
        "合规地址连 args 都不该有：{:?}",
        ok_row.args
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// **同一个代理、不同的坏法 ⇒ 不同的码**（宿主只透传，不解释）。
///
/// 抓得住：`group()` 里把问题写死成一个常量（三种坏法会拿到同一个码）。
#[test]
fn two_different_proxy_failures_hand_the_ui_two_different_codes() {
    use unlucky_core::download::config::KEY_PROXY_URL;

    let mut seen = Vec::new();
    for (tag, url) in [
        ("proxy-shape-port", "http://127.0.0.1:99999"),
        ("proxy-shape-scheme", "socks5://127.0.0.1:1080"),
        ("proxy-shape-host", "http://:7890"),
    ] {
        let (dir, env) = env_with(
            tag,
            serde_json::json!({ "download": { "proxy_mode": "manual", "proxy_url": url } }),
        );
        let group_view = group(&env);
        let row_view = row(&group_view, KEY_PROXY_URL);
        let code = arg(row_view, "problem").to_string();
        assert_eq!(
            code,
            tuning_of(&env)
                .proxy
                .problem_detail()
                .expect("用不了")
                .code()
        );
        assert!(
            !code.chars().any(is_cjk),
            "码本身也必须是 ASCII（界面拿它当键查表）：{code}"
        );
        seen.push(code);
        std::fs::remove_dir_all(&dir).ok();
    }
    seen.dedup();
    assert_eq!(seen.len(), 3, "三种坏法必须各走各的模板：{seen:?}");
}

/// CJK 判据（宽松版：汉字 + 全角标点；与 `i18n` 的 `bridge::is_cjk` 同一口径的测试副本）。
fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}
