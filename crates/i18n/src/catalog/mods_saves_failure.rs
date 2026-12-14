//! M707：本地 Mod 读写失败（6 条）与存档目录不可用的两条可达原因（2 条）；M711 追加
//! Mod 的文件名 / 目录缺参码（2 条）。
//!
//! 码住在 core：`addon::mods::ModError::code()`（`mods.*`）与 `game::saves::SavesError::code()`
//! （`saves.symlink` / `saves.not_dir`）。本域只放句子；模板参数只有用户数据位
//! `{file}` / `{dir}` / `{path}`——人读诊断（OS 原文）留在 `prose` / 日志里，不进模板。
//!
//! 存档的第三条码 `saves.failure.fs`（系统错误 + `{path}` `{reason}`）仍在 `toast_m690.rs`：
//! 它是 M690 的通用诊断模板，不是本单新增的两条中文原因。
//!
//! 本域**追加在链尾**（`java_failure_entries` 之后；M706 的 adopt 域将来插在本域之前），
//! 于是 `Key::ALL` 顺序 = 金表顺序 = 先 main 的全部域，最后本域（金表只追加不重排）。

macro_rules! mods_saves_failure_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── ModError 六类（`error.code()`；参数是用户文件名 / 目录 / 路径）
            ModsUnsafeName => (
                "The mod file name cannot be used for toggling: {file}",
                "模组文件名不可用于启停：{file}"
            ),
            ModsDirUnusable => (
                "The mods folder is not usable: {dir}",
                "mods 目录不可用：{dir}"
            ),
            ModsNotFound => (
                "No such file in the mods folder: {file} ({dir})",
                "mods 目录里没有 {file}（{dir}）"
            ),
            ModsNotARegularFile => (
                "{file} is not a regular file",
                "{file} 不是普通文件"
            ),
            ModsCollision => (
                "{file} cannot be renamed: a file with that name already exists ({path}); not overwriting",
                "{file} 改不成：同名文件已存在（{path}）；不覆盖"
            ),
            ModsRename => (
                "The rename of {file} was refused by the file system",
                "{file} 的改名被文件系统拒绝"
            ),
            // M711：用户数据清洗后为空（模板不含占位符）
            ModsFileMissing => (
                "The mod file name is empty or unusable; pick the file again",
                "模组文件名为空或不可用；请重新选择文件"
            ),
            ModsDirMissing => (
                "The mods folder path is empty or unusable; reopen the instance and try again",
                "mods 目录路径为空或不可用；重新打开实例后再试"
            ),
            // ── SavesError 的两条可达中文原因（`list.rs` 的符号链接 / 非目录）
            SavesSymlink => (
                "{path}: a symbolic link (not followed)",
                "{path}：是符号链接（不跟随）"
            ),
            SavesNotDir => (
                "{path}: not a directory",
                "{path}：不是目录"
            ),
        } }
    };
}

pub(crate) use mods_saves_failure_entries;
