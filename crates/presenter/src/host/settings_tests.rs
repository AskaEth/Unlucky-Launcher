//! host/settings.rs 的单测（拆文件守 400 行上限）。
//!
//! **为什么单独一个文件**：`settings.rs` 正好顶在 400 行硬线上，而「设置写进去到底有没有生效」
//! 这一类用例恰恰需要反复构造数据根 + 读写 `launcher.json`，塞回生产文件就只剩砍论证注释这一条路。
//! 本文件与它守的代码同目录、同名族（`settings.rs` 的 `#[path]` 挂载），**不是**随手放的杂项目。

use super::*;

fn env_in(dir: &std::path::Path) -> HostEnv {
    std::fs::create_dir_all(dir.join(".ULL/config")).expect("config");
    HostEnv::at_root(dir)
}

/// **M193 守门**：把设置改成 2 ⇒ **下一次取到的引擎**的并发闸门真是 2（探针读 `Semaphore`）。
///
/// 这是「设置项说假话」那条缺陷族的正面守门。断言分三段，缺一段都守不住：
///
/// 1. 写设置（走 `SetSetting` 同一条 `settings::set`）；
/// 2. 走宿主真正的取引擎入口 `host::engine::engine(env)`（它负责把设置灌进 core 调优）；
/// 3. 读**引擎的真实闸门** `concurrency_probe()`，不是 `config().max_concurrency`。
///
/// 变异证明（只改实现侧）：
/// * 把 `host/engine.rs::engine` 里那行 `apply_tuning` 删掉 ⇒ 引擎按出厂 8 建，探针读到 8，红；
/// * 把 `core::download::shared::build` 里的 `tune.apply_to(EngineConfig::default())` 换回
///   `EngineConfig::default()` ⇒ 同样读到 8，红；
/// * 把 `settings/download.rs::tuning_of` 读错键名（例如 `download.threads`）⇒ 读到默认 8，红。
///
/// `download.gh_proxy` 那一路**没有**端到端用例：那个键由 M197 登记，尚未合入 dev，而
/// `setting::document` 只认已登记的键（未登记的键进不了 `effective()`），所以这里写进文件也读不出来。
/// core 侧有「调优三档 → 候选链」的守卫（`download/shared.rs`），端到端那一半登记为 M197 的 follow-up。
#[test]
fn the_concurrency_setting_reaches_the_real_download_engine() {
    let dir = std::env::temp_dir().join(format!("ull-host-tune-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let env = env_in(&dir);

    set(&env, "download.concurrency", "2").expect("写并发");
    set(&env, "download.retry_limit", "1").expect("写尝试次数");

    let engine = crate::host::engine::engine(&env);
    assert_eq!(engine.concurrency_probe(), 2, "闸门必须真是 2 张许可");
    assert_eq!(
        engine.config().max_attempts_per_source,
        1,
        "尝试次数也要吃到设置"
    );

    // P2-1：`retry_limit = 0`（旧配置里真有）必须写得回去、且引擎真的只试一次（不是出厂 3）。
    set(&env, "download.retry_limit", "0").expect("0 是合法值（旧版档位）");
    let zero = crate::host::engine::engine(&env);
    println!(
        "retry_limit=0 => store={:?} engine.config().max_attempts_per_source={}",
        env.store().doc().effective_i64("download.retry_limit"),
        zero.config().max_attempts_per_source
    );
    assert_eq!(
        zero.config().max_attempts_per_source,
        1,
        "0 必须落成「只试一次」，不许回落出厂 3"
    );

    // 改回去 ⇒ 下一次取到的引擎跟着换（不是「重启才生效」）。
    set(&env, "download.concurrency", "16").expect("再写并发");
    let rebuilt = crate::host::engine::engine(&env);
    assert_eq!(rebuilt.concurrency_probe(), 16);
    assert!(
        !std::sync::Arc::ptr_eq(&engine, &rebuilt),
        "参数变了必须换引擎，否则新值落不到在飞的那份上"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// 快照里**只**会有「有渲染器」的那几组：今天 `download` + `mcp` + M697 的 `account`。前两组由
/// `pages/settings/{download.rs,mcp/mod.rs}` 按 `GROUP_ID` 取组画真控件；`account` 由通用页按 id
/// 取那一行（`pages/settings/general.rs` 的 `skin_fetch_row`）。
///
/// **M520 之前**这里断言的是五组（`download` / `java` / `data` / `ai` / `mcp`），那三组后来被查明
/// 没有任何渲染器（iced 的都是自绘页，唯一画过它们的是退役 Slint 树）⇒ 生产者删了，断言跟着收窄。
/// 这条用例现在的价值是**反过来的**：谁再往 `groups()` 里加一个没人渲染的组，它会红。
#[test]
fn the_snapshot_carries_only_groups_with_a_renderer() {
    let dir = std::env::temp_dir().join(format!("ull-host-settings-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let env = env_in(&dir);
    let groups = groups(&env);
    let ids: Vec<&str> = groups.iter().map(|group| group.id.as_str()).collect();
    assert_eq!(ids, vec!["download", "mcp", "account"]);
    let keys: Vec<&str> = groups
        .iter()
        .flat_map(|group| group.rows.iter())
        .map(|row| row.key.as_str())
        .collect();
    for key in [
        "download.region",
        "download.mirror_preference",
        "agent.mcp.enabled",
        "agent.mcp.port",
        "account.skin_fetch",
    ] {
        assert!(keys.contains(&key), "缺少 {key}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn set_parses_types_and_persists() {
    let dir = std::env::temp_dir().join(format!("ull-host-settings-w-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let env = env_in(&dir);

    set(&env, "download.concurrency", "16").expect("写并发");
    set(&env, "agent.mcp.enabled", "true").expect("写开关");
    set(&env, "agent.mcp.port", "48000").expect("写端口");
    set(&env, "download.region", "cn").expect("写地区");

    let groups = groups(&env);
    let row = |key: &str| {
        groups
            .iter()
            .flat_map(|g| g.rows.iter())
            .find(|r| r.key == key)
            .cloned()
    };
    assert_eq!(row("download.concurrency").unwrap().selected, 2);
    assert!(row("agent.mcp.enabled").unwrap().flag);
    assert_eq!(row("agent.mcp.port").unwrap().value_text, "48000");
    assert_eq!(row("download.region").unwrap().selected, 1);

    assert!(set(&env, "download.concurrency", "abc").is_err());
    assert!(set(&env, "agent.mcp.enabled", "maybe").is_err());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn detect_region_action_removes_cache() {
    let dir = std::env::temp_dir().join(format!("ull-host-settings-r-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let env = env_in(&dir);
    let path = env.layout.cache().join("region.json");
    std::fs::create_dir_all(env.layout.cache()).expect("cache");
    std::fs::write(&path, "{}").expect("写缓存");
    set(&env, "download.action.detect_region", "").expect("检测");
    assert!(!path.exists());
    std::fs::remove_dir_all(&dir).ok();
}

/// **P1-1 的回归**：整窗透明度是 `ValueKind::Float` 的键，`SetSetting` 的载荷是字符串。
///
/// 历史（复审 r1 P1-1）：`parse_value` 只认硬编码的 Int/Bool 键名，Float 键被当成字符串交给
/// `store.set`，schema 的 `as_f64()` 对 String 返回 None ⇒ `InvalidValue` ⇒ **`save()` 不执行**，
/// 于是 α 只在内存生效、重启回旧值，且每次拖动弹一条 Error toast。
///
/// 抓得住：`set` → 落盘 → **新开一个 store（= 模拟重启）** 读回同一值。
/// 抓不住：UI 侧是否真的把滑块接到 `SetSetting`（由 `app` 侧的 `on_appearance` 测试管）。
#[test]
fn float_key_round_trips_through_set_setting() {
    let dir = std::env::temp_dir().join(format!("ull-host-settings-float-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let env = env_in(&dir);

    set(&env, "appearance.window_opacity", "0.8").expect("写整窗透明度");
    set(&env, "appearance.panel_alpha", "0.55").expect("写面板透明度");

    // 新开一个 store：从磁盘重新加载（等价「重启进程」）。
    let reopened = env.store();
    assert_eq!(
        reopened.doc().effective_f64("appearance.window_opacity"),
        Some(0.8)
    );
    assert_eq!(
        reopened.doc().effective_f64("appearance.panel_alpha"),
        Some(0.55)
    );

    // 越界仍然被 schema 拒绝（钳位在 core 的读侧，写侧是拒绝）。
    assert!(set(&env, "appearance.window_opacity", "0.0").is_err());
    // 非数字报人话，而不是「期望数字，实际是 \"abc\"」这种 schema 原话。
    assert!(set(&env, "appearance.window_opacity", "abc").is_err());
    assert!(set(&env, "appearance.window_opacity", "NaN").is_err());
    std::fs::remove_dir_all(&dir).ok();
}

/// **集合级守门（复审 P1-1 要求的那条）**：schema 里**每一个** `ValueKind::Float` 的键都必须
/// 能被 `SetSetting` 写回，而不只是 `window_opacity`。
///
/// 为什么这条比单键测试重要：下次谁再加一个 Float 键（比如玻璃强度、模糊半径），
/// 只要 `parse_value` 又退化成「硬编码表」，这里立刻红——单键测试抓不住新键。
///
/// 抓得住：类型解析与 `save()` 是否真的执行（读回是**新开 store**，走磁盘）。
/// 抓不住：UI 控件是否接上了这些键（那是各页面的接线测试）。
#[test]
fn every_float_key_in_the_schema_can_be_written_back() {
    let dir =
        std::env::temp_dir().join(format!("ull-host-settings-allfloat-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let env = env_in(&dir);

    let schema = unlucky_core::setting::keys::launcher_schema();
    let mut checked = 0_usize;
    for spec in schema.specs() {
        let unlucky_core::setting::spec::ValueKind::Float { min, max } = spec.kind else {
            continue;
        };
        // 取一个落在 [min, max] 内的值（0.5 是多数区间的好选择，落不进时取中点）。
        let target = if (min..=max).contains(&0.5) {
            0.5
        } else {
            (min + max) / 2.0
        };
        set(&env, spec.key, &format!("{target}"))
            .unwrap_or_else(|error| panic!("Float 键 {} 写不回：{error:?}", spec.key));
        let reread = env
            .store()
            .doc()
            .effective_f64(spec.key)
            .unwrap_or_else(|| panic!("Float 键 {} 写完后读不到", spec.key));
        assert!(
            (reread - target).abs() < 1e-9,
            "Float 键 {} 写 {target} 读回 {reread}",
            spec.key
        );
        checked += 1;
    }

    assert!(
        checked >= 3,
        "schema 里 Float 键只剩 {checked} 个：本断言要求 ≥3（window_opacity / panel_alpha / bg_dim / ui.scale）。\
         若是有意删减，请同步更新这条断言"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// M484：设置错误的「码 + args」与**行通道**互不串门（presenter 是这两条路的夹层）。
///
/// 为什么这条在 presenter：`core::setting::error::SettingError` 的码要穿过它两次（助手页回执、
/// MCP 令牌行），而 presenter 自己**不拼句子**（M480 的硬规矩：句子在目录里）。这条守两件事：
///
/// ① **码是 ASCII**：它要进日志、进 JSONL 事件流、要能 grep —— 中文码在这三条路上都会出问题；
/// ② **错误通道的参数名不在** [`unlucky_presenter::dto::SettingRowView::ARG_NAMES`] 白名单里：
///    它们是错误通道的私有词汇（`path` / `reason` / `compat` / `key` / `replaced_by` / `from` /
///    `to`）。哪天有人想把 `path` 塞进某一行的 `args`，必须先扩白名单——否则 UI 侧
///    `Catalog::render` 求不出值，界面上会印出一个没人替换的生占位符（M480 r1 复审踩过的那条）。
///
/// **M520 从 `settings/ai_tests.rs` 搬来**：它守的是 `SettingError` 的码通道与 `SettingRowView`
/// 的白名单之间的关系，与哪个分组无关；那份文件随 `ai` 组生产者一起删了，这条判据不能陪葬。
#[test]
fn the_setting_error_codes_are_ascii_and_never_travel_in_row_args() {
    use std::path::PathBuf;

    use unlucky_core::setting::error::SettingError;
    use unlucky_core::setting::schema::{SchemaCompat, SchemaVersion};

    use crate::dto::SettingRowView;

    // 每个变体一条样本；七个参数名全数到场。M486 之后 `Io` 那条带的是 `PermissionDenied` ⇒ 它的码是
    // `setting.error.io.permission_denied`（只要 `{path}`），`{reason}` 由 `InvalidValue` / `Migration`
    // 覆盖——于是「码是 ASCII、参数名撞不进行通道」这两条在 `Io` 分化后仍然逐个参数名验到。
    let samples = [
        SettingError::Io {
            path: PathBuf::from("/tmp/launcher.json"),
            source: std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied"),
        },
        SettingError::Unreadable {
            path: PathBuf::from("/tmp/launcher.json"),
            compat: SchemaCompat::Invalid,
        },
        SettingError::UnknownKey {
            key: "nope.key".to_string(),
        },
        SettingError::InvalidValue {
            key: "ai.model".to_string(),
            reason: "太长".to_string(),
            neutral_reason: None,
        },
        SettingError::DeprecatedKey {
            key: "old.key".to_string(),
            replaced_by: "new.key",
        },
        SettingError::Migration {
            from: SchemaVersion::new(1, 0, 0),
            to: SchemaVersion::new(2, 0, 0),
            reason: "缺一步".to_string(),
        },
    ];

    assert_eq!(
        SettingError::ALL_CODES.len(),
        16,
        "core 的 `SettingError` 码数变了：UI 侧的接线表要跟着加（那边也是十六条）"
    );
    for code in SettingError::ALL_CODES {
        assert!(
            code.is_ascii() && code.starts_with("setting.error."),
            "码必须是 ASCII 且带 `setting.error.` 前缀（按前缀接线）：{code}"
        );
    }

    let mut seen: Vec<&str> = Vec::new();
    for error in &samples {
        assert!(
            SettingError::ALL_CODES.contains(&error.code()),
            "{} 不在 ALL_CODES 里",
            error.code()
        );
        for (name, _) in error.args() {
            assert!(
                !SettingRowView::ARG_NAMES.contains(&name),
                "{} 的 {{{name}}} 撞上了行 args 白名单：错误通道的词汇不许混进行通道",
                error.code()
            );
            if !seen.contains(&name) {
                seen.push(name);
            }
        }
    }
    // 七个名字都见过了（哪天真把某个参数删了，这里会红，提醒同步 UI 侧的模板）。
    seen.sort_unstable();
    assert_eq!(
        seen,
        vec![
            "compat",
            "from",
            "key",
            "path",
            "reason",
            "replaced_by",
            "to"
        ],
        "参数名的集合变了"
    );
}
