//! M673：发**带稳定码** Toast 的唯一入口（`CoreHost::toast_keyed`）。
//!
//! 为什么不复用 `host/mod.rs` 的 `toast(kind, text)`：那条只会发原文，而原文在 presenter 里只能
//! 是中文（presenter 没有 i18n 依赖）。两条通道并存是有意的：**有稳定码的失败走 keyed**
//! （`code`/`args` 按语言现求），**没有码的透传原文**（core 直接给的 `reason` 等）走 `text_only`，
//! 按「那一刻的全部真相」原样画出来。`GateError` 从 M676 起自带 `code()` / `args()`、M678 删掉了
//! 无消费点的 `message()`——别再按 `message()` 找透传入口。
//!
//! 码 → 目录 `Key` 的接线在 `app-iced` 的 `app/view/toast/keys.rs`；presenter 这一侧只认字符串码
//! （`crate::toast` 的 `*_CODE` 常量），`i18n` 过不了进程边界。
//!
//! ## M675：`Reason` 入口（`CoreHost::toast_keyed_reason`）
//!
//! `dto::Reason` 是「码 / 原文 / 参数」三段；转成 Toast 的口径固定为 **`text = prose`、
//! `key = code`、`args` 原样**。与 `CoreHost::toast_keyed` 是同一条通道的两种喂法：
//! 后者没拿到原文，只能把 `text` 落成码本身（`Toast::keyed` 的既有口径）。

use crate::dto::{AppEvent, Reason};
use crate::toast::{Toast, ToastKind};

use super::CoreHost;

impl CoreHost {
    /// 发一条带稳定码的 Toast：文案由 app 层按 `key` + `args` 现求。
    ///
    /// `text` 落**码本身**（认不出时至少是一个能 grep 的稳定串，不是空白）。行为与 M673 逐字段
    /// 相同——M675 起它经 `toast_keyed_reason` 走同一段转换。
    pub(super) fn toast_keyed(
        &mut self,
        kind: ToastKind,
        code: &'static str,
        args: Vec<(String, String)>,
    ) {
        self.toast_keyed_reason(kind, &Reason::keyed(code, code, args));
    }

    /// 发一条由 [`Reason`] 组织的 Toast：`text = prose`、`key = code`、`args` 原样。
    ///
    /// `code` 认不出时 UI 退回画 `prose`（见 `dto::reason` 的画法契约）；`prose` 也空时退回画码本身。
    pub(super) fn toast_keyed_reason(&mut self, kind: ToastKind, reason: &Reason) {
        self.events
            .push_back(AppEvent::Toast(reason_toast(kind, reason)));
    }
}

/// `Reason` → `Toast` 的**唯一**转换点（`toast_keyed_reason` 与用例共用同一条，保证用例断言的就是
/// 生产产物）。
///
/// `text = prose`；`prose` 为空时落**码本身**——与 [`Toast::keyed`] 同一条兜底，认不出码时界面
/// 至少有一个能 grep 的稳定串，而不是空白胶囊。
fn reason_toast(kind: ToastKind, reason: &Reason) -> Toast {
    let text = if reason.prose.is_empty() {
        reason.code.clone().unwrap_or_default()
    } else {
        reason.prose.clone()
    };
    Toast {
        id: 0,
        kind,
        text,
        key: reason.code.clone(),
        args: reason.args.clone(),
        remaining_ms: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_toast_keeps_its_prose_through_serde() {
        let reason = Reason::keyed(
            "toast.versions.failed",
            "拉取版本清单失败：网络不可用",
            vec![("reason".to_string(), "network unreachable".to_string())],
        );
        let toast = reason_toast(ToastKind::Warn, &reason);

        assert_eq!(toast.text, reason.prose, "text 必须是 prose（不是码）");
        assert_eq!(toast.key.as_deref(), Some("toast.versions.failed"));
        assert_eq!(toast.args, reason.args);

        let json = serde_json::to_string(&toast).expect("序列化");
        let back: Toast = serde_json::from_str(&json).expect("反序列化");
        assert_eq!(back, toast, "serde roundtrip 不许丢 prose / key / args");
        assert_eq!(back.text, "拉取版本清单失败：网络不可用");
    }

    #[test]
    fn a_prose_only_reason_has_no_key() {
        let toast = reason_toast(ToastKind::Error, &Reason::prose("core 给的原文"));
        assert_eq!(toast.text, "core 给的原文");
        assert_eq!(toast.key, None);
        assert!(toast.args.is_empty());
    }

    #[test]
    fn a_code_only_reason_falls_back_to_the_code_itself() {
        let toast = reason_toast(ToastKind::Info, &Reason::code_only("toast.stop.requested"));
        assert_eq!(
            toast.text, "toast.stop.requested",
            "prose 为空时 text 落码本身（与 Toast::keyed 同一条兜底）"
        );
        assert_eq!(toast.key.as_deref(), Some("toast.stop.requested"));
    }
}
