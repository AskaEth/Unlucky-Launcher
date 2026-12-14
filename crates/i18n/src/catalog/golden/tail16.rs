//! 金表第十六段：M713 的字段级缺参码（`{program}` / `{log_path}` / `{entry}` 清洗后为空）。
//!
//! 顺序 = `catalog.rs` 链尾 `field_missing_entries` 的声明顺序 = [`super::rows`] 链尾
//! （`tail15` 之后）：`LaunchProgramMissing` → `LaunchLogMissing` → `CrashBundleEntryMissing`。
//! 与其它段一样**只追加**：重排会让这一整片逐字节断言变红。

pub(super) const ROWS: &[(&str, &str, &str)] = &[
    (
        "LaunchProgramMissing",
        "The launcher executable path is empty or unusable; reopen the instance and retry",
        "启动程序路径为空或不可用；重新打开实例后再试",
    ),
    (
        "LaunchLogMissing",
        "The session log path is empty or unusable; reopen the instance and retry",
        "会话日志路径为空或不可用；重新打开实例后再试",
    ),
    (
        "CrashBundleEntryMissing",
        "The bundle entry name is empty or unusable; retry the export",
        "诊断包条目名为空或不可用；重新导出再试",
    ),
];
