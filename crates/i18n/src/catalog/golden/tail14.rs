//! 金表第十四段：M709 写路径的三条失败文案（`saves.write.*`）与两个缺参码。
//!
//! 顺序 = `catalog/saves_io_failure.rs` 的声明顺序 = [`super::rows`] 链尾（`tail13` 之后）。
//! 与其它段一样**只追加**：重排会让这一整片逐字节断言变红。

pub(super) const ROWS: &[(&str, &str, &str)] = &[
    (
        "SavesWriteSymlink",
        "{path}: the path is a symbolic link (not followed)",
        "{path}：那个路径是符号链接（不跟随）",
    ),
    (
        "SavesWriteNotFound",
        "{path}: the path is gone",
        "{path}：那个路径已经不在了",
    ),
    (
        "SavesWriteNotDir",
        "{path}: the path is not a directory",
        "{path}：那个路径不是目录",
    ),
    (
        "SavesWritePathMissing",
        "The target path is empty or unusable; pick the world again or reopen the folder",
        "目标路径为空或不可用；请重新选择世界（或重新打开文件夹）",
    ),
    (
        "SavesPathMissing",
        "The saves folder path is empty or unusable; reopen the instance and retry",
        "存档目录路径为空或不可用；重新打开实例后再试",
    ),
];
