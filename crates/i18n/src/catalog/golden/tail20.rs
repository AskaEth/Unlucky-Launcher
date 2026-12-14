//! 金表第二十段：M730 存档写操作的三句可操作文案（`saves.write.boundary` / `conflict` / `too_large`）。
//!
//! 顺序 = `catalog/saves_write_prose.rs` 的声明顺序 = [`super::rows`] 链尾（`tail19` 之后）。
//! 与其它段一样**只追加**：重排会让这一整片逐字节断言变红。

pub(super) const ROWS: &[(&str, &str, &str)] = &[
    (
        "SavesWriteBoundary",
        "The path is outside the saves folder or resolves to another directory; pick the world from the list again: {path}",
        "路径落在 saves/ 之外（或解析到了别的目录）；请从列表里重新选世界：{path}",
    ),
    (
        "SavesWriteConflict",
        "A world or backup with that name already exists; pick a different name or destination: {path}",
        "同名世界（或同名备份）已存在；请换一个名字或落点：{path}",
    ),
    (
        "SavesWriteTooLarge",
        "The world is too large for a single zip (entry count or size limit); back it up in parts, or copy the folder with a file manager: {path}",
        "这个世界太大，一个 zip 装不下（条目数或体积超限）；请分批备份，或用文件管理器直接复制：{path}",
    ),
];
