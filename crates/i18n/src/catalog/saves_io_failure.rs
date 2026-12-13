//! M709：写路径的三类可达失败（符号链接 / 目标不在 / 不是目录）与缺参码。
//!
//! 码住在 core：`game::saves::SavesWriteError::code()` / `effective_code()`（`saves.write.*`）与
//! `SavesError::effective_code()`（`saves.path_missing`）。本域只放句子；
//! 模板参数只有用户数据位 `{path}`——中文诊断原文留在 core 的 `prose` / `Display`，不进模板。
//! 两个缺参码的模板**不含 `{path}`**：路径清洗后为空时替换成它们，占位符不会漏出。
//!
//! 三条与 M707 的读路径原因（`saves.symlink` / `saves.not_dir`）分开：写操作的主句已经说了
//! 动词（重命名 / 删除 / 备份），这里只补「那一条路径为什么不行」。
//!
//! 本域**追加在链尾**（`install_failure_entries` 之后），于是 `Key::ALL` 顺序 = 金表顺序
//! （金表只追加不重排）。

macro_rules! saves_io_failure_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── SavesWriteError 的三类可达判据（参数是用户路径）
            SavesWriteSymlink => (
                "{path}: the path is a symbolic link (not followed)",
                "{path}：那个路径是符号链接（不跟随）"
            ),
            SavesWriteNotFound => (
                "{path}: the path is gone",
                "{path}：那个路径已经不在了"
            ),
            SavesWriteNotDir => (
                "{path}: the path is not a directory",
                "{path}：那个路径不是目录"
            ),
            // ── 缺参码（清洗后路径为空；模板不含 {path}）
            SavesWritePathMissing => (
                "The target path is empty or unusable; pick the world again or reopen the folder",
                "目标路径为空或不可用；请重新选择世界（或重新打开文件夹）"
            ),
            SavesPathMissing => (
                "The saves folder path is empty or unusable; reopen the instance and retry",
                "存档目录路径为空或不可用；重新打开实例后再试"
            ),
        } }
    };
}

pub(crate) use saves_io_failure_entries;
