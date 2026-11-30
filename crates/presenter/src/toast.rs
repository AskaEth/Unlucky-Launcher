//! Toast 中心：右下角非阻塞提示（下载完成 / 复制成功 / 后台任务结论）。
//!
//! 与模态对话框队列（[`crate::dialogs`]）分开：Toast 不阻塞、不排序、可叠加，
//! 只做「先进先出 + 上限裁剪 + TTL 到期」。UI 侧由 Rust 定时器每帧调用 [`ToastCenter::expire`]。

use serde::{Deserialize, Serialize};

/// Toast 标识。
pub type ToastId = u64;

/// Toast 语义色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToastKind {
    /// 一般信息
    Info,
    /// 成功
    Success,
    /// 警告
    Warn,
    /// 错误
    Error,
}

/// 一条 Toast；`remaining_ms` 由 [`ToastCenter::expire`] 递减。
///
/// ## 两条取文案的路（M475）
///
/// | 字段 | 谁写 | 什么时候用 |
/// |---|---|---|
/// | `key` + `args` | presenter（**字符串稳定码**，见文件末尾那四条 `*_CODE`） | UI 按当前语言从目录现求 |
/// | `text` | presenter 给的原文 | `key` 认不出时**兜底**（老事件 / 老 JSONL 里根本没有 `key`） |
///
/// 两个新字段都带 `#[serde(default)]`：老会话 / 老事件没有它们，反序列化仍然成立，`text` 照旧
/// 原样画出来。**不许**反过来把 `text` 删掉——那条通道承载的是「今天所有已经推出去的事件」。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Toast {
    /// 队列内唯一 id（由 [`ToastCenter::push_request`] 重新编号）
    pub id: ToastId,
    /// 语义色
    pub kind: ToastKind,
    /// presenter 给的原文（兜底；`key` 认不出时画它）
    pub text: String,
    /// 文案的稳定码（`i18n` 的 `Key` 过不了进程边界，这边一律字符串）。`None` = 没有键。
    #[serde(default)]
    pub key: Option<String>,
    /// `key` 指向的模板参数（`{name}` / `{error}` 这类）。
    #[serde(default)]
    pub args: Vec<(String, String)>,
    /// 剩余存活毫秒（0 = 用默认 TTL，入队时补）
    pub remaining_ms: u64,
}

impl Toast {
    /// **只有原文**的一条（没有 key）：今天绝大多数 Toast 走这条——provider 给的中文原文照原样画。
    ///
    /// M475：这个构造函数是为了让构造点不必列全六个字段而加的（`mock.rs` / `host/mod.rs` 这类
    /// 贴 400 行的文件，每处多两行就直接越线）。语义与改造前的字面量逐字段相同。
    #[must_use]
    pub fn text_only(kind: ToastKind, text: impl Into<String>) -> Toast {
        Toast {
            id: 0,
            kind,
            text: text.into(),
            key: None,
            args: Vec::new(),
            remaining_ms: 0,
        }
    }

    /// 带**稳定码**的一条（文案由 UI 按语言现求）。
    ///
    /// `text` 落的是**码本身**，不是中文、也不是空串：码认不出时用户至少看见一个能 grep 的
    /// 稳定串，而不是一张空白胶囊；同时它也不会像中文那样在英文界面里「露馅」。
    #[must_use]
    pub fn keyed(kind: ToastKind, code: &str, args: Vec<(String, String)>) -> Toast {
        Toast {
            id: 0,
            kind,
            text: code.to_string(),
            key: Some(code.to_string()),
            args,
            remaining_ms: 0,
        }
    }
}

// ---------------------------------------------------------------- 稳定码（导入崩溃日志）
//
// 这四个是 `host::logs::analyze_crash_file` 的返回值与 UI 侧接线表
// （`app-iced` 的 `app/view/toast/keys.rs`）之间的**唯一契约**。改一个字符串 = 改一条契约，
// 两侧都要改；漏改的那一侧会退回 `text`（画码本身），不会静默变空白。

/// 导入的日志文件不存在（`{name}` = 调用方给的路径）。
pub const CRASH_NOT_FOUND_CODE: &str = "logs.crash.not_found";
/// 文件读不出来（`{error}` = io 错误原文）。
pub const CRASH_READ_FAILED_CODE: &str = "logs.crash.read_failed";
/// 规则引擎没从这份日志里认出已知问题（无参数）。
pub const CRASH_NO_FINDING_CODE: &str = "logs.crash.no_finding";
/// 导入成功（`{name}` = 日志文件名）。
pub const CRASH_IMPORTED_CODE: &str = "logs.crash.imported";

/// Toast 中心：先进先出，超出上限丢最旧的。
#[derive(Debug)]
pub struct ToastCenter {
    items: Vec<Toast>,
    next_id: ToastId,
    ttl_ms: u64,
}

impl Default for ToastCenter {
    fn default() -> Self {
        Self::new()
    }
}

impl ToastCenter {
    /// 默认 4s 后自动消失。
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            next_id: 0,
            ttl_ms: 4_000,
        }
    }

    /// 同时最多显示的条数。
    pub const MAX_VISIBLE: usize = 4;

    /// 入队一条 Toast。
    pub fn push(&mut self, kind: ToastKind, text: impl Into<String>) -> ToastId {
        self.push_request(Toast {
            id: 0,
            kind,
            text: text.into(),
            key: None,
            args: Vec::new(),
            remaining_ms: 0,
        })
    }

    /// 入队一条已组装好的 Toast（事件通道用）；id 重新编号，`remaining_ms == 0` 视为用默认 TTL。
    pub fn push_request(&mut self, mut toast: Toast) -> ToastId {
        self.next_id += 1;
        toast.id = self.next_id;
        if toast.remaining_ms == 0 {
            toast.remaining_ms = self.ttl_ms;
        }
        let id = toast.id;
        self.items.push(toast);
        while self.items.len() > Self::MAX_VISIBLE {
            self.items.remove(0);
        }
        id
    }

    /// 当前显示列表（UI 模型来源）。
    pub fn items(&self) -> &[Toast] {
        &self.items
    }

    /// 手动关闭（点了关闭按钮）。
    pub fn dismiss(&mut self, id: ToastId) -> bool {
        if let Some(at) = self.items.iter().position(|toast| toast.id == id) {
            self.items.remove(at);
            true
        } else {
            false
        }
    }

    /// 时间推进：移除到期 Toast。
    pub fn expire(&mut self, elapsed_ms: u64) {
        for toast in &mut self.items {
            toast.remaining_ms = toast.remaining_ms.saturating_sub(elapsed_ms);
        }
        self.items.retain(|toast| toast.remaining_ms > 0);
    }

    /// 当前条数。
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// 是否没有 Toast。
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{ToastCenter, ToastKind};

    #[test]
    fn toasts_expire_and_cap_the_stack() {
        let mut center = ToastCenter::new();
        center.push(ToastKind::Info, "a");
        center.push(ToastKind::Info, "b");
        assert_eq!(center.len(), 2);

        for i in 0..10 {
            center.push(ToastKind::Success, format!("t{i}"));
        }
        assert_eq!(center.len(), ToastCenter::MAX_VISIBLE);

        center.expire(3_000);
        assert_eq!(center.len(), ToastCenter::MAX_VISIBLE);
        center.expire(1_001);
        assert!(center.is_empty());
    }

    #[test]
    fn dismiss_removes_one_toast() {
        let mut center = ToastCenter::new();
        let first = center.push(ToastKind::Info, "a");
        center.push(ToastKind::Warn, "b");
        assert!(center.dismiss(first));
        assert!(!center.dismiss(first));
        assert_eq!(center.len(), 1);
    }
}
