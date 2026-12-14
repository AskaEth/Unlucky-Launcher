//! K7：Java / Termux 失败码的 **args 夹具**（`JavaErrorKind` 六类 + `AttemptOutcome` 四结局）。
//!
//! 判据仍在 [`super::args_guard_extra`]（逐码覆盖 + En 无 CJK + 占位符填全）。
//! 夹具值口径：只有 `java_attempt_unsupported` 带 `{major}` / `{majors}`（构造点保证）；
//! 其余九句不带占位符（同一种 kind 的构造点参数并不一致，写死占位符会在生产上留 `{path}`）。

use unlucky_core::game::java::{AttemptOutcome, JavaErrorKind};

/// 每个码的**真实参数名 + 夹具值**（顺序同 `catalog/java_failure.rs`）。
pub(crate) const JAVA_FIXTURES: &[(&str, &[(&str, &str)])] = &[
    (JavaErrorKind::Network.as_str(), &[]),
    (JavaErrorKind::Metadata.as_str(), &[]),
    (JavaErrorKind::Integrity.as_str(), &[]),
    (JavaErrorKind::Io.as_str(), &[]),
    (JavaErrorKind::Unsupported.as_str(), &[]),
    (JavaErrorKind::Probe.as_str(), &[]),
    (AttemptOutcome::Hit.code(), &[("vendor", "temurin")]),
    (
        AttemptOutcome::Unsupported { major: 0 }.code(),
        &[
            ("vendor", "microsoft"),
            ("major", "8"),
            ("majors", "11,17,21,25"),
        ],
    ),
    (AttemptOutcome::Skipped.code(), &[]),
    (AttemptOutcome::Failed.code(), &[("vendor", "zulu")]),
];
