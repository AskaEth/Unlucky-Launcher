//! M714：自更新模板里的 `{version}` / `{url}` / `{key}` 清洗后为空 ⇒ `effective_code()` 换码。
//!
//! 每条断言都从**生产入口**拿错误：
//!
//! * `{version}`：`ReleaseManifest::from_json` 解析含 CJK / 空版本号的清单；
//! * `{url}`：`DirSource::from_url` / `DirSource::fetch_artifact`（本地目录源的真实路径）；
//! * `{key}`：`signature::verify_manifest` 验一份钥 id 是 CJK 的签名信封。
//!
//! 抓不住：未来新增的 `with_arg("version"/"url"/"key")` 生产点不在这几条路径上；译文本身
//! （本文件只断言码与参数，渲染在 app-iced 的目录用例里）。

use crate::update::error::{UpdateError, UpdateErrorKind};
use crate::update::manifest::ReleaseManifest;
use crate::update::signature;
use crate::update::source::{DirSource, UpdateSource};
use crate::update::{Artifact, Integrity, PackageFormat, Target};

use super::support::TempDir;

fn manifest_with_version(version: &str) -> UpdateError {
    let json =
        format!(r#"{{"channel":"stable","releases":[{{"version":"{version}","artifacts":[]}}]}}"#);
    ReleaseManifest::from_json(&json).expect_err("版本号不合法必须报错")
}

#[test]
fn a_non_neutral_version_switches_to_the_missing_code() {
    for version in ["版本一", ""] {
        let error = manifest_with_version(version);
        assert_eq!(error.kind, UpdateErrorKind::InvalidVersion, "{version:?}");
        assert_eq!(error.code(), "invalid_version", "语义码不动");
        assert_eq!(
            error.effective_code(),
            UpdateError::CODE_VERSION_MISSING,
            "版本号被 with_arg 拒掉后不许把 {{version}} 留在模板里：{version:?}"
        );
        assert!(
            !error.args().iter().any(|(name, _)| *name == "version"),
            "{version:?}：{:?}",
            error.args()
        );
    }

    let named = manifest_with_version("1.2.x");
    assert_eq!(named.effective_code(), "invalid_version");
    assert_eq!(named.args(), vec![("version", "1.2.x".to_string())]);
}

#[test]
fn a_non_neutral_url_switches_to_the_missing_code() {
    let missing = DirSource::from_url("ftp://更新源/dist").expect_err("非 file:// 必须拒");
    assert_eq!(missing.kind, UpdateErrorKind::UnsupportedSource);
    assert_eq!(missing.code(), "unsupported_source", "语义码不动");
    assert_eq!(missing.effective_code(), UpdateError::CODE_URL_MISSING);
    assert!(
        !missing.args().iter().any(|(name, _)| *name == "url"),
        "{:?}",
        missing.args()
    );

    let named = DirSource::from_url("ftp://example.com/dist").expect_err("非 file:// 必须拒");
    assert_eq!(named.effective_code(), "unsupported_source");
    assert_eq!(
        named.args(),
        vec![("url", "ftp://example.com/dist".to_string())]
    );
}

#[test]
fn a_relative_artifact_url_that_is_non_neutral_switches_to_the_missing_code() {
    let tmp = TempDir::new("m714-source-missing");
    let source = DirSource::new(tmp.path());
    let dest = tmp.join("stage.zip");

    let missing = source
        .fetch_artifact(&artifact("更新包.zip"), &dest)
        .expect_err("源里没有这个文件");
    assert_eq!(missing.kind, UpdateErrorKind::SourceMissing);
    assert_eq!(missing.effective_code(), UpdateError::CODE_URL_MISSING);
    assert!(
        !missing.args().iter().any(|(name, _)| *name == "url"),
        "CJK 相对路径被拒后 {{url}} 必须换缺参码：{:?}",
        missing.args()
    );
    assert_eq!(
        missing
            .args()
            .iter()
            .filter(|(name, _)| *name == "path")
            .count(),
        1,
        "出错的源侧路径仍进 args（只服务日志）"
    );

    let named = source
        .fetch_artifact(&artifact("missing.zip"), &dest)
        .expect_err("源里没有这个文件");
    assert_eq!(named.effective_code(), "source_missing", "语义码不动");
    assert!(
        named
            .args()
            .iter()
            .any(|(name, value)| *name == "url" && value == "missing.zip"),
        "{:?}",
        named.args()
    );
}

fn artifact(url: &str) -> Artifact {
    Artifact {
        target: Target::current(),
        format: PackageFormat::PortableZip,
        url: url.to_string(),
        size: 1,
        integrity: Integrity::sha256("0".repeat(64)),
    }
}

#[test]
fn a_non_neutral_signature_key_switches_to_the_missing_code() {
    let envelope = r#"{"format":1,"signatures":[{"alg":"ed25519","key_id":"未知钥","sig":"00"}]}"#;
    let missing = signature::verify_manifest(b"{}", Some(envelope)).expect_err("不认识的钥必须拒");
    assert_eq!(missing.kind, UpdateErrorKind::SignatureUnknownKey);
    assert_eq!(missing.code(), "signature_unknown_key", "语义码不动");
    assert_eq!(missing.effective_code(), UpdateError::CODE_KEY_MISSING);
    assert!(
        !missing.args().iter().any(|(name, _)| *name == "key"),
        "{:?}",
        missing.args()
    );

    let named_envelope =
        r#"{"format":1,"signatures":[{"alg":"ed25519","key_id":"unknown-key","sig":"00"}]}"#;
    let named =
        signature::verify_manifest(b"{}", Some(named_envelope)).expect_err("不认识的钥必须拒");
    assert_eq!(named.effective_code(), "signature_unknown_key");
    assert_eq!(named.args(), vec![("key", "unknown-key".to_string())]);
}

/// `SignatureInvalid` 的 `{key}` 不在缺参码表内：这条错误只在命中钉住的钥之后才取值，
/// 而那几把 `key_id` 是编译期 ASCII 常量（见 `signature::verify_manifest`）。
///
/// 变异：把 `SignatureInvalid` 加进 `effective_code()` 的缺参分支 ⇒ 本用例红。
#[test]
fn signature_invalid_keeps_the_semantic_code() {
    let error = UpdateError::new(UpdateErrorKind::SignatureInvalid, "签名验不过")
        .with_arg("key", "ull-release");
    assert_eq!(error.effective_code(), "signature_invalid");
    assert_eq!(error.args(), vec![("key", "ull-release".to_string())]);
}
