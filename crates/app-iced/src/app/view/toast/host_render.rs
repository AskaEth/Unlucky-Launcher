//! M679：启动受理 / 复核 与 打开 / 运行目录的**中文逐字渲染** + 端到端判据。
//!
//! ## 为什么需要这一条
//!
//! presenter 侧只能断言 `Toast` / `Reason` 的 `key` + `args`（那个 crate 不依赖 i18n）；「中文句子
//! 是否逐字等于改前 `target.rs` / `live.rs` / `opener.rs` / `game/run_dir.rs` 里那一句」必须在这里
//! 验：把码经 [`super::super::keys::of`] 接进目录，用 `Catalog::of(Lang::ZhCn).render` 渲染，再与
//! 改前的原句逐字比较。
//!
//! ## 判据
//!
//! 1. 夹具码集合 == [`HOST_REASON_CODES`]（新增码没给逐字夹具 ⇒ 红）；
//! 2. 每条码的中文渲染 == 原句；
//! 3. 英文渲染里没有 CJK、也没有残留占位符；
//! 4. 同一个 `Reason` 经 `render_reason`（页内红字）与经 Toast（`wording_of`）逐字相同。

use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::{
    Reason, HOST_REASON_CODES, LAUNCH_AMBIGUOUS_NAME_CODE, LAUNCH_INSTANCE_GONE_CODE,
    LAUNCH_NOT_IN_SNAPSHOT_CODE, LAUNCH_PROFILES_UNREADABLE_CODE, LAUNCH_ROOT_GONE_CODE,
    LAUNCH_SNAPSHOT_SCANNING_CODE, LAUNCH_VERSION_CHANGED_CODE, LAUNCH_VERSION_UNAVAILABLE_CODE,
    OPEN_DIR_LAUNCH_FAILED_CODE, OPEN_DIR_MISSING_CODE, OPEN_DIR_NOT_A_DIRECTORY_CODE,
    OPEN_URL_INVALID_CODE, OPEN_URL_LAUNCH_FAILED_CODE, RUN_DIR_CONFIG_READ_FAILED_CODE,
    RUN_DIR_DERIVE_FAILED_CODE,
};
use unlucky_presenter::toast::{Toast, ToastKind};

use super::super::{keys, render_reason, wording_of};
use super::args_guard::{FIXTURES, USER_DATA_ARGS};
use super::args_guard_m690::M690_FIXTURES;

/// 改前的原句（占位符代入后的原文）+ 渲染参数。
///
/// ⚠️ 六条受理句里，presenter 原实现用 markdown 反引号包住实例名 / 版本（`` `{name}` ``）。
/// 目录约定「用户可见串不许带反引号」（`catalog/tests.rs::no_user_visible_string_carries_markdown_backticks`，
/// 渲染层没有内联代码通道，反引号会原样上屏），所以这里只去掉那对反引号，其余逐字相同。
type Case = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static str,
);

const CASES: &[Case] = &[
    (
        LAUNCH_SNAPSHOT_SCANNING_CODE,
        &[],
        "实例列表还在扫描中，稍等一下再点（正在扫描实例…）",
    ),
    (
        LAUNCH_NOT_IN_SNAPSHOT_CODE,
        &[("name", "我的世界")],
        "实例列表里没有 我的世界（可能刚在别处被改过）",
    ),
    (
        LAUNCH_AMBIGUOUS_NAME_CODE,
        &[("count", "2"), ("name", "我的世界")],
        "有 2 个实例都叫 我的世界，不能替你猜——请从列表里点那一条",
    ),
    (
        LAUNCH_PROFILES_UNREADABLE_CODE,
        &[("error", "the profile list is not valid JSON")],
        "读实例清单失败：the profile list is not valid JSON",
    ),
    (
        LAUNCH_INSTANCE_GONE_CODE,
        &[("name", "我的世界")],
        "实例 我的世界 已不在实例清单里（可能刚在别处被删掉），列表已过期",
    ),
    (
        LAUNCH_VERSION_CHANGED_CODE,
        &[
            ("name", "我的世界"),
            ("version", "1.21"),
            ("listed", "1.20.1"),
        ],
        "实例 我的世界 绑的版本已被改成 1.21（列表里还是 1.20.1），列表已过期",
    ),
    (
        LAUNCH_VERSION_UNAVAILABLE_CODE,
        &[
            ("name", "我的世界"),
            ("version", "1.20.1"),
            (
                "error",
                "The system cannot find the file specified. (os error 2)",
            ),
        ],
        "实例 我的世界 的版本 1.20.1 已不可用（The system cannot find the file specified. (os error 2)），列表已过期",
    ),
    (
        LAUNCH_ROOT_GONE_CODE,
        &[("name", "我的世界")],
        "实例 我的世界 所属的游戏目录已不在（被移走 / 改名 / 盘没挂上），列表已过期",
    ),
    // ── 打开 / 运行目录
    (
        OPEN_URL_INVALID_CODE,
        &[("url", "javascript:alert(1)")],
        "不是可打开的网址：javascript:alert(1)",
    ),
    (
        OPEN_URL_LAUNCH_FAILED_CODE,
        &[
            ("program", "rundll32"),
            ("error", "permission denied (os error 5)"),
        ],
        "拉起浏览器失败（rundll32）：permission denied (os error 5)",
    ),
    (
        RUN_DIR_CONFIG_READ_FAILED_CODE,
        &[("error", "permission denied (os error 5)")],
        "读实例设置失败：permission denied (os error 5)",
    ),
    (
        RUN_DIR_DERIVE_FAILED_CODE,
        &[("error", "the isolation mode is not usable")],
        "派生运行目录失败：the isolation mode is not usable",
    ),
    // ── M690：打开目录（core `OpenError`；与存档页共用同一批码）
    (
        OPEN_DIR_MISSING_CODE,
        &[
            ("path", "D:/ULL/saves"),
            (
                "error",
                "The system cannot find the file specified. (os error 2)",
            ),
        ],
        "找不到目录（D:/ULL/saves）：The system cannot find the file specified. (os error 2)",
    ),
    (
        OPEN_DIR_NOT_A_DIRECTORY_CODE,
        &[("path", "D:/ULL/saves.zip")],
        "不是目录（D:/ULL/saves.zip）",
    ),
    (
        OPEN_DIR_LAUNCH_FAILED_CODE,
        &[
            ("program", "explorer"),
            ("error", "permission denied (os error 5)"),
        ],
        "拉起失败（explorer）：permission denied (os error 5)",
    ),
];

fn has_cjk(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF))
}

/// 夹具值 → `Reason`（`prose` 落码本身，与生产者同一口径）。
fn reason_of(code: &'static str, args: &'static [(&'static str, &'static str)]) -> Reason {
    Reason::keyed(
        code,
        code,
        args.iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect(),
    )
}

#[test]
fn every_host_reason_code_renders_the_original_chinese_sentence() {
    let mut covered: Vec<&str> = CASES.iter().map(|(code, _, _)| *code).collect();
    let mut expected: Vec<&str> = HOST_REASON_CODES.to_vec();
    covered.sort_unstable();
    expected.sort_unstable();
    assert_eq!(
        covered, expected,
        "逐字夹具必须覆盖 `dto::HOST_REASON_CODES`（新增码先给原句，再谈接线）"
    );

    for (code, args, old_sentence) in CASES {
        let key = keys::of(code)
            .unwrap_or_else(|| panic!("{code} 在接线表里没有落点 ⇒ 英文/中文都只会画出码本身"));
        let rendered = Catalog::of(Lang::ZhCn).render(key, args);
        assert_eq!(
            &rendered, old_sentence,
            "{code} 的中文渲染必须逐字等于改前 target.rs / live.rs / opener.rs / game/run_dir.rs 的原句"
        );
    }
}

#[test]
fn every_host_reason_code_renders_english_without_leftover_placeholders() {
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
    let mut fixtures: Vec<&str> = FIXTURES
        .iter()
        .chain(M690_FIXTURES.iter())
        .map(|(code, _)| *code)
        .filter(|code| HOST_REASON_CODES.contains(code))
        .collect();
    cases.sort_unstable();
    fixtures.sort_unstable();
    assert_eq!(
        cases, fixtures,
        "逐字用例与 args 守卫必须覆盖同一批 host 码（两处都改，别只改一处）"
    );
}

/// **端到端**：拒绝受理上屏的是目录里的中文句，不是稳定码本身。
///
/// presenter 侧的 `target_tests` 钉住「Toast 带 key + 参数」；这里钉住「画出来的那句不是码」——
/// 两处合起来就是 M679 过渡态的关门判据。
#[test]
fn a_refusal_is_drawn_as_chinese_not_the_stable_code() {
    let args = vec![("name".to_string(), "我的世界".to_string())];
    let toast = Toast::keyed(ToastKind::Error, LAUNCH_INSTANCE_GONE_CODE, args);
    let chinese = wording_of(Catalog::of(Lang::ZhCn), &toast);
    assert_eq!(
        chinese, "实例 我的世界 已不在实例清单里（可能刚在别处被删掉），列表已过期",
        "拒绝必须画出目录里的中文句"
    );
    assert!(
        !chinese.contains(LAUNCH_INSTANCE_GONE_CODE),
        "稳定码不许上屏（那是兜底 text，不是文案）：{chinese}"
    );
}

/// **同一份 `Reason` 两条渲染路逐字相同**：页内红字（`render_reason`）与 Toast（`wording_of`）。
///
/// 防的是「页面自己查一遍表 / 自己拼 prose」——两条路漂了，同一条失败会在两处说不同的话。
#[test]
fn the_page_and_the_toast_render_the_same_reason_identically() {
    for (code, args, _) in CASES {
        let reason = reason_of(code, args);
        let toast = Toast {
            key: reason.code.clone(),
            text: reason.prose.clone(),
            args: reason.args.clone(),
            ..Toast::keyed(ToastKind::Error, code, reason.args.clone())
        };
        for lang in [Lang::ZhCn, Lang::En] {
            let catalog = Catalog::of(lang);
            assert_eq!(
                render_reason(catalog, &reason),
                wording_of(catalog, &toast),
                "{code} 在 {lang:?} 下：页内红字与 Toast 渲染不一致"
            );
        }
    }
}
