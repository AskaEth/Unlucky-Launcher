//! M700：`JavaError::args()` 的加法；`code()` / `Display` 与 base 逐字一致。

use std::io;

use super::{io_error, JavaError, JavaErrorKind};
use crate::download::{DownloadError, DownloadErrorKind};
use crate::game::java::catalog::{self, VersionListScope};
use crate::game::java::vendor::JdkVendor;
use crate::update::neutral::is_cjk;

/// 六类码是稳定字面量（ASCII）。
#[test]
fn every_kind_keeps_its_stable_ascii_code() {
    let cases = [
        (JavaErrorKind::Network, "java_network"),
        (JavaErrorKind::Metadata, "java_metadata"),
        (JavaErrorKind::Integrity, "java_integrity"),
        (JavaErrorKind::Io, "java_io"),
        (JavaErrorKind::Unsupported, "java_unsupported"),
        (JavaErrorKind::Probe, "java_probe"),
    ];
    for (kind, expected) in cases {
        let error = JavaError::new(kind, "x");
        assert_eq!(error.code(), expected);
        assert!(error.code().is_ascii(), "码必须是 ASCII：{}", error.code());
    }
}

/// `Display` 仍逐字等于旧句子——用真实构造点比对，不是 `new(kind, message)` 的同义反复。
#[test]
fn display_is_still_the_exact_old_sentence() {
    let io = io_error(
        "创建目录",
        "/data/jdk",
        &io::Error::new(io::ErrorKind::PermissionDenied, "permission denied"),
    );
    assert_eq!(
        io.to_string(),
        "创建目录 失败（/data/jdk）：permission denied"
    );

    let unsupported: JavaError = crate::game::java::termux::TermuxError::not_termux().into();
    assert_eq!(unsupported.to_string(), "termux 源只在 Termux 里可用");

    let pinned = catalog::version_pin_error(
        JdkVendor::Microsoft,
        21,
        "21.0.1",
        &["21.0.12".to_string()],
        VersionListScope::Complete,
    );
    assert_eq!(
        pinned.to_string(),
        "microsoft 的 Java 21 只内置了 21.0.12 这一份快照，没有 21.0.1（这家不能自选版本，要自选请换 temurin 或 oracle）"
    );

    let network = JavaError::from(DownloadError::new(
        DownloadErrorKind::Network,
        "连不上 Adoptium API：connection refused",
    ));
    assert_eq!(
        network.to_string(),
        "连不上 Adoptium API：connection refused"
    );

    let integrity = JavaError::from(DownloadError::new(
        DownloadErrorKind::Integrity,
        "校验不符：期望 aa 实得 bb",
    ));
    assert_eq!(integrity.code(), "java_integrity");
    assert_eq!(integrity.to_string(), "校验不符：期望 aa 实得 bb");
}

/// 参数只收白名单里的语言中立值；中文与未知键一律丢弃。
#[test]
fn args_only_accept_language_neutral_whitelisted_values() {
    let error = JavaError::new(JavaErrorKind::Metadata, "x")
        .with_arg("major", "8")
        .with_arg("vendor", "temurin")
        .with_arg("majors", "8,11,17,21,25")
        .with_arg("status", "404")
        .with_arg("dir", "/data/java-managed")
        .with_arg("path", "/data/java-managed/jdk-8.zip")
        .with_arg("note", "不是白名单")
        .with_arg("vendor", "中文发行版");

    assert_eq!(
        error.args(),
        vec![
            ("major", "8".to_string()),
            ("vendor", "temurin".to_string()),
            ("majors", "8,11,17,21,25".to_string()),
            ("status", "404".to_string()),
            ("dir", "/data/java-managed".to_string()),
            ("path", "/data/java-managed/jdk-8.zip".to_string()),
        ]
    );
    assert!(error
        .args()
        .iter()
        .all(|(_, value)| !value.chars().any(is_cjk)));
}

/// `io_error` 的路径进参数（`Display` 原句不变）。
#[test]
fn io_errors_carry_the_path_argument() {
    let source = io::Error::new(io::ErrorKind::PermissionDenied, "denied");
    let error = io_error("创建目录", "/data/jdk", &source);
    assert_eq!(error.to_string(), "创建目录 失败（/data/jdk）：denied");
    assert_eq!(error.args(), vec![("path", "/data/jdk".to_string())]);
}

/// 版本钉死的错误带 vendor / major / majors（逗号列表）。
#[test]
fn pinned_version_errors_carry_vendor_major_and_majors() {
    let error = catalog::version_pin_error(
        JdkVendor::Microsoft,
        21,
        "21.0.1",
        &["21.0.12".to_string()],
        VersionListScope::Complete,
    );
    assert_eq!(
        error.args(),
        vec![
            ("vendor", "microsoft".to_string()),
            ("major", "21".to_string()),
            ("majors", "11,17,21,25".to_string()),
        ]
    );
}
