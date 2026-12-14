//! K8：安装错误（6 码）与 installer 处理器错误（6 码）的**逐条中/英渲染**判据。
//!
//! `args_guard` 只验「参数语言中立 + 占位符填全」；同形模板被接线表对调时那把守卫全绿。这里
//! 逐条钉一句**可区分**的中/英关键片段，把「码指错 Key」变成必红。走生产渲染路径
//! [`super::super::render_reason`]，所以接线表与 `Reason` 的画法契约都在射程内。
//!
//! 抓不住：用户数据参数的真实内容（夹具是语言中立样本）；译文翻得好不好（这里只钉关键片段）。

use unlucky_i18n::Lang;
use unlucky_presenter::dto::{
    install_reason, Reason, INSTALL_FAILURE_CANCELLED_CODE, INSTALL_FAILURE_CODES,
    INSTALL_FAILURE_INTEGRITY_CODE, INSTALL_FAILURE_IO_CODE, INSTALL_FAILURE_METADATA_CODE,
    INSTALL_FAILURE_NETWORK_CODE, INSTALL_FAILURE_VERSION_NOT_FOUND_CODE, INSTALL_INCOMPLETE_CODE,
    INSTALL_VERSION_MISSING_CODE, PROCESSOR_FAILURE_CODES, PROCESSOR_FAILURE_FAILED_CODE,
    PROCESSOR_FAILURE_IO_CODE, PROCESSOR_FAILURE_JAVA_CODE, PROCESSOR_FAILURE_LIBRARY_CODE,
    PROCESSOR_FAILURE_OUTPUT_CODE, PROCESSOR_FAILURE_PLAN_CODE,
};

use super::super::render_reason;
use super::args_guard_extra::INSTALL_FAILURE_FIXTURES;

type Case = (&'static str, &'static str, &'static str);

const CASES: &[Case] = &[
    (
        INSTALL_FAILURE_VERSION_NOT_FOUND_CODE,
        "不在版本清单里",
        "not in the version list",
    ),
    (
        INSTALL_VERSION_MISSING_CODE,
        "版本 id 为空或不可用",
        "version id is empty or unusable",
    ),
    (
        INSTALL_FAILURE_NETWORK_CODE,
        "网络请求失败",
        "network request failed",
    ),
    (
        INSTALL_FAILURE_INTEGRITY_CODE,
        "校验值不符",
        "did not match its checksum",
    ),
    (
        INSTALL_FAILURE_IO_CODE,
        "安装文件读写失败",
        "Reading or writing installation files failed",
    ),
    (
        INSTALL_FAILURE_METADATA_CODE,
        "版本元数据读不出来",
        "version metadata could not be read",
    ),
    (INSTALL_FAILURE_CANCELLED_CODE, "已取消", "Cancelled"),
    (
        PROCESSOR_FAILURE_PLAN_CODE,
        "形状不对",
        "installer profile has a problem",
    ),
    (
        PROCESSOR_FAILURE_JAVA_CODE,
        "找不到可用的 Java",
        "No usable Java runtime",
    ),
    (
        PROCESSOR_FAILURE_LIBRARY_CODE,
        "依赖库不在盘上",
        "dependency is missing from disk",
    ),
    (
        PROCESSOR_FAILURE_FAILED_CODE,
        "处理器执行失败",
        "processor failed (exit code",
    ),
    (
        PROCESSOR_FAILURE_OUTPUT_CODE,
        "产物没落盘",
        "output is missing",
    ),
    (
        PROCESSOR_FAILURE_IO_CODE,
        "读写 installer 文件失败",
        "Reading or writing installer files failed",
    ),
];

fn args_for(code: &str) -> &'static [(&'static str, &'static str)] {
    INSTALL_FAILURE_FIXTURES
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
fn every_install_failure_code_renders_a_distinct_bilingual_sentence() {
    let mut expected: Vec<&str> = INSTALL_FAILURE_CODES
        .iter()
        .chain(PROCESSOR_FAILURE_CODES)
        .copied()
        .collect();
    let mut actual: Vec<&str> = CASES.iter().map(|(code, _, _)| *code).collect();
    expected.sort_unstable();
    actual.sort_unstable();
    assert_eq!(
        actual, expected,
        "CASES 必须逐码覆盖 `INSTALL_FAILURE_CODES` ∪ `PROCESSOR_FAILURE_CODES`"
    );

    for (code, zh_fragment, en_fragment) in CASES {
        let args = args_for(code);
        let zh = render_reason(Lang::ZhCn.catalog(), &reason(code, args));
        let en = render_reason(Lang::En.catalog(), &reason(code, args));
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

/// core 的中文原话（`Display` / stderr 尾部）只留在 `prose`，不许被模板拼上屏。
#[test]
fn core_prose_and_details_never_reach_the_screen() {
    let incomplete = install_reason(
        INSTALL_INCOMPLETE_CODE,
        vec![
            ("failed", "1".to_string()),
            ("total", "2".to_string()),
            ("details", "a.jar: network".to_string()),
        ],
    );
    let zh = render_reason(Lang::ZhCn.catalog(), &incomplete);
    assert!(!zh.contains("连接超时"), "core 明细不许上屏：{zh}");

    let failed = Reason::keyed(
        PROCESSOR_FAILURE_FAILED_CODE,
        "processor x 执行失败（退出码 1）；stderr 尾部：boom",
        vec![("status".to_string(), "1".to_string())],
    );
    let zh = render_reason(Lang::ZhCn.catalog(), &failed);
    assert!(!zh.contains("stderr 尾部"), "stderr 尾部不许上屏：{zh}");
    assert!(zh.contains("退出码 1"), "中性 status 要填进模板：{zh}");
}

/// M714：CJK / 空版本 id 从 core 的 `effective_code()` + `args()` 走到渲染，`{version}` 不漏。
///
/// 变异：删接线表里的新码行 ⇒ 渲染退回 `prose`，中文片段断言红。
#[test]
fn a_non_neutral_version_renders_the_missing_code_not_a_placeholder() {
    use unlucky_core::game::install::InstallError;

    for id in ["版本一", ""] {
        let error = InstallError::version_not_found(id);
        let reason = Reason::keyed(
            error.effective_code(),
            error.to_string(),
            error
                .args()
                .into_iter()
                .map(|(name, value)| (name.to_string(), value))
                .collect(),
        );
        let zh = render_reason(Lang::ZhCn.catalog(), &reason);
        assert!(
            zh.contains("版本 id 为空或不可用"),
            "{id:?} 没走到缺参模板：{zh}"
        );
        assert!(!zh.contains('{'), "{id:?} 漏了占位符：{zh}");
        assert_eq!(error.code(), "install_version_not_found", "语义码不动");
    }
}
