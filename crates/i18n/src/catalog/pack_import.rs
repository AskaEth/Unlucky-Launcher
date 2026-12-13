//! M692 + M712：整合包导入的**告警 / 致命失败**原因句（`dto::pack::import_reasons` 的 19 条码）。
//!
//! ## 为什么挂链尾
//!
//! `catalog.rs` 已贴 400 行硬线，而导入域（`pack_host` / `pack_java` / `pack_processor`）都在链
//! 中间；按拆分纪律，新域**只追加在链尾**（`content_failure_entries` 之后），金表只追加不重排。
//!
//! ## 一句话一条码
//!
//! 改前这些失败画的是 core 的中文原话（`ImportIssue.message` / `ImportError.message` 原文直画，
//! M689 的判定表）。现在按**失败类别**各给一条完整原因句：不把中文散文塞进参数，也不在模板外面
//! 再拼前缀。参数只有用户机器上的路径（`{path}` / `{target}`）与宿主侧细节（`{detail}`）。
//!
//! 十类致命失败各占两条 key：`PackFatalLabel*` 是「大类名」，`PackFatal*` 是「具体是什么」——
//! 界面那一块本来就是三行（标题 / 大类名 / 细节），只键化其中一行会让英文界面剩下的那行仍是中文。
//!
//! 码的产地是 core（`ImportErrorKind` / `BaselineError` / `BindFailure`）与 presenter 的宿主侧
//! 那一族；本文件只放译文。顺序与 `IMPORT_ISSUE_REASON_CODES` / `IMPORT_FATAL_REASON_CODES` /
//! 接线表 / 夹具一致；新增时**只追加**。

macro_rules! pack_import_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // --- M692：告警 / 注记（基线 + 实例绑定）
            PackImportIssueBaselineUnreadable => (
                "The pack baseline at {path} could not be read; this import treats existing files as the user's own.",
                "整合包基线读不出来（{path}），本次按「没有基线」处理：磁盘上已有的同名文件一律算用户自己的。"
            ),
            PackImportIssueBaselinePackMismatch => (
                "The pack baseline belongs to a different pack; this import treats existing files as the user's own.",
                "整合包基线属于另一个整合包，本次按「没有基线」处理：磁盘上已有的同名文件一律算用户自己的。"
            ),
            PackImportIssueInstanceBound => (
                "The instance's run directory now points at {target}.",
                "实例的运行目录已指向 {target}。"
            ),
            PackImportIssueInstanceBindingFailed => (
                "The instance was registered, but its run directory could not be pointed at {target}; point it there before launching.",
                "实例已登记，但没能把运行目录指到 {target}；启动前请手动指过去。"
            ),
            // --- M692：core 致命失败（pack_* 六类）
            PackFatalLabelUnsupported => (
                "Unsupported pack format",
                "格式不支持"
            ),
            PackFatalUnsupported => (
                "The launcher does not recognise this pack format.",
                "启动器认不出这个整合包的格式。"
            ),
            PackFatalLabelMetadata => (
                "Broken manifest",
                "清单损坏"
            ),
            PackFatalMetadata => (
                "The pack manifest is missing or malformed.",
                "整合包清单缺失或损坏。"
            ),
            PackFatalLabelTraversal => (
                "Path traversal",
                "路径穿越"
            ),
            PackFatalTraversal => (
                "The pack contains a path that escapes the instance directory.",
                "包里有一条会跳出实例目录的路径。"
            ),
            PackFatalLabelSymlink => (
                "Symlink entry",
                "符号链接条目"
            ),
            PackFatalSymlink => (
                "The pack contains a symbolic link entry.",
                "包里含符号链接条目。"
            ),
            PackFatalLabelLimits => (
                "Safety limit exceeded",
                "超出安全限额"
            ),
            PackFatalLimits => (
                "The pack exceeds the launcher's safety limits.",
                "这个包超出了启动器的安全限额。"
            ),
            PackFatalLabelIo => (
                "Local I/O failure",
                "本地 IO 失败"
            ),
            PackFatalIo => (
                "The launcher could not read or write a local file.",
                "启动器读写本地文件失败。"
            ),
            // --- M692：导入独有的致命失败（import_* 四类）
            PackFatalLabelIntegrity => (
                "Content does not match the manifest",
                "内容与清单不符"
            ),
            PackFatalIntegrity => (
                "A downloaded file does not match the hash declared in the manifest.",
                "下载到的文件与清单声明的哈希不符。"
            ),
            PackFatalLabelFetch => (
                "Remote fetch failed",
                "远端补全失败"
            ),
            PackFatalFetch => (
                "A required file could not be fetched from the network.",
                "有一个必需文件没能从网上补全。"
            ),
            PackFatalLabelLoader => (
                "Missing loader information",
                "加载器信息不足"
            ),
            PackFatalLoader => (
                "The manifest does not say enough to install its mod loader.",
                "清单里的加载器信息不足以完成安装。"
            ),
            PackFatalLabelInstance => (
                "Instance registration failed",
                "实例登记失败"
            ),
            PackFatalInstance => (
                "The instance could not be registered.",
                "实例没能登记成功。"
            ),
        } }
    };
}

pub(crate) use pack_import_entries;

/// M712：基线 `{path}` 清洗后为空时的缺参码（`PackImportIssueBaselineUnreadable` 的替身句）。
/// 挂装配链链尾（本域在链中间，追加进上面的宏会平移 `Key::ALL`）。
macro_rules! pack_pm_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            PackImportPathMissing => (
                "The pack baseline path is empty or unusable; this import treats existing files as the user's own.",
                "整合包基线路径为空或不可用，本次按「没有基线」处理：磁盘上已有的同名文件一律算用户自己的。"
            ),
        } }
    };
}

pub(crate) use pack_pm_entries;
