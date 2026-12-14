//! M690：启动参数校验 / 存档失败的**中文逐字渲染** + 「失败 Toast 画中文、不画码」端到端。
//!
//! ## 为什么需要这一条
//!
//! presenter 只断言 `Reason` 的 `code` + `args`（那个 crate 不依赖 i18n）。「码接进目录之后画出来的
//! 那句中文对不对」必须在这里验：码经 [`keys::of`] 接进目录，`Catalog::of(Lang::ZhCn).render`
//! 渲染，再与夹具句子逐字比较。
//!
//! ## 判据
//!
//! 1. 逐字夹具的码集合 == [`LAUNCH_ARGS_REASON_CODES`] ∪ [`SAVES_REASON_CODES`]（新增码没给原句 ⇒ 红）；
//! 2. 每条码的中文渲染 == 夹具句子；英文渲染没有 CJK、没有残留占位符；
//! 3. 同一个 `Reason` 经 `render_reason`（页内红字）与经 Toast（`wording_of`）逐字相同；
//! 4. **端到端**：`LaunchOverrides` 真的拒一条坏内存 → `Reason` → Toast 画出来是中文句，
//!    既不是稳定码，也不是 core 的 `Display` 之外的别的东西。
//!
//! ## 逐字比较的对象
//!
//! 启动参数三句的逐字对象是 **core 改前的 `Display`**（模板里只是把变量换成占位符）。唯一偏离：
//! `内存不是整数` / `未知图形后端` 两句去掉了反引号（目录禁止 markdown 反引号，与 M681 同一口径）；
//! core 的 `Display` 仍带反引号。存档两句是 presenter 改前拼的 `path：detail`。`prose` 仍是旧整句。

use unlucky_core::game::launch_overrides::{LaunchOverrides, LaunchOverridesPatch};
use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::{
    saves_reason, Reason, LAUNCH_ARGS_BACKEND_UNKNOWN_CODE, LAUNCH_ARGS_CONFIG_WRITE_FAILED_CODE,
    LAUNCH_ARGS_INSTANCE_FAILED_CODE, LAUNCH_ARGS_MEMORY_NOT_INTEGER_CODE,
    LAUNCH_ARGS_MEMORY_OUT_OF_RANGE_CODE, LAUNCH_ARGS_REASON_CODES, SAVES_FS_FAILURE_CODE,
    SAVES_INSTANCE_UNAVAILABLE_CODE, SAVES_REASON_CODES,
};
use unlucky_presenter::toast::{Toast, ToastKind};

use super::super::{keys, render_reason, wording_of};

type Case = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static str,
);

const CASES: &[Case] = &[
    (
        LAUNCH_ARGS_MEMORY_NOT_INTEGER_CODE,
        &[("text", "4g")],
        "内存需要是整数（MiB），收到 4g",
    ),
    (
        LAUNCH_ARGS_MEMORY_OUT_OF_RANGE_CODE,
        &[("min", "256"), ("max", "65536"), ("value", "999999")],
        "内存超出范围（256~65536 MiB），收到 999999",
    ),
    (
        LAUNCH_ARGS_BACKEND_UNKNOWN_CODE,
        &[("text", "metal"), ("options", "default / opengl / vulkan")],
        "无法识别的图形后端 metal（只接受 default / opengl / vulkan）",
    ),
    (
        LAUNCH_ARGS_CONFIG_WRITE_FAILED_CODE,
        &[("error", "disk full (os error 112)")],
        "写实例设置失败：disk full (os error 112)",
    ),
    (
        LAUNCH_ARGS_INSTANCE_FAILED_CODE,
        &[("error", "the profile list is not valid JSON")],
        "准备实例失败：the profile list is not valid JSON",
    ),
    (
        SAVES_INSTANCE_UNAVAILABLE_CODE,
        &[("id", "gone")],
        "实例 gone 不在快照里（可能刚被删除）",
    ),
    (
        SAVES_FS_FAILURE_CODE,
        &[
            ("path", "D:/ULL/saves"),
            ("reason", "permission denied (os error 5)"),
        ],
        "D:/ULL/saves：permission denied (os error 5)",
    ),
];

fn has_cjk(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF))
}

/// `Reason` → Toast，与生产 `toast_keyed_reason` 的转换逐字段相同（`text = prose`、`key = code`）。
fn toast_of(reason: &Reason) -> Toast {
    Toast {
        key: reason.code.clone(),
        text: reason.prose.clone(),
        args: reason.args.clone(),
        ..Toast::keyed(ToastKind::Error, "m690-test", Vec::new())
    }
}

#[test]
fn every_m690_reason_code_renders_the_zh_sentence_verbatim() {
    let mut covered: Vec<&str> = CASES.iter().map(|(code, _, _)| *code).collect();
    let mut expected: Vec<&str> = LAUNCH_ARGS_REASON_CODES
        .iter()
        .chain(SAVES_REASON_CODES)
        .copied()
        .collect();
    covered.sort_unstable();
    expected.sort_unstable();
    assert_eq!(
        covered, expected,
        "逐字夹具必须覆盖 `LAUNCH_ARGS_REASON_CODES` ∪ `SAVES_REASON_CODES`（新增码先给原句）"
    );

    for (code, args, sentence) in CASES {
        let key =
            keys::of(code).unwrap_or_else(|| panic!("{code} 在接线表里没有落点 ⇒ 只会画出码本身"));
        let rendered = Catalog::of(Lang::ZhCn).render(key, args);
        assert_eq!(&rendered, sentence, "{code} 的中文渲染必须逐字等于夹具句子");
    }
}

#[test]
fn every_m690_reason_code_renders_english_without_leftover_placeholders() {
    for (code, args, _) in CASES {
        let key = keys::of(code).expect("接线表落点");
        let rendered = Catalog::of(Lang::En).render(key, args);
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

/// **端到端**：core 真的拒一条坏内存 → `Reason` → Toast 画中文，不是稳定码。
#[test]
fn a_launch_args_validation_toast_is_drawn_as_chinese_not_the_code() {
    let error = LaunchOverrides::default()
        .patched(&LaunchOverridesPatch {
            memory_mb: Some("4g".to_string()),
            ..LaunchOverridesPatch::default()
        })
        .expect_err("非整数内存必须被拒");
    let reason = Reason::from(&error);
    assert_eq!(
        reason.code.as_deref(),
        Some(LAUNCH_ARGS_MEMORY_NOT_INTEGER_CODE)
    );
    assert!(
        reason
            .args
            .iter()
            .all(|(name, value)| !has_cjk(name) && !has_cjk(value)),
        "参数位不许带中文：{:?}",
        reason.args
    );

    let toast = toast_of(&reason);
    let chinese = wording_of(Catalog::of(Lang::ZhCn), &toast);
    assert_eq!(chinese, "内存需要是整数（MiB），收到 4g");
    assert!(
        !chinese.contains(LAUNCH_ARGS_MEMORY_NOT_INTEGER_CODE),
        "稳定码不许上屏：{chinese}"
    );
}

/// 存档失败：页内红字（`render_reason`）与 Toast（`wording_of`）逐字相同。
#[test]
fn saves_page_text_and_toast_render_the_same_reason_identically() {
    let reason = saves_reason(
        SAVES_FS_FAILURE_CODE,
        "D:/ULL/saves: permission denied (os error 5)",
        vec![
            ("path", "D:/ULL/saves".to_string()),
            ("reason", "permission denied (os error 5)".to_string()),
        ],
    );
    let toast = toast_of(&reason);
    for lang in [Lang::ZhCn, Lang::En] {
        let catalog = Catalog::of(lang);
        let page = render_reason(catalog, &reason);
        assert_eq!(
            page,
            wording_of(catalog, &toast),
            "{lang:?}：页内红字与 Toast 渲染不一致"
        );
        assert!(!page.contains("{"), "{lang:?}：残留占位符：{page}");
    }
    assert_eq!(
        render_reason(Catalog::of(Lang::ZhCn), &reason),
        "D:/ULL/saves：permission denied (os error 5)"
    );
}
