//! M707：本地 Mod 读写失败的**稳定码**（`core::addon::mods::ModError` 的边界视图）。
//!
//! 码的产地是 core：`ModError::code()` 与这里的常量逐条相等（下面的用例钉住）。本表存在只为
//! 让 app-iced 侧的接线表 / 夹具能按**集合**遍历——`unlucky_i18n::Key` 过不了进程边界，
//! UI 只能认字符串码。
//!
//! | 码 | 参数 |
//! |---|---|
//! | [`MODS_UNSAFE_NAME_CODE`] | `{file}` |
//! | [`MODS_DIR_UNUSABLE_CODE`] | `{dir}` |
//! | [`MODS_NOT_FOUND_CODE`] | `{file}` `{dir}` |
//! | [`MODS_NOT_A_REGULAR_FILE_CODE`] | `{file}` |
//! | [`MODS_COLLISION_CODE`] | `{file}` `{path}` |
//! | [`MODS_RENAME_CODE`] | `{file}` |
//! | [`MODS_FILE_MISSING_CODE`] | 无 | 文件名清洗后为空（M711） |
//! | [`MODS_DIR_MISSING_CODE`] | 无 | 目录 / 路径清洗后为空（M711） |
//!
//! 参数只有文件名 / 目录 / 路径：它们是用户数据（允许 CJK，见 core 的
//! `is_user_data_arg_value`）；人读原因（`detail`）留在 `prose` / 日志里，不进模板。

use unlucky_core::addon::mods::ModError;

/// 文件名不可用于启停。
pub const MODS_UNSAFE_NAME_CODE: &str = ModError::CODE_UNSAFE_NAME;
/// `mods/` 目录不可用。
pub const MODS_DIR_UNUSABLE_CODE: &str = ModError::CODE_DIR_UNUSABLE;
/// 文件不在 `mods/` 里。
pub const MODS_NOT_FOUND_CODE: &str = ModError::CODE_NOT_FOUND;
/// 目标不是普通文件。
pub const MODS_NOT_A_REGULAR_FILE_CODE: &str = ModError::CODE_NOT_A_REGULAR_FILE;
/// 目标名字已被占用（不覆盖）。
pub const MODS_COLLISION_CODE: &str = ModError::CODE_COLLISION;
/// 改名失败。
pub const MODS_RENAME_CODE: &str = ModError::CODE_RENAME;
/// 文件名为空或不可用（模板不含 `{file}`）。
pub const MODS_FILE_MISSING_CODE: &str = ModError::CODE_FILE_MISSING;
/// 目录 / 路径为空或不可用（模板不含 `{dir}` / `{path}`）。
pub const MODS_DIR_MISSING_CODE: &str = ModError::CODE_DIR_MISSING;

/// 全部 Mod 失败码（顺序 = `catalog/mods_saves_failure.rs` 的声明顺序）。
pub const MODS_ERROR_CODES: &[&str] = &[
    MODS_UNSAFE_NAME_CODE,
    MODS_DIR_UNUSABLE_CODE,
    MODS_NOT_FOUND_CODE,
    MODS_NOT_A_REGULAR_FILE_CODE,
    MODS_COLLISION_CODE,
    MODS_RENAME_CODE,
    MODS_FILE_MISSING_CODE,
    MODS_DIR_MISSING_CODE,
];

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// 常量表与 core 的 `ModError::code()` 逐条相等（六个变体一个都不能少）。
    #[test]
    fn every_code_matches_the_core_variant() {
        let cases = [
            (
                ModError::UnsafeName {
                    file: "a.jar".into(),
                    detail: String::new(),
                },
                MODS_UNSAFE_NAME_CODE,
            ),
            (
                ModError::ModsDirUnusable {
                    dir: PathBuf::from("m"),
                    detail: String::new(),
                },
                MODS_DIR_UNUSABLE_CODE,
            ),
            (
                ModError::NotFound {
                    file: "a.jar".into(),
                    dir: PathBuf::from("m"),
                },
                MODS_NOT_FOUND_CODE,
            ),
            (
                ModError::NotARegularFile {
                    file: "a.jar".into(),
                    detail: String::new(),
                },
                MODS_NOT_A_REGULAR_FILE_CODE,
            ),
            (
                ModError::Collision {
                    file: "a.jar".into(),
                    target: "a.jar.disabled".into(),
                    dir: PathBuf::from("m"),
                },
                MODS_COLLISION_CODE,
            ),
            (
                ModError::Rename {
                    file: "a.jar".into(),
                    target: "a.jar.disabled".into(),
                    detail: String::new(),
                },
                MODS_RENAME_CODE,
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(error.code(), expected);
        }
        assert_eq!(
            ModError::CODE_FILE_MISSING,
            MODS_FILE_MISSING_CODE,
            "文件名缺参码与 core 常量逐条相等"
        );
        assert_eq!(
            ModError::CODE_DIR_MISSING,
            MODS_DIR_MISSING_CODE,
            "目录缺参码与 core 常量逐条相等"
        );
        assert_eq!(MODS_ERROR_CODES.len(), 8, "六类变体 + 两条缺参码");
    }

    #[test]
    fn every_code_is_ascii_and_unique() {
        for code in MODS_ERROR_CODES {
            assert!(code.is_ascii() && code.starts_with("mods."), "{code}");
        }
        let mut sorted = MODS_ERROR_CODES.to_vec();
        let count = sorted.len();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), count, "码表里有重复项");
    }
}
