//! M707：本地 Mod 读写失败（`dto::MODS_ERROR_CODES`）与存档目录原因
//! （`dto::SAVES_DIR_REASON_CODES`）→ 目录 `Key`；M709 追加写路径三类（`SAVES_WRITE_REASON_CODES`）；
//! M730 追加越界 / 同名 / 太大三句（码住在 core，`dto` 只把数组一起导出）。
//!
//! 段位与 `java_failure::TABLE` / `m690::TABLE` 同形，由父模块 [`super::table`] 串成一条序列。

use unlucky_core::game::saves::SavesWriteError;
use unlucky_i18n::Key;
use unlucky_presenter::dto::{
    MODS_COLLISION_CODE, MODS_DIR_MISSING_CODE, MODS_DIR_UNUSABLE_CODE, MODS_FILE_MISSING_CODE,
    MODS_NOT_A_REGULAR_FILE_CODE, MODS_NOT_FOUND_CODE, MODS_RENAME_CODE, MODS_UNSAFE_NAME_CODE,
    SAVES_DIR_NOT_DIR_CODE, SAVES_DIR_SYMLINK_CODE, SAVES_PATH_MISSING_CODE,
    SAVES_WRITE_NOT_DIR_CODE, SAVES_WRITE_NOT_FOUND_CODE, SAVES_WRITE_PATH_MISSING_CODE,
    SAVES_WRITE_SYMLINK_CODE,
};

/// Mod 读写失败 8 条（含 M711 两缺参码）+ 存档目录原因 2 条 + 写路径六类（顺序 = 三个目录文件）。
pub(super) const TABLE: &[(&str, Key)] = &[
    (MODS_UNSAFE_NAME_CODE, Key::ModsUnsafeName),
    (MODS_DIR_UNUSABLE_CODE, Key::ModsDirUnusable),
    (MODS_NOT_FOUND_CODE, Key::ModsNotFound),
    (MODS_NOT_A_REGULAR_FILE_CODE, Key::ModsNotARegularFile),
    (MODS_COLLISION_CODE, Key::ModsCollision),
    (MODS_RENAME_CODE, Key::ModsRename),
    (MODS_FILE_MISSING_CODE, Key::ModsFileMissing),
    (MODS_DIR_MISSING_CODE, Key::ModsDirMissing),
    (SAVES_DIR_SYMLINK_CODE, Key::SavesSymlink),
    (SAVES_DIR_NOT_DIR_CODE, Key::SavesNotDir),
    (SAVES_PATH_MISSING_CODE, Key::SavesPathMissing),
    (SAVES_WRITE_SYMLINK_CODE, Key::SavesWriteSymlink),
    (SAVES_WRITE_NOT_FOUND_CODE, Key::SavesWriteNotFound),
    (SAVES_WRITE_NOT_DIR_CODE, Key::SavesWriteNotDir),
    (SavesWriteError::CODE_BOUNDARY, Key::SavesWriteBoundary),
    (SavesWriteError::CODE_CONFLICT, Key::SavesWriteConflict),
    (SavesWriteError::CODE_TOO_LARGE, Key::SavesWriteTooLarge),
    (SAVES_WRITE_PATH_MISSING_CODE, Key::SavesWritePathMissing),
];
