//! M707：本地 Mod 读写失败（8 码，含 M711 两缺参码）+ 存档目录原因（2 码）的 args 夹具；
//! M709 追加写路径三类与两个缺参码；M730 再追加越界 / 同名 / 太大三句（码取自 core）。
//!
//! 判据仍在 [`super::args_guard_extra`]（逐码覆盖 + En 无 CJK + 占位符填全）。
//! 夹具值口径：`{file}` / `{dir}` / `{path}` 是用户数据位；这里只放语言中立样本，
//! 「中文文件名放行 / 中文诊断参数被拒」由 [`super::args_guard_extra`] 的反例用例守。

use unlucky_core::game::saves::SavesWriteError;
use unlucky_presenter::dto::{
    MODS_COLLISION_CODE, MODS_DIR_MISSING_CODE, MODS_DIR_UNUSABLE_CODE, MODS_FILE_MISSING_CODE,
    MODS_NOT_A_REGULAR_FILE_CODE, MODS_NOT_FOUND_CODE, MODS_RENAME_CODE, MODS_UNSAFE_NAME_CODE,
    SAVES_DIR_NOT_DIR_CODE, SAVES_DIR_SYMLINK_CODE, SAVES_PATH_MISSING_CODE,
    SAVES_WRITE_NOT_DIR_CODE, SAVES_WRITE_NOT_FOUND_CODE, SAVES_WRITE_PATH_MISSING_CODE,
    SAVES_WRITE_SYMLINK_CODE,
};

/// 每个码的**真实参数名 + 夹具值**（顺序同两个目录文件）。
pub(crate) const MODS_SAVES_FIXTURES: &[(&str, &[(&str, &str)])] = &[
    (MODS_UNSAFE_NAME_CODE, &[("file", "sodium.jar")]),
    (MODS_DIR_UNUSABLE_CODE, &[("dir", "D:/ULL/run/mods")]),
    (
        MODS_NOT_FOUND_CODE,
        &[("file", "sodium.jar"), ("dir", "D:/ULL/run/mods")],
    ),
    (MODS_NOT_A_REGULAR_FILE_CODE, &[("file", "config")]),
    (
        MODS_COLLISION_CODE,
        &[
            ("file", "sodium.jar"),
            ("path", "D:/ULL/run/mods/sodium.jar.disabled"),
        ],
    ),
    (MODS_RENAME_CODE, &[("file", "sodium.jar")]),
    (MODS_FILE_MISSING_CODE, &[]),
    (MODS_DIR_MISSING_CODE, &[]),
    (SAVES_DIR_SYMLINK_CODE, &[("path", "D:/ULL/run/saves")]),
    (SAVES_DIR_NOT_DIR_CODE, &[("path", "D:/ULL/run/saves")]),
    (SAVES_PATH_MISSING_CODE, &[]),
    (SAVES_WRITE_SYMLINK_CODE, &[("path", "D:/ULL/run/saves/x")]),
    (
        SAVES_WRITE_NOT_FOUND_CODE,
        &[("path", "D:/ULL/run/saves/x")],
    ),
    (SAVES_WRITE_NOT_DIR_CODE, &[("path", "D:/ULL/run/saves/x")]),
    (
        SavesWriteError::CODE_BOUNDARY,
        &[("path", "D:/ULL/run/saves/x")],
    ),
    (
        SavesWriteError::CODE_CONFLICT,
        &[("path", "D:/ULL/run/saves/x")],
    ),
    (
        SavesWriteError::CODE_TOO_LARGE,
        &[("path", "D:/ULL/run/saves/x")],
    ),
    (SAVES_WRITE_PATH_MISSING_CODE, &[]),
];
