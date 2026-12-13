//! K7：Java / Termux 失败的**稳定码 → 模板参数**（core 的 `JavaError` / `VendorAttempt` 已给）。
//!
//! 与 K6a 的 `launch_failure_reasons` 同一条口径：码本身不在 presenter 重新定义，
//! [`JAVA_ERROR_CODES`] 直接引用 core 的 [`JavaErrorKind::as_str`]，[`JAVA_ATTEMPT_CODES`]
//! 引用 [`AttemptOutcome::code`]——core 改名时这里编译失败，不会漂成两套。
//!
//! 全部 10 条码都只带语言中立参数（白名单 `major` / `vendor` / `majors` / `path` / `status` /
//! `dir`）。`prose` 是 core 的中文原文，只在码认不出时上屏（`Reason` 的画法契约）。

use unlucky_core::game::java::{AttemptOutcome, JavaError, JavaErrorKind, VendorAttempt};

use crate::dto::Reason;

/// [`JavaError`] 的 6 类码（`java_network` … `java_probe`）。
pub const JAVA_ERROR_CODES: &[&str] = &[
    JavaErrorKind::Network.as_str(),
    JavaErrorKind::Metadata.as_str(),
    JavaErrorKind::Integrity.as_str(),
    JavaErrorKind::Io.as_str(),
    JavaErrorKind::Unsupported.as_str(),
    JavaErrorKind::Probe.as_str(),
];

/// 回退链一跳的 4 条结局码（`java_attempt_hit` … `java_attempt_failed`）。
pub const JAVA_ATTEMPT_CODES: &[&str] = &[
    AttemptOutcome::Hit.code(),
    AttemptOutcome::Unsupported { major: 0 }.code(),
    AttemptOutcome::Skipped.code(),
    AttemptOutcome::Failed.code(),
];

/// [`JavaError`] → [`Reason`]（`code()` / `message()` / `args()` 原样透传）。
#[must_use]
pub fn from_java_error(error: &JavaError) -> Reason {
    Reason::keyed(error.code(), error.message(), pairs(error.args()))
}

/// 回退链一跳 → [`Reason`]（`code()` / `detail` / `args()` 原样透传）。
#[must_use]
pub fn from_attempt(attempt: &VendorAttempt) -> Reason {
    Reason::keyed(
        attempt.code(),
        attempt.detail.clone(),
        pairs(attempt.args()),
    )
}

/// core 的 `(&'static str, String)` 参数 → [`Reason`] 的 `(String, String)`。
fn pairs(args: Vec<(&'static str, String)>) -> Vec<(String, String)> {
    args.into_iter()
        .map(|(name, value)| (name.to_string(), value))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_lists_are_unique_and_match_core() {
        let mut all: Vec<&str> = JAVA_ERROR_CODES
            .iter()
            .chain(JAVA_ATTEMPT_CODES)
            .copied()
            .collect();
        let total = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), total, "码表之间有重复项");
        assert_eq!(JAVA_ERROR_CODES.len(), 6, "JavaErrorKind 六类");
        assert_eq!(JAVA_ATTEMPT_CODES.len(), 4, "AttemptOutcome 四结局");

        for kind in [
            JavaErrorKind::Network,
            JavaErrorKind::Metadata,
            JavaErrorKind::Integrity,
            JavaErrorKind::Io,
            JavaErrorKind::Unsupported,
            JavaErrorKind::Probe,
        ] {
            assert!(JAVA_ERROR_CODES.contains(&kind.as_str()));
        }
        for outcome in [
            AttemptOutcome::Hit,
            AttemptOutcome::Unsupported { major: 8 },
            AttemptOutcome::Skipped,
            AttemptOutcome::Failed,
        ] {
            assert!(JAVA_ATTEMPT_CODES.contains(&outcome.code()));
        }
    }

    #[test]
    fn java_error_carries_code_prose_and_neutral_args() {
        let error = JavaError::new(JavaErrorKind::Io, "建目录失败（/data/java）")
            .with_arg("path", "/data/java");
        let reason = from_java_error(&error);
        assert_eq!(reason.code.as_deref(), Some("java_io"));
        assert_eq!(reason.prose, "建目录失败（/data/java）");
        assert_eq!(
            reason.args,
            vec![("path".to_string(), "/data/java".to_string())]
        );
    }
}
