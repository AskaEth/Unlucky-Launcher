//! 金表第十二段：M707 的 **10 条**文案（Mod 读写失败 6 + 存档目录原因 2 + M711 两条缺参码）。
//!
//! 顺序 = `catalog/mods_saves_failure.rs` 的声明顺序 = [`super::rows`] 链尾（`tail10` 之后）。
//! 并行分支 M706 的 adopt 段（`tail11`）预计插在 `tail10` 与本段之间；合并时保持
//! `… → tail10 → tail11 → tail12` 即可，本段内容与顺序不变。
//!
//! 与其它段一样**只追加**：重排会让这一整片逐字节断言变红。

pub(super) const ROWS: &[(&str, &str, &str)] = &[
    (
        "ModsUnsafeName",
        "The mod file name cannot be used for toggling: {file}",
        "模组文件名不可用于启停：{file}",
    ),
    (
        "ModsDirUnusable",
        "The mods folder is not usable: {dir}",
        "mods 目录不可用：{dir}",
    ),
    (
        "ModsNotFound",
        "No such file in the mods folder: {file} ({dir})",
        "mods 目录里没有 {file}（{dir}）",
    ),
    (
        "ModsNotARegularFile",
        "{file} is not a regular file",
        "{file} 不是普通文件",
    ),
    (
        "ModsCollision",
        "{file} cannot be renamed: a file with that name already exists ({path}); not overwriting",
        "{file} 改不成：同名文件已存在（{path}）；不覆盖",
    ),
    (
        "ModsRename",
        "The rename of {file} was refused by the file system",
        "{file} 的改名被文件系统拒绝",
    ),
    (
        "ModsFileMissing",
        "The mod file name is empty or unusable; pick the file again",
        "模组文件名为空或不可用；请重新选择文件",
    ),
    (
        "ModsDirMissing",
        "The mods folder path is empty or unusable; reopen the instance and try again",
        "mods 目录路径为空或不可用；重新打开实例后再试",
    ),
    (
        "SavesSymlink",
        "{path}: a symbolic link (not followed)",
        "{path}：是符号链接（不跟随）",
    ),
    ("SavesNotDir", "{path}: not a directory", "{path}：不是目录"),
];
