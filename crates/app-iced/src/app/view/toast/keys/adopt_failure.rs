//! K8：导入已有版本失败的 **27 条码 → 目录 `Key`**（12 问题 + 13 失败 + 2 缺参码；
//! M717 的两条显式 id 码在 13 条失败里；码的产地是 core 的 `AdoptProblem` / `AdoptError`，
//! 两边的码都是 `pub const ALL_CODES`）。
//!
//! 码本身不在这里定义；presenter 的 `ADOPT_PROBLEM_CODES` / `ADOPT_ERROR_CODES` 是同两组码的
//! 边界视图（集合相等由 `args_guard` 与 `adopt_render` 两条用例守）。认不出的码仍由
//! [`super::render_reason`] 退回 `prose` 并打一行日志。

use unlucky_i18n::Key;

/// 导入失败的码 → 目录 key（顺序 = `catalog/adopt_failure.rs` 的声明顺序）。
pub(super) const TABLE: &[(&str, Key)] = &[
    // ── AdoptProblem 十二类
    ("manifest_missing", Key::AdoptProblemManifestMissing),
    ("version_id_invalid", Key::AdoptProblemVersionIdInvalid),
    ("manifest_unreadable", Key::AdoptProblemManifestUnreadable),
    (
        "manifest_invalid_json",
        Key::AdoptProblemManifestInvalidJson,
    ),
    ("manifest_missing_id", Key::AdoptProblemManifestMissingId),
    ("manifest_id_mismatch", Key::AdoptProblemManifestIdMismatch),
    ("directory_unreadable", Key::AdoptProblemDirectoryUnreadable),
    ("outside_game_root", Key::AdoptProblemOutsideGameRoot),
    ("symlink_unresolvable", Key::AdoptProblemSymlinkUnresolvable),
    ("missing_parent", Key::AdoptProblemMissingParent),
    ("circular_inheritance", Key::AdoptProblemCircularInheritance),
    ("inheritance_invalid", Key::AdoptProblemInheritanceInvalid),
    // ── AdoptError 十一类
    ("adopt_io", Key::AdoptFailureIo),
    ("adopt_version_not_found", Key::AdoptFailureVersionNotFound),
    ("adopt_not_adoptable", Key::AdoptFailureNotAdoptable),
    ("adopt_duplicate_name", Key::AdoptFailureDuplicateName),
    (
        "adopt_already_registered",
        Key::AdoptFailureAlreadyRegistered,
    ),
    ("adopt_target_not_empty", Key::AdoptFailureTargetNotEmpty),
    ("adopt_target_invalid", Key::AdoptFailureTargetInvalid),
    ("adopt_no_free_run_dir", Key::AdoptFailureNoFreeRunDir),
    (
        "adopt_config_surface_unsafe",
        Key::AdoptFailureConfigSurfaceUnsafe,
    ),
    (
        "adopt_write_surface_in_game_tree",
        Key::AdoptFailureWriteSurfaceInGameTree,
    ),
    (
        "adopt_versions_unreadable",
        Key::AdoptFailureVersionsUnreadable,
    ),
    // ── M711 缺参码（用户数据清洗后为空；模板不含占位符）
    ("adopt.problem.path_missing", Key::AdoptProblemPathMissing),
    ("adopt.failure.path_missing", Key::AdoptFailurePathMissing),
    // ── M717 显式 id 导入（模板不含占位符）
    (
        "adopt_import_id_conflict",
        Key::AdoptFailureImportIdConflict,
    ),
    (
        "adopt_import_root_not_discovered",
        Key::AdoptFailureImportRootNotDiscovered,
    ),
];
