//! M686：版本清单 / 加载器版本失败的**中文逐字渲染** + 「失败 Toast 画中文、不画码」端到端。
//!
//! ## 为什么需要这一条
//!
//! presenter 侧只断言 `Reason` 的 `code` + `args`（那个 crate 不依赖 i18n）；「码接进目录之后画出来
//! 的那句中文对不对」必须在这里验：码经 [`keys::of`] 接进目录，`Catalog::of(Lang::ZhCn).render`
//! 渲染，再与 [`CASES`] 里的句子逐字比较。
//!
//! ## 判据
//!
//! 1. 逐字夹具的码集合 == [`VERSIONS_REASON_CODES`]（新增码没给原句 ⇒ 红）；
//! 2. 每条码的中文渲染 == 夹具句子；英文渲染没有 CJK、没有残留占位符；
//! 3. 同一个 `Reason` 经 `render_reason`（页内红字）与经 Toast（`wording_of`）逐字相同；
//! 4. **端到端**：一条清单失败 Toast 的 `text` 是码本身，但画出来是中文句——不是码。
//!
//! ## 「旧句 → 新句」为什么不逐字
//!
//! 改前这两条 Toast 的 `{reason}` 装的是 core 的中文整句（`拉取版本清单失败：{error}`，模板外面还
//! 再拼一次前缀 ⇒ 双前缀）。类别化之后句子**变短**是预期：core 的原话仍在 `prose` 里，认不出码时
//! 画它。逐字比较的对象是**新模板**，不是改前的双前缀句（后者本来就是个 bug）。

use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::{
    versions_reason, Reason, VERSIONS_REASON_CODES, VERSION_LIST_CONTENT_CODE,
    VERSION_LIST_IO_CODE, VERSION_LIST_NETWORK_CODE,
};
use unlucky_presenter::dto::{
    LOADER_VERSIONS_CONTENT_CODE, LOADER_VERSIONS_IO_CODE, LOADER_VERSIONS_NETWORK_CODE,
    LOADER_VERSIONS_NOT_FOUND_CODE, LOADER_VERSIONS_NO_GAME_VERSION_CODE,
    LOADER_VERSIONS_UNSUPPORTED_CODE,
};
use unlucky_presenter::toast::{Toast, ToastKind, VERSION_LIST_FAILED_CODE};

use super::super::{keys, render_reason, wording_of};

type Case = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static str,
);

const CASES: &[Case] = &[
    (
        VERSION_LIST_NETWORK_CODE,
        &[],
        "拉取版本清单失败：网络不可用",
    ),
    (
        VERSION_LIST_CONTENT_CODE,
        &[],
        "拉取版本清单失败：清单内容不可用",
    ),
    (
        VERSION_LIST_IO_CODE,
        &[],
        "拉取版本清单失败：本地缓存读写失败",
    ),
    (
        LOADER_VERSIONS_NETWORK_CODE,
        &[("kind", "Fabric")],
        "取不到 Fabric 的加载器版本：网络不可用",
    ),
    (
        LOADER_VERSIONS_CONTENT_CODE,
        &[("kind", "NeoForge")],
        "取不到 NeoForge 的加载器版本：加载器元数据不可用",
    ),
    (
        LOADER_VERSIONS_NOT_FOUND_CODE,
        &[("kind", "LiteLoader"), ("version", "1.21.9")],
        "取不到 LiteLoader 的加载器版本：没有适配 1.21.9 的版本",
    ),
    (
        LOADER_VERSIONS_IO_CODE,
        &[("kind", "Forge")],
        "取不到 Forge 的加载器版本：本地缓存读写失败",
    ),
    (
        LOADER_VERSIONS_UNSUPPORTED_CODE,
        &[("kind", "Quilt")],
        "取不到 Quilt 的加载器版本：这个加载器不支持该游戏版本",
    ),
    (
        LOADER_VERSIONS_NO_GAME_VERSION_CODE,
        &[],
        "没有选择原版版本",
    ),
];

fn has_cjk(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF))
}

/// 夹具值 → `Reason`（走**生产同一个** `versions_reason` 构造点；`prose` 落码本身，证明画出来的
/// 中文来自 key 而不是 prose）。
fn reason_of(code: &'static str, args: &'static [(&'static str, &'static str)]) -> Reason {
    versions_reason(
        code,
        code,
        args.iter()
            .map(|(name, value)| (*name, (*value).to_string()))
            .collect(),
    )
}

#[test]
fn every_versions_reason_code_renders_the_zh_sentence_verbatim() {
    let mut covered: Vec<&str> = CASES.iter().map(|(code, _, _)| *code).collect();
    let mut expected: Vec<&str> = VERSIONS_REASON_CODES.to_vec();
    covered.sort_unstable();
    expected.sort_unstable();
    assert_eq!(
        covered, expected,
        "逐字夹具必须覆盖 `dto::VERSIONS_REASON_CODES`（新增码先给原句，再谈接线）"
    );

    for (code, args, sentence) in CASES {
        let key =
            keys::of(code).unwrap_or_else(|| panic!("{code} 在接线表里没有落点 ⇒ 只会画出码本身"));
        let rendered = Catalog::of(Lang::ZhCn).render(key, args);
        assert_eq!(&rendered, sentence, "{code} 的中文渲染必须逐字等于夹具句子");
    }
}

#[test]
fn every_versions_reason_code_renders_english_without_leftover_placeholders() {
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

/// **端到端**：清单失败 Toast 的 `text` 是码本身，画出来必须是中文句（不是码）。
#[test]
fn a_manifest_failure_toast_is_drawn_as_chinese_not_the_code() {
    let toast = Toast::keyed(ToastKind::Warn, VERSION_LIST_NETWORK_CODE, Vec::new());
    let chinese = wording_of(Catalog::of(Lang::ZhCn), &toast);
    assert_eq!(chinese, "拉取版本清单失败：网络不可用");
    assert!(
        !chinese.contains(VERSION_LIST_NETWORK_CODE),
        "稳定码不许上屏（那是兜底 text，不是文案）：{chinese}"
    );

    let fallback = Toast::keyed(
        ToastKind::Warn,
        VERSION_LIST_FAILED_CODE,
        vec![("reason".to_string(), "install_cancelled".to_string())],
    );
    let rendered = wording_of(Catalog::of(Lang::ZhCn), &fallback);
    assert_eq!(rendered, "拉取版本清单失败：install_cancelled");
    assert!(
        !has_cjk(rendered.trim_start_matches("拉取版本清单失败：")),
        "兜底模板的 `{{reason}}` 只许是中立机器串：{rendered}"
    );
}

/// **同一份 `Reason` 两条渲染路逐字相同**：页内红字（`render_reason`）与 Toast（`wording_of`）。
#[test]
fn the_page_and_the_toast_render_the_same_reason_identically() {
    for (code, args, _) in CASES {
        let reason = reason_of(code, args);
        let toast = Toast {
            key: reason.code.clone(),
            text: reason.prose.clone(),
            args: reason.args.clone(),
            ..Toast::keyed(ToastKind::Warn, code, reason.args.clone())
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
