//! 设置页「游戏目录 → 额外游戏根」一节的文案（M737）。
//!
//! 逻辑属通用页，但 `catalog/settings/general.rs` 是链中间的域；按只追加纪律挂链尾。

macro_rules! settings_roots_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            SettingsExtraRootsTitle => ("Game folders", "游戏目录"),
            SettingsExtraRootsHint => (
                "Other launchers' game folders are read-only: instances show up in the list but nothing is ever written into them. Add the folder itself (the one containing versions/).",
                "其它启动器的游戏目录是只读的：里面的实例会出现在列表里，但我们不会往那些目录写任何东西。请添加游戏目录本身（含 versions/ 的那一层）。"
            ),
            SettingsExtraRootsEmpty => (
                "No extra game folders yet. Folders next to the configured one are found automatically; add one here when another launcher keeps its .minecraft somewhere else.",
                "还没有额外游戏根。配置根旁边的目录会自动发现；其它启动器把 .minecraft 放在别处时，在这里添加。"
            ),
            SettingsExtraRootsInputLabel => ("Folder path", "目录路径"),
            SettingsExtraRootsPlaceholder => ("D:\\Launchers\\HMCL\\.minecraft", "例：D:\\Launchers\\HMCL\\.minecraft"),
            SettingsExtraRootsAdd => ("Add", "添加"),
            SettingsExtraRootsRemove => ("Remove", "删除"),
            SettingsExtraRootsErrorEmpty => ("Enter a folder path first.", "先填一个目录路径。"),
            SettingsExtraRootsErrorRelative => (
                "Use an absolute path (for example D:\\Launchers\\HMCL\\.minecraft).",
                "请填绝对路径（例如 D:\\Launchers\\HMCL\\.minecraft）。"
            ),
            SettingsExtraRootsErrorMissing => (
                "That folder does not exist. Check the path or create the folder first.",
                "这个目录不存在。检查一下路径，或者先把目录建出来。"
            ),
            SettingsExtraRootsErrorNotDir => (
                "That path is a file, not a folder.",
                "这个路径是一个文件，不是目录。"
            ),
            SettingsExtraRootsErrorDuplicate => (
                "This folder is already in the list.",
                "这个目录已经在列表里了。"
            ),
            SettingsExtraRootsErrorStorage => (
                "Could not save the list. Check that the settings file is writable.",
                "列表没有写进设置文件。检查一下设置文件是否可写。"
            ),
        }}
    };
}

pub(crate) use settings_roots_entries;
