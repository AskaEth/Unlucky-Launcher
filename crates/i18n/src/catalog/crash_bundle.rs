//! 诊断包导出失败（K6c）：`BundleError` 的四条稳定码对应的句子。
//!
//! core 的 `BundleError::code()` 是 ASCII 点分码，`args()` 只给 `{path}` / `{entry}` / `{reason}`；
//! 本域负责「每种语言怎么说」。逻辑上属启动失败弹窗（`logs.rs`），但那个域在链中间——按纪律挂
//! 链尾（金表只追加）。`{reason}` 是语言中立机器串（见 core 的 `io_reason`），所以英文模板干净。

macro_rules! crash_bundle_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // --- 诊断包导出失败（K6c）---
            // 中文写法**刻意与 core 的 Display 旧句不同**（「无法创建」vs「建…失败」）：上屏必须走
            // 本目录的 key，旧 `Display` 只留给日志 / CLI；两者同形会让「原文有没有漏上屏」不可测。
            CrashBundleDirFailed => (
                "Could not create the folder {path}: {reason}",
                "无法创建目录 {path}：{reason}"
            ),
            CrashBundlePackFailed => (
                "Could not create the bundle {path}: {reason}",
                "无法创建诊断包 {path}：{reason}"
            ),
            CrashBundleFinalizeFailed => (
                "Could not finish the bundle: {reason}",
                "诊断包收尾失败：{reason}"
            ),
            CrashBundleEntryFailed => (
                "Could not write {entry} into the bundle: {reason}",
                "无法写入 {entry}：{reason}"
            ),
        } }
    };
}

pub(crate) use crash_bundle_entries;

/// M712：诊断包导出路径清洗后为空时的缺参码。挂装配链链尾（金表只追加）。
macro_rules! crash_pm_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            CrashBundlePathMissing => (
                "The export path is empty or unusable; pick another folder and retry",
                "导出路径为空或不可用；换个文件夹再试"
            ),
        } }
    };
}

pub(crate) use crash_pm_entries;
