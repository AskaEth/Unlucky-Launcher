//! M712：整合包导入告警 / 注记的**逐条渲染**判据（含新的缺参码）。
//!
//! `args_guard` 只验「诊断参数语言中立 + 占位符填全」；两条同形模板（例如 `baseline_unreadable`
//! 与 `instance_bound` 在英文里都以「The …」起句）被接线表对调时，那把守卫全绿。这里逐条钉一句
//! 可区分的中 / 英关键片段，把「码指错 Key」变成必红。
//!
//! 走生产渲染路径 [`super::super::render_reason`]（不是直接 `Catalog::render`），所以
//! `keys/pack_import.rs` 的接线表也在射程内。抓不住：用户数据参数的真实内容（夹具是 ASCII
//! 样本）；译文翻得好不好。

use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::{
    Reason, IMPORT_BASELINE_PACK_MISMATCH_CODE, IMPORT_BASELINE_UNREADABLE_CODE,
    IMPORT_INSTANCE_BINDING_FAILED_CODE, IMPORT_INSTANCE_BOUND_CODE, IMPORT_ISSUE_REASON_CODES,
    IMPORT_PATH_MISSING_CODE,
};

use super::super::render_reason;

/// `(码, 中文关键片段, 英文关键片段, args)`。
type Case = (
    &'static str,
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

const CASES: &[Case] = &[
    (
        IMPORT_BASELINE_UNREADABLE_CODE,
        "整合包基线读不出来",
        "pack baseline at",
        &[("path", "C:/ULL/instances/Better MC/.ull/pack-baseline.json")],
    ),
    (
        IMPORT_PATH_MISSING_CODE,
        "整合包基线路径为空或不可用",
        "pack baseline path is empty or unusable",
        &[],
    ),
    (
        IMPORT_BASELINE_PACK_MISMATCH_CODE,
        "整合包基线属于另一个整合包",
        "belongs to a different pack",
        &[],
    ),
    (
        IMPORT_INSTANCE_BOUND_CODE,
        "实例的运行目录已指向",
        "now points at",
        &[("target", "C:/ULL/instances/Better MC")],
    ),
    (
        IMPORT_INSTANCE_BINDING_FAILED_CODE,
        "没能把运行目录指到",
        "could not be pointed at",
        &[("target", "C:/ULL/instances/Better MC")],
    ),
];

fn reason(code: &'static str, args: &[(&'static str, &'static str)]) -> Reason {
    Reason::keyed(
        code,
        code,
        args.iter()
            .map(|(name, value)| ((*name).to_string(), (*value).to_string()))
            .collect(),
    )
}

fn has_cjk(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF))
}

#[test]
fn every_import_issue_code_renders_a_distinct_bilingual_sentence() {
    let mut expected: Vec<&str> = IMPORT_ISSUE_REASON_CODES.to_vec();
    let mut actual: Vec<&str> = CASES.iter().map(|(code, _, _, _)| *code).collect();
    expected.sort_unstable();
    actual.sort_unstable();
    assert_eq!(
        actual, expected,
        "CASES 必须逐码覆盖 `IMPORT_ISSUE_REASON_CODES`（含 M712 的缺参码）"
    );

    for (code, zh_fragment, en_fragment, args) in CASES {
        let keyed = reason(code, args);
        let zh = render_reason(Catalog::of(Lang::ZhCn), &keyed);
        let en = render_reason(Catalog::of(Lang::En), &keyed);
        assert!(
            zh.contains(zh_fragment),
            "{code} 中文缺少 {zh_fragment:?}：{zh}"
        );
        assert!(
            en.contains(en_fragment),
            "{code} 英文缺少 {en_fragment:?}：{en}"
        );
        for (side, text) in [("zh-CN", &zh), ("en", &en)] {
            assert!(
                !text.contains(code),
                "{code} 的码不该上屏（{side}）：{text}"
            );
            assert!(!text.contains('{'), "{code} 有占位符没填（{side}）：{text}");
        }
        assert!(!has_cjk(&en), "{code} 英文渲染含 CJK：{en}");
    }
}

/// M712：空路径从 **core 的告警码助手**（`clean_path_arg` / `effective_issue_code`）一路走到渲染，
/// `{path}` 不许漏出来。
///
/// 变异：把 `effective_issue_code` 的缺参分支删掉 ⇒ 渲染结果留着 `{path}`，本用例红。
#[test]
fn an_empty_baseline_path_never_renders_a_placeholder() {
    use unlucky_core::addon::import::keys;

    let cleaned = keys::clean_path_arg("\u{200b}");
    assert!(cleaned.is_none());
    let code = keys::effective_issue_code(keys::NOTE_BASELINE_UNREADABLE, cleaned.as_deref());
    assert_eq!(code, keys::PATH_MISSING);
    let keyed = reason(code, &[]);
    for lang in [Lang::ZhCn, Lang::En] {
        let rendered = render_reason(Catalog::of(lang), &keyed);
        assert!(
            !rendered.contains('{'),
            "{lang:?} 空路径渲染漏了占位符：{rendered}"
        );
    }
}
