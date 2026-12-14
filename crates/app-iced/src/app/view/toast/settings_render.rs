//! M685：设置 / 自更新失败的**中文逐字渲染** + 端到端判据。
//!
//! ## 为什么需要这一条
//!
//! presenter 侧只能断言 `Reason` 的 `key` + `args`（那个 crate 不依赖 i18n）；「中文句子是否逐字
//! 等于改前 `host/settings.rs` / `host/update_state.rs` 里那一句」必须在这里验：把码经
//! [`super::super::keys::of`] 接进目录，用 `Catalog::of(Lang::ZhCn).render` 渲染，再与改前原句逐字比较。
//!
//! ## 判据
//!
//! 1. 夹具码集合 == [`SETTINGS_REASON_CODES`]（新增码没给逐字夹具 ⇒ 红）；
//! 2. 每条码的中文渲染 == 原句；
//! 3. 英文渲染里没有 CJK、也没有残留占位符；
//! 4. 走真实命令路径（`AppCommand::SetSetting` → `CoreHost` → Toast）上屏的是中文句，不是稳定码。

use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::{
    AppCommand, AppEvent, Backend, SETTINGS_REASON_CODES, SETTING_BOOL_REQUIRED_CODE,
    SETTING_FLOAT_REQUIRED_CODE, SETTING_INT_REQUIRED_CODE, SETTING_REGION_CACHE_CLEAR_FAILED_CODE,
    SETTING_SAVE_FAILED_CODE, SETTING_WRITE_FAILED_CODE, UPDATE_AUTO_CHECK_NOT_SAVED_CODE,
    UPDATE_AUTO_CHECK_WRITE_REFUSED_CODE, UPDATE_CONFIG_WRITE_FAILED_CODE,
};
use unlucky_presenter::host::{CoreHost, HostEnv};

use super::super::{keys, wording_of};
use super::args_guard::USER_DATA_ARGS;

/// 改前的原句（占位符代入后的原文）+ 渲染参数。
type Case = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static str,
);

const CASES: &[Case] = &[
    (
        SETTING_WRITE_FAILED_CODE,
        &[
            ("key", "ai.model"),
            ("error", "permission denied (os error 5)"),
        ],
        "设置 ai.model 失败：permission denied (os error 5)",
    ),
    (
        SETTING_SAVE_FAILED_CODE,
        &[("error", "disk full (os error 112)")],
        "保存设置失败：disk full (os error 112)",
    ),
    (
        SETTING_BOOL_REQUIRED_CODE,
        &[("key", "download.gh_proxy"), ("value", "maybe")],
        "download.gh_proxy 需要布尔值：maybe",
    ),
    (
        SETTING_INT_REQUIRED_CODE,
        &[("key", "download.concurrency"), ("value", "many")],
        "download.concurrency 需要整数：many",
    ),
    (
        SETTING_FLOAT_REQUIRED_CODE,
        &[("key", "ui.scale"), ("value", "big")],
        "ui.scale 需要有限数字：big",
    ),
    (
        SETTING_REGION_CACHE_CLEAR_FAILED_CODE,
        &[("error", "permission denied (os error 5)")],
        "清地区缓存失败：permission denied (os error 5)",
    ),
    (
        UPDATE_AUTO_CHECK_WRITE_REFUSED_CODE,
        &[("error", "permission denied (os error 5)")],
        "写 update.auto_check 被拒：permission denied (os error 5)",
    ),
    (
        UPDATE_AUTO_CHECK_NOT_SAVED_CODE,
        &[],
        "update.auto_check 没有落盘（配置只读或文件不可信）",
    ),
    (
        UPDATE_CONFIG_WRITE_FAILED_CODE,
        &[
            ("path", "D:/ULL/.ULL/config/launcher.json"),
            ("error", "permission denied (os error 5)"),
        ],
        "写 D:/ULL/.ULL/config/launcher.json 失败：permission denied (os error 5)",
    ),
];

fn has_cjk(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF))
}

#[test]
fn every_settings_reason_code_renders_the_original_chinese_sentence() {
    let mut covered: Vec<&str> = CASES.iter().map(|(code, _, _)| *code).collect();
    let mut expected: Vec<&str> = SETTINGS_REASON_CODES.to_vec();
    covered.sort_unstable();
    expected.sort_unstable();
    assert_eq!(
        covered, expected,
        "逐字夹具必须覆盖 `dto::SETTINGS_REASON_CODES`（新增码先给原句，再谈接线）"
    );

    for (code, args, old_sentence) in CASES {
        let key = keys::of(code)
            .unwrap_or_else(|| panic!("{code} 在接线表里没有落点 ⇒ 英文/中文都只会画出码本身"));
        let rendered = Catalog::of(Lang::ZhCn).render(key, args);
        assert_eq!(
            &rendered, old_sentence,
            "{code} 的中文渲染必须逐字等于改前 host/settings.rs / host/update_state.rs 的原句"
        );
    }
}

#[test]
fn every_settings_reason_code_renders_english_without_leftover_placeholders() {
    for (code, args, _) in CASES {
        let key = keys::of(code).expect("接线表落点");
        let neutral: Vec<(&str, &str)> = args
            .iter()
            .map(|(name, value)| {
                if USER_DATA_ARGS.contains(name) {
                    (*name, "user-data")
                } else {
                    (*name, *value)
                }
            })
            .collect();
        let rendered = Catalog::of(Lang::En).render(key, &neutral);
        assert!(
            !rendered.contains('{'),
            "{code} 的英文渲染残留占位符：{rendered:?}"
        );
        assert!(
            !has_cjk(&rendered),
            "{code} 的英文渲染仍含 CJK：{rendered:?}"
        );
    }
}

/// 夹具全集（`args_guard::FIXTURES`）与逐字用例的码集合相同——两处新增码必须同步。
#[test]
fn the_verbatim_cases_and_the_guard_fixtures_agree() {
    let mut cases: Vec<&str> = CASES.iter().map(|(code, _, _)| *code).collect();
    let mut fixtures: Vec<&str> = super::args_guard_settings::SETTINGS_FIXTURES
        .iter()
        .map(|(code, _)| *code)
        .filter(|code| SETTINGS_REASON_CODES.contains(code))
        .collect();
    cases.sort_unstable();
    fixtures.sort_unstable();
    assert_eq!(
        cases, fixtures,
        "逐字用例与 args 守卫必须覆盖同一批设置码（两处都改，别只改一处）"
    );
}

/// **端到端**：设置页的类型错误上屏的是目录里的中文句，不是稳定码本身。
///
/// presenter 侧的 `settings_reason_tests` 钉住「Toast 带 key + 参数」；这里钉住「画出来的那句不是码」
/// ——两处合起来就是 M685 过渡态的关门判据。
#[test]
fn a_setting_error_is_drawn_as_chinese_not_the_stable_code() {
    let dir = std::env::temp_dir().join(format!("ull-m685-toast-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut host = CoreHost::new(HostEnv::at_root(&dir));
    host.dispatch(AppCommand::SetSetting {
        key: "download.concurrency".to_string(),
        value: "many".to_string(),
    });
    let toast = host
        .drain_events()
        .into_iter()
        .find_map(|event| match event {
            AppEvent::Toast(toast) => Some(toast),
            _ => None,
        })
        .expect("类型错误必须弹一条 Toast");
    assert_eq!(
        toast.key.as_deref(),
        Some(SETTING_INT_REQUIRED_CODE),
        "Toast 必须带稳定码"
    );
    assert_eq!(
        toast.text, SETTING_INT_REQUIRED_CODE,
        "text 是兜底：落码本身，不是中文"
    );
    let painted = wording_of(Catalog::of(Lang::ZhCn), &toast);
    assert_eq!(
        painted, "download.concurrency 需要整数：many",
        "设置页错误必须画出目录里的中文句"
    );
    assert!(
        !painted.contains(SETTING_INT_REQUIRED_CODE),
        "稳定码不许上屏：{painted}"
    );
    assert!(
        !toast.args.iter().any(|(_, value)| has_cjk(value)),
        "args 里不许有中文：{:?}",
        toast.args
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// **P2-1 的已知缺口钉在明处**：`ReadOnly` / `Unreadable` 的 `machine()` 退回旧中文 `Display`
/// （不拼 `码 name=value`），中文界面因此仍能看到改前那句完整的话。
///
/// 抓得住：有人把 `machine()` 的兜底改成机器串 ⇒ 这里会看到 `setting.error.read_only path=…`；
/// 抓不住：英文界面这一格仍有中文——那是 C 系列（core 剩余 reason 键化）的债。
#[test]
fn a_read_only_save_is_drawn_as_the_old_chinese_sentence_not_a_machine_string() {
    use unlucky_core::setting::error::SettingError;
    use unlucky_presenter::dto::settings_reason;

    let error = SettingError::ReadOnly {
        path: "/tmp/launcher.json".into(),
    };
    let reason = settings_reason(
        SETTING_WRITE_FAILED_CODE,
        vec![("key", "ai.model".to_string()), ("error", error.machine())],
    );
    let pairs: Vec<(&str, &str)> = reason
        .args
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let key = keys::of(SETTING_WRITE_FAILED_CODE).expect("接线表落点");
    let zh = Catalog::of(Lang::ZhCn).render(key, &pairs);
    assert_eq!(
        zh, "设置 ai.model 失败：文件只读，拒绝保存: /tmp/launcher.json",
        "ReadOnly 必须退回旧中文句，不是机器串"
    );
    assert!(
        !zh.contains("setting.error.read_only"),
        "机器串不许上屏：{zh}"
    );
}
