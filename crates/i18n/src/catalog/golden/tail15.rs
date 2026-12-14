//! 金表第十五段：M712 四个域的缺参码（`{path}` 清洗后为空时的替身句）。
//!
//! 顺序 = `catalog.rs` 链尾四个独立宏的调用顺序 = [`super::rows`] 链尾（`tail14` 之后）：
//! `launch` → `crash_bundle` → `update` → `pack_import`。与其它段一样**只追加**：重排会让这一整片
//! 逐字节断言变红。

pub(super) const ROWS: &[(&str, &str, &str)] = &[
    (
        "LaunchPathMissing",
        "The launch path is empty or unusable; reopen the instance and retry",
        "启动路径为空或不可用；重新打开实例后再试",
    ),
    (
        "CrashBundlePathMissing",
        "The export path is empty or unusable; pick another folder and retry",
        "导出路径为空或不可用；换个文件夹再试",
    ),
    (
        "UpdatePathMissing",
        "The update path is empty or unusable; retry the update",
        "更新路径为空或不可用；请重试更新",
    ),
    (
        "PackImportPathMissing",
        "The pack baseline path is empty or unusable; this import treats existing files as the user's own.",
        "整合包基线路径为空或不可用，本次按「没有基线」处理：磁盘上已有的同名文件一律算用户自己的。",
    ),
];
