//! K6c + M712：诊断包导出失败（core `BundleError` 四码 + 两个缺参码）的 args 夹具。
//!
//! 从 `args_guard.rs` 拆出（那边已贴 400 行）；判据仍在 [`super::args_guard_extra`]：
//! `{path}` 是用户机器上的路径（可含中文，白名单开），`{entry}` / `{reason}` 必须是语言中立值。

use unlucky_core::launch::crash_bundle::BundleError;

/// 诊断包导出失败四码 + M712/M713 缺参码的真实参数名 + 夹具值。
pub(super) const CRASH_BUNDLE_FIXTURES: &[(&str, &[(&str, &str)])] = &[
    (
        BundleError::CODE_DIR,
        &[
            ("path", "D:/游戏/日志"),
            ("reason", "not a directory (os error 267)"),
        ],
    ),
    (
        BundleError::CODE_PACK,
        &[
            ("path", "D:/ULL/.minecraft/logs/exports/crash.zip"),
            ("reason", "permission denied (os error 5)"),
        ],
    ),
    (
        BundleError::CODE_FINALIZE,
        &[("reason", "invalid Zip archive: bad")],
    ),
    (
        BundleError::CODE_ENTRY,
        &[
            ("entry", "game/latest.log"),
            ("reason", "disk full (os error 112)"),
        ],
    ),
    // M712：缺参码没有参数（模板不含占位符）。
    (BundleError::CODE_PATH_MISSING, &[]),
    // M713：`{entry}` 清洗后为空；模板不含占位符，但 `args()` 仍交 `reason`。
    (
        BundleError::CODE_ENTRY_MISSING,
        &[("reason", "permission denied (os error 5)")],
    ),
];
