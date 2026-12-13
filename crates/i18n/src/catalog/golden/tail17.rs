//! 金表第十七段：M717 的显式 id 导入两码（模板无占位符）。
//!
//! 顺序 = `catalog.rs` 链尾 `adopt_import_entries` 的声明顺序 = [`super::rows`] 链尾
//! （`tail16` 之后）：`AdoptFailureImportIdConflict` → `AdoptFailureImportRootNotDiscovered`。
//! 与其它段一样**只追加**：重排会让这一整片逐字节断言变红。

pub(super) const ROWS: &[(&str, &str, &str)] = &[
    (
        "AdoptFailureImportIdConflict",
        "That instance id is already bound to a different version or name; remove it or import with another id",
        "这个实例 id 已经绑定了别的版本或名字；请删除它或换一个 id 再导入",
    ),
    (
        "AdoptFailureImportRootNotDiscovered",
        "This game folder is not one of the discovered roots; move it next to the configured .minecraft (or set core.game_home) and retry",
        "这个游戏目录不在已发现的根里；请把它放到配置的 .minecraft 同级（或设置 core.game_home）后重试",
    ),
];
