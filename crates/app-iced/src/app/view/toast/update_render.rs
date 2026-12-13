//! K6b：自更新失败 **17 条码的中/英逐条渲染**判据。
//!
//! ## 为什么需要这一条
//!
//! `args_guard` 只验「诊断参数语言中立 + 占位符填全」；两条**同形**模板被接线表对调时，那把守卫
//! 全绿。这里逐条钉一句**可区分**的中/英关键片段，把「码指错 Key」变成必红（变异：把
//! `invalid_manifest` 与 `channel_mismatch` 的 Key 对调 ⇒ 本用例点名两条码）。
//!
//! 走生产渲染路径 [`super::super::render_reason`]（不是直接 `Catalog::render`），所以接线表也在
//! 射程内。抓不住：用户数据参数的真实内容（夹具是语言中立样本）；译文翻得好不好。
//!
//! 本域（更新失败）只在这条接线路里验证，不经过 Toast 胶囊——页面直接调 `render_reason`。

use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::{
    Reason, UPDATE_FAILURE_CODES, UPDATE_KEY_MISSING_CODE, UPDATE_PATH_MISSING_CODE,
    UPDATE_URL_MISSING_CODE, UPDATE_VERSION_MISSING_CODE,
};

use super::super::render_reason;
use super::args_guard_extra::UPDATE_FIXTURES;

/// `(码, 中文关键片段, 英文关键片段)`。
type Case = (&'static str, &'static str, &'static str);

const CASES: &[Case] = &[
    (
        "invalid_version",
        "版本号无效（not-a-version）",
        "invalid version number (not-a-version)",
    ),
    ("invalid_manifest", "更新清单不合法", "manifest is invalid"),
    (
        "channel_mismatch",
        "渠道与请求的渠道不一致（stable）",
        "different channel than the one requested (stable)",
    ),
    (
        "source_missing",
        "更新源里没有请求的文件",
        "does not contain the requested file",
    ),
    (
        "unsupported_source",
        "更新源不支持这个地址",
        "cannot handle",
    ),
    (
        "network",
        "连不上更新源（https://example.com/stable.json）",
        "Could not reach the update source",
    ),
    (
        "io",
        "更新时本地文件操作失败",
        "local file operation failed",
    ),
    (
        "digest_mismatch",
        "下载的包与清单里的摘要不符",
        "does not match the checksum",
    ),
    (
        "size_mismatch",
        "下载的包大小与清单不符",
        "package size does not match",
    ),
    (
        "signature_missing",
        "更新清单没有配套签名",
        "manifest has no signature",
    ),
    (
        "signature_malformed",
        "签名文件格式不对",
        "signature file is malformed",
    ),
    (
        "keyring_empty",
        "没有内置清单签名公钥",
        "no pinned signing key",
    ),
    (
        "signature_unknown_key",
        "不在本构建的信任表里（key-2026a）",
        "does not trust (key-2026a)",
    ),
    (
        "signature_invalid",
        "更新清单签名验不过（key-2026a）",
        "signature does not verify (key-2026a)",
    ),
    (
        "launcher_missing",
        "更新包里没有唯一的启动器本体",
        "single launcher executable",
    ),
    (
        "launcher_not_executable",
        "更新包里的启动器不是本平台的可执行文件",
        "not an executable for this platform",
    ),
    (
        "launcher_size_mismatch",
        "更新包里的启动器大小不合规",
        "invalid size",
    ),
    (
        UPDATE_PATH_MISSING_CODE,
        "更新路径为空或不可用",
        "update path is empty or unusable",
    ),
    (
        UPDATE_VERSION_MISSING_CODE,
        "版本号为空或不可用",
        "unusable version number",
    ),
    (
        UPDATE_URL_MISSING_CODE,
        "更新源地址为空或不可用",
        "update source address is empty",
    ),
    (
        UPDATE_KEY_MISSING_CODE,
        "签名没有可用的钥标识",
        "does not name a usable key",
    ),
];

fn args_for(code: &str) -> &'static [(&'static str, &'static str)] {
    UPDATE_FIXTURES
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

/// 码是否作为**独立词**出现在句子里。
///
/// 不能直接用 `text.contains(code)`：`io` 会命中 `operation` 里的 `io`。这里按「字母数字 / `_` / `.`
/// 之外的字符」切词，只有整词相等才算“码上屏”。
fn contains_code(text: &str, code: &str) -> bool {
    text.split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '.'))
        .any(|token| token == code)
}

#[test]
fn every_update_failure_code_renders_a_distinct_bilingual_sentence() {
    let mut expected: Vec<&str> = UPDATE_FAILURE_CODES
        .iter()
        .copied()
        .chain([
            UPDATE_PATH_MISSING_CODE,
            UPDATE_VERSION_MISSING_CODE,
            UPDATE_URL_MISSING_CODE,
            UPDATE_KEY_MISSING_CODE,
        ])
        .collect();
    let mut actual: Vec<&str> = CASES.iter().map(|(code, _, _)| *code).collect();
    expected.sort_unstable();
    actual.sort_unstable();
    assert_eq!(
        actual, expected,
        "CASES 必须逐码覆盖 `UPDATE_FAILURE_CODES`（17 个 kind）+ 四个缺参码"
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
                !contains_code(text, code),
                "{code} 的码不该上屏（{side}）：{text}"
            );
            assert!(!text.contains('{'), "{code} 有占位符没填（{side}）：{text}");
            assert!(
                !text.contains("尝试过") && !text.contains("attempted"),
                "{code} 的签名细节不该上屏（{side}）：{text}"
            );
        }
        assert!(!has_cjk(&en), "{code} 英文渲染含 CJK：{en}");
    }
}

/// 老事件（没有 `reason`）由页面回退 `message`；这里只钉「有 reason 时原文不再出现」。
///
/// 页面侧的入口是 `pages::update::failure::failure_text`，它的老事件回退在
/// `pages/update/failure.rs` 的单测里；本文件只证明目录渲染本身不把 `prose` 拼进去。
#[test]
fn a_keyed_sentence_does_not_repeat_the_core_prose() {
    let code = "signature_unknown_key";
    let detail = "清单由本构建不认识的钥签名（key-2026a、key-2026b）";
    let reason = Reason::keyed(
        code,
        detail,
        vec![("key".to_string(), "key-2026a".to_string())],
    );
    let rendered = render_reason(Catalog::of(Lang::ZhCn), &reason);
    assert!(rendered.contains("key-2026a"), "{rendered}");
    assert!(
        !rendered.contains("key-2026b") && !rendered.contains("不认识的钥"),
        "未知 key 列表只留在 detail / 日志里：{rendered}"
    );
}

/// M712：空路径从 **core 的 `effective_code()` + `args()`** 一路走到渲染，`{path}` 不许漏出来。
///
/// 变异：把 `UpdateError::effective_code()` 改回 `code()` ⇒ 渲染结果留着 `{path}`，本用例红。
#[test]
fn an_empty_update_path_never_renders_a_placeholder() {
    use unlucky_core::update::{UpdateError, UpdateErrorKind};

    let error = UpdateError::new(UpdateErrorKind::SizeMismatch, "probe")
        .with_path(std::path::PathBuf::from("\u{200b}"));
    let reason = Reason::keyed(
        error.effective_code(),
        error.to_string(),
        error
            .args()
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    );
    for lang in [Lang::ZhCn, Lang::En] {
        let rendered = render_reason(Catalog::of(lang), &reason);
        assert!(
            !rendered.contains('{'),
            "{lang:?} 空路径渲染漏了占位符：{rendered}"
        );
    }
    assert_eq!(error.effective_code(), UpdateError::CODE_PATH_MISSING);
}

/// M714：空 `{version}` / `{url}` / `{key}` 从 core 的 `effective_code()` + `args()` 一路走到
/// `render_reason`，四条模板都不许把占位符漏上屏。
///
/// 变异：删接线表里任一新码行 ⇒ 渲染退回 `prose`，本用例的中文片段断言红。
#[test]
fn non_neutral_update_fields_render_the_missing_codes() {
    use unlucky_core::update::{ReleaseManifest, UpdateError, UpdateErrorKind};

    let manifest = r#"{"channel":"stable","releases":[{"version":"版本一","artifacts":[]}]}"#;
    let version = ReleaseManifest::from_json(manifest).expect_err("CJK 版本号必须拒");
    let url = UpdateError::new(UpdateErrorKind::Network, "probe")
        .with_arg("url", "https://example.com/更新包.zip");
    let key =
        UpdateError::new(UpdateErrorKind::SignatureUnknownKey, "probe").with_arg("key", "未知钥");

    for (error, zh_fragment) in [
        (&version, "版本号为空或不可用"),
        (&url, "更新源地址为空或不可用"),
        (&key, "签名没有可用的钥标识"),
    ] {
        let reason = Reason::keyed(
            error.effective_code(),
            error.to_string(),
            error
                .args()
                .into_iter()
                .map(|(name, value)| (name.to_string(), value))
                .collect(),
        );
        for lang in [Lang::ZhCn, Lang::En] {
            let rendered = render_reason(Catalog::of(lang), &reason);
            assert!(
                !rendered.contains('{'),
                "{:?} 的缺参码渲染漏了占位符：{rendered}",
                error.effective_code()
            );
        }
        let zh = render_reason(Catalog::of(Lang::ZhCn), &reason);
        assert!(
            zh.contains(zh_fragment),
            "{} 没走到缺参模板：{zh}",
            error.effective_code()
        );
    }
}
