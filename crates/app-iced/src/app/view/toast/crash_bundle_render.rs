//! M712：诊断包导出失败的四条路径句 + 缺参码的**逐条渲染**判据。
//!
//! `args_guard` 只验「诊断参数语言中立 + 占位符填全」；两条同形模板（例如 `bundle.dir` 与
//! `bundle.pack`，都是「Could not create … {path}: {reason}」）被接线表对调时，那把守卫全绿。
//! 这里逐条钉一句可区分的中 / 英关键片段，把「码指错 Key」变成必红。
//!
//! 走生产渲染路径 [`super::super::render_reason`]（不是直接 `Catalog::render`），所以接线表
//! 也在射程内。抓不住：用户数据参数的真实内容（夹具是 ASCII 样本）；译文翻得好不好。

use unlucky_core::launch::crash_bundle::BundleError;
use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::Reason;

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
        BundleError::CODE_DIR,
        "无法创建目录 C:/logs",
        "Could not create the folder C:/logs",
        &[
            ("path", "C:/logs"),
            ("reason", "permission denied (os error 5)"),
        ],
    ),
    (
        BundleError::CODE_PACK,
        "无法创建诊断包 C:/logs/crash.zip",
        "Could not create the bundle C:/logs/crash.zip",
        &[
            ("path", "C:/logs/crash.zip"),
            ("reason", "permission denied (os error 5)"),
        ],
    ),
    (
        BundleError::CODE_FINALIZE,
        "诊断包收尾失败",
        "Could not finish the bundle",
        &[("reason", "invalid Zip archive: bad")],
    ),
    (
        BundleError::CODE_ENTRY,
        "无法写入 game/latest.log",
        "Could not write game/latest.log",
        &[
            ("entry", "game/latest.log"),
            ("reason", "disk full (os error 112)"),
        ],
    ),
    (
        BundleError::CODE_PATH_MISSING,
        "导出路径为空或不可用",
        "export path is empty or unusable",
        &[],
    ),
    (
        BundleError::CODE_ENTRY_MISSING,
        "诊断包条目名为空或不可用",
        "bundle entry name is empty or unusable",
        &[("reason", "permission denied (os error 5)")],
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
fn every_bundle_code_renders_a_distinct_bilingual_sentence() {
    let mut expected: Vec<&str> = BundleError::ALL_CODES.to_vec();
    let mut actual: Vec<&str> = CASES.iter().map(|(code, _, _, _)| *code).collect();
    expected.sort_unstable();
    actual.sort_unstable();
    assert_eq!(
        actual, expected,
        "CASES 必须逐码覆盖 `BundleError::ALL_CODES`"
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

/// M712：空路径从 **core 的 `effective_code()` + `args()`** 一路走到渲染，`{path}` 不许漏出来。
///
/// 变异：把 `BundleError::effective_code()` 改回 `code()` ⇒ 渲染结果留着 `{path}`，本用例红。
#[test]
fn an_empty_bundle_path_never_renders_a_placeholder() {
    let error = BundleError::Dir {
        path: std::path::PathBuf::from("\u{200b}"),
        source: std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied"),
    };
    assert_eq!(error.effective_code(), BundleError::CODE_PATH_MISSING);
    let keyed = reason(error.effective_code(), &[("reason", "permission denied")]);
    for lang in [Lang::ZhCn, Lang::En] {
        let rendered = render_reason(Catalog::of(lang), &keyed);
        assert!(
            !rendered.contains('{'),
            "{lang:?} 空路径渲染漏了占位符：{rendered}"
        );
    }
}
