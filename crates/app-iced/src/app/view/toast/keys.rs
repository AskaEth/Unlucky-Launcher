//! **稳定码 → 目录 `Key`** 的接线表（M475）。
//!
//! ## 为什么需要这张表
//!
//! `unlucky_i18n::Key` 过不了进程边界（`i18n` 零依赖，不 derive `Serialize`），所以 presenter 那
//! 一侧只能给**字符串**（`crates/presenter/src/toast.rs` 的四条 `*_CODE`）。这张表是那些字符串
//! 在 UI 侧唯一的落点——与 `diagnose_keys_from_cause`（`cause_key` 字符串 → `DiagnoseKeys`）同一
//! 手法：一张显式表，而不是「拿变体名当协议」。
//!
//! ## 认不出会怎样
//!
//! [`of`] 返回 `None` ⇒ [`super::wording_of`] 退回 `Toast::text`（老事件 / 老 JSONL 的真实输入，
//! 那时没有 `key` 这个字段）。**不画空白胶囊**，也不静默画 `⟪missing:…⟫`：`text` 就是那一刻的
//! 全部真相，而新事件把 `text` 写成码本身（见 `Toast::keyed`）。
//!
//! ## 抓得住什么 / 抓不住什么
//!
//! - **抓得住**：表里每一条码在两套语言里都有译文（`toast::tests::every_code_in_the_table_has_translations`
//!   逐条 `render` 一遍，缺译会拿到 `⟪missing:…⟫`）；presenter 的四条 `*_CODE` 全都在这张表里
//!   （同一条用例逐个常量查）。
//! - **抓不住**：presenter 明天**新增**一条码而忘了来这里加行——那条会退回 `text`（画码本身），
//!   界面上看得出丑，但没有任何编译器或用例能替它报错（两边没有共享的类型）。

use unlucky_i18n::Key;
use unlucky_presenter::toast::{
    CRASH_IMPORTED_CODE, CRASH_NOT_FOUND_CODE, CRASH_NO_FINDING_CODE, CRASH_READ_FAILED_CODE,
};

/// 全部接线：`(稳定码, 目录 key)`。
///
/// 码本身**不在这里定义**（它在 presenter 的 `toast.rs`，与发事件那一侧同一个常量）——这张表只
/// 负责「这个码用哪条译文」。
pub(super) const TABLE: &[(&str, Key)] = &[
    (CRASH_NOT_FOUND_CODE, Key::LogsCrashNotFound),
    (CRASH_READ_FAILED_CODE, Key::LogsCrashReadFailed),
    (CRASH_NO_FINDING_CODE, Key::LogsCrashNoFinding),
    (CRASH_IMPORTED_CODE, Key::LogsCrashImported),
];

/// 码 → 目录 key；表里没有就是 `None`（调用方退回 `Toast::text`）。
pub(super) fn of(code: &str) -> Option<Key> {
    TABLE
        .iter()
        .find(|(name, _)| *name == code)
        .map(|(_, key)| *key)
}
