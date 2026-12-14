//! K7：Java / Termux 失败码的**逐条中/英渲染**判据。
//!
//! `args_guard` 只验「参数语言中立 + 占位符填全」；两条同形模板（例如 `JavaFailureNetwork`
//! 与 `JavaFailureMetadata`，都无占位符、都是英文）被接线表对调时，那把守卫全绿。这里逐条钉
//! 一句**可区分**的中/英关键片段，把「码指错 Key」变成必红。
//!
//! 覆盖 presenter 的 `JAVA_ERROR_CODES`（6 类）+ `JAVA_ATTEMPT_CODES`（4 结局），走生产渲染
//! 路径 [`super::super::render_reason`]（不是直接 `Catalog::render`），所以接线表与 `Reason`
//! 的画法契约都在射程内。
//!
//! 抓不住：用户数据参数的真实内容（夹具是语言中立样本）；译文翻得好不好（这里只钉关键片段）。

use unlucky_core::game::java::{JavaError, JavaErrorKind, JdkVendor};
use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::{java_failure_reason, Reason, JAVA_ATTEMPT_CODES, JAVA_ERROR_CODES};

use super::super::render_reason;
use super::args_guard_extra::JAVA_FIXTURES;

/// `(码, 中文关键片段, 英文关键片段)`。
type Case = (&'static str, &'static str, &'static str);

const CASES: &[Case] = &[
    // ── JavaErrorKind（6）
    ("java_network", "没有镜像应答", "no mirror answered"),
    ("java_metadata", "没有匹配的发行版", "no matching release"),
    ("java_integrity", "校验不通过", "checksum"),
    ("java_io", "文件操作失败", "file operation failed"),
    (
        "java_unsupported",
        "没有可用的 JDK 构建",
        "has no JDK build",
    ),
    ("java_probe", "跑不起来或版本不符", "could not start"),
    // ── AttemptOutcome（4）
    ("java_attempt_hit", "可用的归档", "usable archive"),
    (
        "java_attempt_unsupported",
        "没有 Java 8",
        "does not ship Java 8",
    ),
    ("java_attempt_skipped", "主动跳过", "on purpose"),
    ("java_attempt_failed", "试过但失败了", "tried and failed"),
];

/// 码对应的 args 夹具（与 `args_guard` 同一份数据）。
fn args_for(code: &str) -> &'static [(&'static str, &'static str)] {
    JAVA_FIXTURES
        .iter()
        .find(|(name, _)| *name == code)
        .map(|(_, args)| *args)
        .unwrap_or_else(|| panic!("没有 {code} 的 args 夹具"))
}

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
fn every_java_failure_code_renders_a_distinct_bilingual_sentence() {
    // 覆盖面：6 类 + 4 结局，正好等于 presenter 的两张码表。
    let mut expected: Vec<&str> = JAVA_ERROR_CODES
        .iter()
        .chain(JAVA_ATTEMPT_CODES)
        .copied()
        .collect();
    let mut actual: Vec<&str> = CASES.iter().map(|(code, _, _)| *code).collect();
    expected.sort_unstable();
    actual.sort_unstable();
    assert_eq!(
        actual, expected,
        "CASES 必须逐码覆盖 `JAVA_ERROR_CODES` ∪ `JAVA_ATTEMPT_CODES`"
    );

    for (code, zh_fragment, en_fragment) in CASES {
        let args = args_for(code);
        let zh = render_reason(Catalog::of(Lang::ZhCn), &reason(code, args));
        let en = render_reason(Catalog::of(Lang::En), &reason(code, args));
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

/// §2-5：`termux_archive_error`（core 的 `source.rs`）构造出的错误走生产渲染路径时，
/// 中文 / 英文各是今天目录里的那一句，且不泄漏占位符。
///
/// 抓得住：`java_unsupported` 的接线被挪走、模板改成别的句子、或模板里加了没人填的占位符。
/// 抓不住：core 里那句旧散文本身改字（这里按今天的构造形状复刻它；改 core 的文案不会红）。
#[test]
fn the_termux_archive_error_renders_todays_bilingual_sentence() {
    let old_sentence = "Termux 的 JDK 由系统包管理器安装，不走归档下载链";
    let error = JavaError::new(JavaErrorKind::Unsupported, old_sentence)
        .with_hint("在 Termux 里用 `ull java install <major>`（默认走 termux 源）")
        .with_arg("vendor", JdkVendor::Termux.id());
    let reason = java_failure_reason(&error);

    assert_eq!(reason.code.as_deref(), Some("java_unsupported"));
    assert_eq!(reason.prose, old_sentence, "旧句只留作 prose 兜底");
    assert_eq!(
        reason.args,
        vec![("vendor".to_string(), "termux".to_string())]
    );

    let zh = render_reason(Catalog::of(Lang::ZhCn), &reason);
    let en = render_reason(Catalog::of(Lang::En), &reason);
    assert_eq!(zh, "这个平台或 Java 版本没有可用的 JDK 构建");
    assert_eq!(en, "This platform or Java version has no JDK build");
    for (side, text) in [("zh-CN", &zh), ("en", &en)] {
        assert!(!text.contains('{'), "{side} 有占位符没填：{text}");
        assert!(
            !text.contains(old_sentence),
            "{side} 不该画出 core 的旧句：{text}"
        );
    }
}
