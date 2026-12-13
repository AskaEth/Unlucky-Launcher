//! K6c：诊断包导出失败（core 的 `BundleError` 四码 + M712/M713 缺参码）→ 目录 `Key`。
//!
//! 码定义在 `unlucky_core::launch::crash_bundle::BundleError`；这里只负责「这个码用哪条译文」。
//! 段位与 `m690::TABLE` / `content_failure::TABLE` 同形，由父模块 [`super::table`] 串成一条序列。
//!
//! 这些码不是 Toast 专属：导出失败的句子由 `app::dialog::export` 投影成 `Reason` 后走
//! `render_reason`（与 Toast / 页内红字同一条渲染路），所以接线表放在这里由守卫统一看守。

use unlucky_core::launch::crash_bundle::BundleError;
use unlucky_i18n::Key;

/// 诊断包导出失败（K6c + M712）的接线表。
pub(super) const TABLE: &[(&str, Key)] = &[
    (BundleError::CODE_DIR, Key::CrashBundleDirFailed),
    (BundleError::CODE_PACK, Key::CrashBundlePackFailed),
    (BundleError::CODE_FINALIZE, Key::CrashBundleFinalizeFailed),
    (BundleError::CODE_ENTRY, Key::CrashBundleEntryFailed),
    (BundleError::CODE_PATH_MISSING, Key::CrashBundlePathMissing),
    (
        BundleError::CODE_ENTRY_MISSING,
        Key::CrashBundleEntryMissing,
    ),
];
