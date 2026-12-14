//! K6b：`UpdateError` → [`UpdateFailureView`] 的**唯一**映射点（core 码 + 中立参数 + 原文）。
//!
//! 从 `host/update.rs` 拆出（那边 381 行，动前先拆）。判据只有一条：新事件必须带 `reason`；
//! `message` 仍落 core 的 `Display`（日志 / 老事件回退）；界面只在**老事件缺 `reason`** 时回退它。

use unlucky_core::update::UpdateError;

use crate::dto::{Reason, UpdateFailureView};

/// core 的错误 → 失败视图（分类 id + 码化原因 + 可重试）。
///
/// `reason.prose` 取 [`UpdateError::detail`]（`message` 字段），不含 `[code]` 前缀与路径括号；
/// 码认不出时它才是上屏兜底。路径 / URL / 版本 / 状态 / 渠道 / key 走 `args()`，其余细节
/// （未知 key 列表、尝试过的签名）只留在 `detail` / 日志里。
///
/// `kind` 与 `reason.code` **同源**：都取 [`UpdateError::effective_code`]（带 `{path}` 的模板
/// 在路径清洗后为空时换成 `update.path_missing`）。
#[must_use]
pub fn failure_of(error: &UpdateError) -> UpdateFailureView {
    let detail = error.detail().unwrap_or_default();
    UpdateFailureView {
        kind: error.effective_code().to_string(),
        message: error.to_string(),
        retryable: error.is_retryable(),
        reason: Some(Reason::keyed(
            error.effective_code(),
            detail,
            error
                .args()
                .into_iter()
                .map(|(name, value)| (name.to_string(), value))
                .collect(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unlucky_core::update::UpdateErrorKind;

    #[test]
    fn a_core_error_becomes_a_keyed_reason_and_keeps_the_original_message() {
        let error = UpdateError::new(UpdateErrorKind::Network, "取更新清单失败：连接被重置")
            .with_arg("url", "https://example.com/stable.json")
            .with_arg("status", "503");
        let failure = failure_of(&error);

        assert_eq!(failure.kind, "network");
        assert!(failure.retryable, "网络失败可重试");
        assert!(
            failure.message.contains("取更新清单失败：连接被重置"),
            "message 仍保留 core 原文（日志 / 老事件）：{}",
            failure.message
        );
        let reason = failure
            .reason
            .as_ref()
            .expect("detail 不上屏：reason 必须存在");
        assert_eq!(reason.code.as_deref(), Some("network"));
        assert_eq!(reason.prose, "取更新清单失败：连接被重置");
        assert_eq!(
            reason.args,
            vec![
                (
                    "url".to_string(),
                    "https://example.com/stable.json".to_string()
                ),
                ("status".to_string(), "503".to_string()),
            ]
        );
    }

    #[test]
    fn a_chinese_path_survives_into_the_reason_and_the_message() {
        let error = UpdateError::new(UpdateErrorKind::SizeMismatch, "包体大小与清单不符")
            .with_path("D:/游戏/暂存/unlucky-launcher.zip");
        let failure = failure_of(&error);
        let reason = failure.reason.as_ref().expect("reason");
        assert_eq!(
            reason.args,
            vec![(
                "path".to_string(),
                "D:/游戏/暂存/unlucky-launcher.zip".to_string()
            )],
            "中文路径是用户数据，必须进 args（模板要填 {{path}}）"
        );
        assert!(
            failure.message.contains("D:/游戏/暂存"),
            "message 仍保留原文"
        );
    }

    #[test]
    fn signature_errors_stay_non_retryable() {
        let error = UpdateError::new(
            UpdateErrorKind::SignatureUnknownKey,
            "清单由本构建不认识的钥签名（key-a、key-b）",
        )
        .with_arg("key", "key-a");
        let failure = failure_of(&error);
        assert!(!failure.retryable, "签名类一律不可重试");
        assert_eq!(failure.kind, "signature_unknown_key");
        let reason = failure.reason.as_ref().expect("reason");
        assert_eq!(reason.args, vec![("key".to_string(), "key-a".to_string())]);
    }

    /// M712：带 `{path}` 的四个 kind 在路径为空时把 `kind` 与 `reason.code` 一起换成缺参码。
    #[test]
    fn an_empty_path_moves_kind_and_reason_code_to_the_missing_code() {
        for kind in [
            UpdateErrorKind::SizeMismatch,
            UpdateErrorKind::LauncherMissing,
            UpdateErrorKind::LauncherNotExecutable,
            UpdateErrorKind::LauncherSizeMismatch,
        ] {
            let error = UpdateError::new(kind, "probe").with_path("\u{200b}");
            let failure = failure_of(&error);
            assert_eq!(failure.kind, UpdateError::CODE_PATH_MISSING);
            let reason = failure.reason.as_ref().expect("reason");
            assert_eq!(
                reason.code.as_deref(),
                Some(UpdateError::CODE_PATH_MISSING),
                "view.kind 与 reason.code 必须同源"
            );
            assert!(reason.args.is_empty(), "{:?}", reason.args);
        }
    }
}
