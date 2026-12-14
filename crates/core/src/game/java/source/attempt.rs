//! 一跳的结构化结局 + 回退链（`source.rs` 贴着 400 行红线，M700 整块搬出）。
//!
//! 结局由**构造点**直接给出（[`ChainLog::hit`] / [`ChainLog::unsupported`] /
//! [`ChainLog::skip`] / [`ChainLog::failed`]），presenter 不再从 `detail` 里找「不支持」这类
//! 文案来判 Skip / Failed——改一句人读说明不会再改语义。

use super::super::vendor::JdkVendor;

/// 一跳的结构化结局。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttemptOutcome {
    /// 命中（成功拿到可下载的归档）。
    Hit,
    /// 该发行版不支持这个 Java 大版本（构造点给出版本号）。
    Unsupported {
        /// 被拒绝的大版本。
        major: u32,
    },
    /// 主动跳过（不是能力问题，例如系统包不能钉版本）。
    Skipped,
    /// 真正尝试过但失败。
    Failed,
}

impl AttemptOutcome {
    /// 短名（事件流 / JSON 用）。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hit => "hit",
            Self::Unsupported { .. } => "unsupported",
            Self::Skipped => "skipped",
            Self::Failed => "failed",
        }
    }

    /// 稳定错误码（ASCII）。
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Hit => "java_attempt_hit",
            Self::Unsupported { .. } => "java_attempt_unsupported",
            Self::Skipped => "java_attempt_skipped",
            Self::Failed => "java_attempt_failed",
        }
    }

    const fn is_hit(self) -> bool {
        matches!(self, Self::Hit)
    }
}

/// 一跳的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorAttempt {
    /// 尝试的发行版。
    pub vendor: JdkVendor,
    /// 是否命中（成功拿到可下载的归档）。
    pub ok: bool,
    /// 结构化结局（构造点给出，不解析 `detail`）。
    pub outcome: AttemptOutcome,
    /// 命中/降级的一句话原因（`"命中"` / `"没有 8 的 GA（只发 11/17/21/25）"`）。
    pub detail: String,
}

impl VendorAttempt {
    /// 结构化结局（presenter 用它替换 `detail.contains("不支持")` 那类判断）。
    #[must_use]
    pub const fn outcome(&self) -> AttemptOutcome {
        self.outcome
    }

    /// 稳定错误码（供 presenter 替换 `detail.contains("不支持")` 那类判断）。
    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.outcome.code()
    }

    /// 语言中立的模板参数：`vendor`，以及在 `Unsupported` 时的 `major` / `majors`。
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, String)> {
        let mut args = vec![("vendor", self.vendor.id().to_string())];
        if let AttemptOutcome::Unsupported { major } = self.outcome {
            args.push(("major", major.to_string()));
            args.push(("majors", self.vendor.majors_csv()));
        }
        args
    }

    /// `--json` 形状。
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "vendor": self.vendor.id(),
            "ok": self.ok,
            "outcome": self.outcome.as_str(),
            "code": self.outcome.code(),
            "detail": self.detail,
        })
    }
}

/// 一条回退链的执行记录。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChainLog {
    attempts: Vec<VendorAttempt>,
}

impl ChainLog {
    /// 空记录。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn push(&mut self, vendor: JdkVendor, outcome: AttemptOutcome, detail: impl Into<String>) {
        self.attempts.push(VendorAttempt {
            vendor,
            ok: outcome.is_hit(),
            outcome,
            detail: detail.into(),
        });
    }

    /// 记一次「跳过」（不是能力问题，例如系统包不能指定版本）。
    pub fn skip(&mut self, vendor: JdkVendor, detail: impl Into<String>) {
        self.push(vendor, AttemptOutcome::Skipped, detail);
    }

    /// 记一次「不支持该大版本」（能力问题，构造点直接给 `major`）。
    pub fn unsupported(&mut self, vendor: JdkVendor, major: u32, detail: impl Into<String>) {
        self.push(vendor, AttemptOutcome::Unsupported { major }, detail);
    }

    /// 记一次失败（查到了但拿不到、或下载/校验失败）。
    pub fn failed(&mut self, vendor: JdkVendor, detail: impl Into<String>) {
        self.push(vendor, AttemptOutcome::Failed, detail);
    }

    /// 记一次命中。
    pub fn hit(&mut self, vendor: JdkVendor, detail: impl Into<String>) {
        self.push(vendor, AttemptOutcome::Hit, detail);
    }

    /// 是否已经命中（命中后不再往下试）。
    #[must_use]
    pub fn hit_vendor(&self) -> Option<JdkVendor> {
        self.attempts
            .iter()
            .find(|attempt| attempt.ok)
            .map(|attempt| attempt.vendor)
    }

    /// 全部记录。
    #[must_use]
    pub fn attempts(&self) -> &[VendorAttempt] {
        &self.attempts
    }

    /// 降级说明（「已跳过」的那些；给事件流与人读告警用）。
    #[must_use]
    pub fn degradations(&self) -> Vec<String> {
        self.attempts
            .iter()
            .filter(|attempt| !attempt.ok)
            .map(super::degradation_line)
            .collect()
    }

    /// 实际尝试了几家（不含跳过）。
    #[must_use]
    pub fn tried(&self) -> usize {
        self.attempts.len()
    }

    /// `--json` 形状。
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "hit": self.hit_vendor().map(JdkVendor::id),
            "attempts": self.attempts.iter().map(VendorAttempt::to_json).collect::<Vec<_>>(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{AttemptOutcome, ChainLog};
    use crate::game::java::vendor::JdkVendor;

    #[test]
    fn chain_records_unsupported_majors_and_the_reason() {
        let mut log = ChainLog::new();
        log.unsupported(JdkVendor::Oracle, 8, "不支持 8（Oracle archive 从 9 起）");
        log.unsupported(JdkVendor::Microsoft, 8, "没有 8 的 GA（只发 11/17/21/25）");
        log.hit(JdkVendor::Temurin, "命中 8.0.504+1");
        assert_eq!(log.hit_vendor(), Some(JdkVendor::Temurin));
        let degradations = log.degradations();
        assert_eq!(degradations.len(), 2);
        assert!(degradations[1].contains("microsoft"));
        assert_eq!(log.attempts().len(), 3);
        let json = log.to_json();
        assert_eq!(json["hit"], "temurin");
        assert_eq!(json["attempts"][0]["vendor"], "oracle");
        assert_eq!(json["attempts"][0]["outcome"], "unsupported");
    }

    #[test]
    fn failure_reasons_are_kept_for_the_event_stream() {
        let mut log = ChainLog::new();
        log.failed(JdkVendor::Temurin, "所有镜像都 4xx");
        log.hit(JdkVendor::Oracle, "命中 21.0.2");
        assert_eq!(
            log.degradations(),
            vec!["temurin：所有镜像都 4xx".to_string()],
            "降级原因必须原样可读（用户要能看懂为什么换了发行版）"
        );
        assert_eq!(log.tried(), 2);
    }

    /// 结局由构造点给出：码是字面量，参数无 CJK。
    ///
    /// 变异证明：把 `ChainLog::unsupported` 里的 `AttemptOutcome::Unsupported` 换成
    /// `Skipped` ⇒ `code()` 断言 red；把 `args()` 的 `majors` 换成 `self.detail`
    /// ⇒ 参数含 CJK 的断言 red。
    #[test]
    fn outcomes_have_stable_codes_and_neutral_args() {
        let mut log = ChainLog::new();
        log.unsupported(JdkVendor::Microsoft, 8, "没有 8 的 GA");
        log.skip(JdkVendor::Termux, "系统包不能指定版本");
        log.failed(JdkVendor::Temurin, "所有镜像都 4xx");
        log.hit(JdkVendor::Oracle, "命中 21.0.2");

        let attempts = log.attempts();
        assert_eq!(
            attempts[0].outcome(),
            AttemptOutcome::Unsupported { major: 8 }
        );
        assert_eq!(attempts[0].code(), "java_attempt_unsupported");
        assert_eq!(
            attempts[0].args(),
            vec![
                ("vendor", "microsoft".to_string()),
                ("major", "8".to_string()),
                ("majors", "11,17,21,25".to_string()),
            ]
        );
        assert_eq!(attempts[1].code(), "java_attempt_skipped");
        assert_eq!(attempts[2].code(), "java_attempt_failed");
        assert_eq!(attempts[3].code(), "java_attempt_hit");
        assert!(attempts
            .iter()
            .all(|attempt| attempt.ok == (attempt.outcome == AttemptOutcome::Hit)));
        assert!(attempts
            .iter()
            .all(|attempt| attempt.args().iter().all(|(_, value)| value.is_ascii())));
    }

    /// 语义不再靠文案：`detail` 里一个「不支持」都没有，结局仍是 `Unsupported`。
    #[test]
    fn detail_text_does_not_decide_the_outcome() {
        let mut log = ChainLog::new();
        log.unsupported(JdkVendor::Oracle, 8, "改过的文案，不含判据子串");
        let attempt = &log.attempts()[0];
        assert_eq!(attempt.code(), "java_attempt_unsupported");
        assert!(!attempt.detail.contains("不支持"));
    }
}
