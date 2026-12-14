//! M730：存档写操作里**可操作**的三句（越界 / 同名 / 太大）。
//!
//! 码住在 core：`game::saves::SavesWriteError::code()`（`saves.write.boundary` /
//! `saves.write.conflict` / `saves.write.too_large`）。M709 把三类可达判据（符号链接 / 目标
//! 不在 / 不是目录）键化之后，这三类仍走通用的 `saves.failure.fs`，括号里只有 slug；M730 给
//! 每一类补一句**告诉用户下一步怎么做**的完整句。
//!
//! 模板参数只有用户数据位 `{path}`——中文诊断原文留在 core 的 `prose` / `Display`，
//! 旧 `{path}：{reason}` 口径不再用于这三类。三个 Key 追加在本域链尾（`content_link_entries`
//! 之后），金表只追加不重排。

macro_rules! saves_write_prose_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── SavesWriteError 的三类可操作失败（参数是用户路径）
            SavesWriteBoundary => (
                "The path is outside the saves folder or resolves to another directory; pick the world from the list again: {path}",
                "路径落在 saves/ 之外（或解析到了别的目录）；请从列表里重新选世界：{path}"
            ),
            SavesWriteConflict => (
                "A world or backup with that name already exists; pick a different name or destination: {path}",
                "同名世界（或同名备份）已存在；请换一个名字或落点：{path}"
            ),
            SavesWriteTooLarge => (
                "The world is too large for a single zip (entry count or size limit); back it up in parts, or copy the folder with a file manager: {path}",
                "这个世界太大，一个 zip 装不下（条目数或体积超限）；请分批备份，或用文件管理器直接复制：{path}"
            ),
        } }
    };
}

pub(crate) use saves_write_prose_entries;
