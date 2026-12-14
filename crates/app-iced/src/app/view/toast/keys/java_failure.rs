//! K7：Java / Termux 失败码 → 目录 `Key`（码的产地是 core 的 `JavaError` / `VendorAttempt`）。
//!
//! 码本身不在这里定义：`JavaErrorKind::as_str` 与 `AttemptOutcome::code` 是唯一真源；
//! presenter 的 `JAVA_ERROR_CODES` / `JAVA_ATTEMPT_CODES` 是同两组码的边界视图（集合相等由
//! `args_guard` 与 `java_render` 两条用例守）。
//!
//! `termux.*` 细分码**故意不在这张表里**（裁决：只进 `detail()` / 日志，上屏走通用句）。

use unlucky_core::game::java::{AttemptOutcome, JavaErrorKind};
use unlucky_i18n::Key;

/// Java 失败链的码 → 目录 key（顺序 = `catalog/java_failure.rs` 的声明顺序）。
pub(super) const TABLE: &[(&str, Key)] = &[
    (JavaErrorKind::Network.as_str(), Key::JavaFailureNetwork),
    (JavaErrorKind::Metadata.as_str(), Key::JavaFailureMetadata),
    (JavaErrorKind::Integrity.as_str(), Key::JavaFailureIntegrity),
    (JavaErrorKind::Io.as_str(), Key::JavaFailureIo),
    (
        JavaErrorKind::Unsupported.as_str(),
        Key::JavaFailureUnsupported,
    ),
    (JavaErrorKind::Probe.as_str(), Key::JavaFailureProbe),
    (AttemptOutcome::Hit.code(), Key::JavaAttemptHit),
    (
        AttemptOutcome::Unsupported { major: 0 }.code(),
        Key::JavaAttemptUnsupported,
    ),
    (AttemptOutcome::Skipped.code(), Key::JavaAttemptSkipped),
    (AttemptOutcome::Failed.code(), Key::JavaAttemptFailed),
];
