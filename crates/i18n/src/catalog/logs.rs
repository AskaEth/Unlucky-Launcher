//! 日志页文案（M95）。
//!
//! 日志页的**界面文案**（标题 / 按钮 / 分组名 / 空态）。诊断结论的正文不在这里：
//! 那是规则表 `rules.d/*.yaml` 的输出（数据），见 `pages/logs/diagnostic.rs` 的模块文档。
//!
//! `LogsStatus` 是**模板**：中英差别落在分隔符上（中文用全角竖线——`·` 是外来符号，
//! 中文正文里偏挤；这也让「中文目录必须与英文不同」这条守卫成立，不是为过测试硬造差异）。
//!
//! 域文件的形状见 [`crate::catalog`] 的「域装配」一节。

macro_rules! logs_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // --- logs page (M95) ---
            LogsSubtitleIdle => ("Nothing is running right now", "当前没有运行中的实例"),
            LogsStatus => ("{instance} · {when} · {outcome}", "{instance}｜{when}｜{outcome}"),
            LogsOpenFolder => ("Open folder", "打开目录"),
            LogsClear => ("Clear", "清空"),
            LogsOutputTitle => ("OUTPUT", "输出"),
            LogsDiagnosisTitle => ("DIAGNOSIS", "诊断"),
            // 分组头按**真严重度**（M394）：档位取自 core 规则表的 `severity`。
            // 英文用 NOTICE 而不是 INFO：同一屏的日志行等级里已经有一档叫 INFO，两个 INFO 并排
            // 会让人以为分组头在说日志等级；中文「提示」与它对应（不是「错误」——「错误」也已被
            // 日志行等级占用，而这一档说的是「这条结论有多严重」，不是「这行日志是不是错误」）。
            LogsSeverityCritical => ("CRITICAL", "严重"),
            LogsSeverityWarning => ("WARNING", "警告"),
            LogsSeverityInfo => ("NOTICE", "提示"),
            LogsSubtitleLive => ("Running now — logs stream as they arrive", "正在运行 — 日志实时滚动"),
            LogsConfidence => ("Confidence {percent}%", "置信度 {percent}%"),
            LogsSuggestedFix => ("Suggested fix", "建议动作"),
            LogsSummaryLabel => ("One-line summary", "一行摘要"),
            LogsCopySummary => ("Copy summary", "复制摘要"),
            LogsEmptyTitle => ("No output yet", "还没有输出"),
            LogsEmptyBody => (
                "Logs stream here while the launcher or the game is running. Pick an instance and start it to see the first lines.",
                "启动器或游戏运行时，日志会实时出现在这里。选择一个实例并启动，就能看到第一批日志。"
            ),
            LogsEmptyAction => ("Choose an instance", "选择实例"),
            // --- 会话选择器（M453）---
            // 标题与 `OUTPUT` / `DIAGNOSIS` 同档（`LabelMedium` 大写）：它是**这一页的第三块卡**，
            // 不是页头的一部分。
            LogsSessionsTitle => ("SESSIONS", "会话"),
            LogsSessionsEmpty => (
                "Finished runs are listed here, one row each — nothing has finished yet.",
                "跑完的每一场都会列在这里，一行一场——目前还没有。"
            ),
            LogsSessionsRefresh => ("Refresh", "刷新"),
            // M462：「回到实时那一场」的入口。写「回到实时」而不是「退出历史」：用户要的是
            // 「回到还在跑的那一局」，不是「关掉一个模式」。
            // M672 产品裁决④：多场可选时回的是**最近启动**的仍在跑场，文案把规则写出来。
            LogsBackToLive => ("Back to live (most recent run)", "回到实时（最近启动的那场）"),
            // M465：把**别人给的**崩溃日志 / `hs_err` 文件选进来分析（系统文件选择框）。
            // 写「导入崩溃日志」而不是「导入」：实例页的「导入」是「导入已有版本」（M223），
            // 日志页上光一个「导入」会被读成「导入日志目录」。这句同时当对话框标题用。
            LogsImportCrash => ("Import crash log", "导入崩溃日志"),
            // M465：Linux 上两套对话框后端都没有时的提示。说「这台机器缺什么」而不是「你点错了」——
            // 用户没有做错任何事，是运行环境缺一个包；括号里给出能自己解决的下一步。
            LogsPickerUnavailable => (
                "This system has no file picker backend: install xdg-desktop-portal or zenity, then try again.",
                "这台机器没有文件选择框后端：请先安装 xdg-desktop-portal 或 zenity，再试一次。"
            ),
            // --- 启动失败弹窗（M187）---
            CrashDialogTitleFailed => ("Launch failed", "启动失败"),
            CrashDialogTitleCrashed => ("The game crashed", "游戏崩溃"),
            CrashDialogExitCode => ("Exit code {code}", "退出码 {code}"),
            CrashDialogStartedThenDied => ("The game process started, then exited abnormally.", "游戏进程起来了，随后异常退出。"),
            CrashDialogSilentFailure => ("The game exited with code 0 but never really started.", "游戏以退出码 0 结束，但并没有真正起来。"),
            CrashDialogStageReason => ("It failed before the game could start: {stage}", "游戏还没起来就失败了：{stage}"),
            CrashDialogCrashReportFound => ("The game wrote a crash report — the details are below.", "游戏写出了崩溃报告，详见下方说明。"),
            CrashDialogNoGameLog => ("No crash report this time: the game stopped before it could write one. The last lines the launcher captured are below.", "这次没有生成崩溃报告：游戏还没来得及写就停了。下面是启动器捕获的最后若干行。"),
            CrashDialogNoLogAtAll => ("No crash report and no captured output. Most likely: missing Java, not enough memory, wrong launch arguments, or missing libraries.", "既没有崩溃报告，也没有捕获到输出。最可能的原因：缺少 Java、内存不足、启动参数错误、或库文件缺失。"),
            CrashDialogShowDetail => ("Show crash details", "展开崩溃说明"),
            CrashDialogHideDetail => ("Hide crash details", "收起崩溃说明"),
            CrashDialogLauncherLogs => ("Launcher logs", "启动器日志"),
            CrashDialogSessionLog => ("This session", "本次会话"),
            CrashDialogGameLog => ("Game latest.log", "游戏 latest.log"),
            CrashDialogCrashReports => ("Crash reports", "崩溃报告目录"),
            CrashDialogCapturedTail => ("CAPTURED OUTPUT (last {count} lines)", "捕获输出（最后 {count} 行）"),
            CrashDialogExport => ("Export report bundle", "导出诊断包"),
            CrashDialogOpenFolder => ("Open log folder", "打开日志文件夹"),
            CrashDialogCopyPaths => ("Copy file paths", "复制文件路径"),
            CrashDialogClose => ("Close", "关闭"),
            CrashDialogCopied => ("File paths copied to the clipboard", "文件路径已复制到剪贴板"),
            CrashDialogExportDone => ("Exported {bytes} bytes to {path}", "已导出 {bytes} 字节到 {path}"),
            CrashDialogExportFailed => ("Export failed: {error}", "导出失败：{error}"),
            CrashDialogExportTruncated => ("{count} file(s) were too large and are truncated (head + tail kept).", "有 {count} 个文件太大，已截断（保留头 + 尾）。"),
            CrashDialogOpenFailed => ("Could not open the folder: {error}", "打不开文件夹：{error}"),
            // --- 导入崩溃日志的 4 条 Toast（M475）---
            //
            // 这四条在**这里**而不是新域：`crates/i18n/src/catalog.rs` 当时只剩 2 行（398/400），
            // 加 `mod` + `use` + 宏链插入要 3 行 ⇒ 必越线（任务书铁律）。`logs.rs` 本来就在
            // `catalog.rs:234` 的宏链里，追加在域尾只平移它**之后**的族（金表已跟着插 4 行）。
            //
            // 键的字符串形态（`logs.crash.*`）在 presenter 那侧是**稳定码**，见
            // `crates/presenter/src/toast.rs` 的四条 `*_CODE`；两侧由 app-iced 的
            // `app/view/toast/keys.rs` 接线，认不出就退回 `text`（老事件的原样画法）。
            LogsCrashNotFound => ("Crash log not found: {name}", "找不到崩溃日志：{name}"),
            LogsCrashReadFailed => (
                "Could not read the crash log: {error}",
                "读崩溃日志失败：{error}"
            ),
            LogsCrashNoFinding => (
                "The rules did not recognize any known problem in this log",
                "规则引擎没有从这份日志里认出已知问题"
            ),
            LogsCrashImported => ("Imported log: {name}", "导入的日志：{name}"),
            // --- M587：打开历史会话时的加载态 ---
            // 读整份 JSONL 从 UI 线程搬到后台之后，3~4 秒的窗口需要一句明确的状态（否则那几秒
            // 会被读成「这一场没有日志」）。说明句刻意提「上一场不显示」：这正是修掉的那条
            // 「拿上一场的行冒充这一场」。
            LogsLoadingTitle => ("Reading this run…", "正在读取这一场…"),
            LogsLoadingBody => (
                "Large runs are read from disk in the background. The previous run's lines stay hidden until this one is ready.",
                "大会话在后台从磁盘读取。读完之前不显示上一场的日志行，免得把两场看成一场。"
            ),
            // --- 崩溃报告窗（M604）---
            // 标题同时用于 OS 窗口标题与崩溃窗的页头（一个东西两个落点，不给它们各起一个词）。
            CrashWindowTitle => ("Crash report", "崩溃报告"),
            // 主窗标题栏右边的入口：崩溃窗被用户关掉之后从这儿重开。
            CrashWindowOpen => ("Open crash report", "打开崩溃报告"),
            // --- 崩溃页的 AI 分析入口（M605）---
            // 未分析时是主动作；分析已开始后改用 `AgentOpen`（"Open assistant"）并且只切页。
            CrashAiAnalyze => ("Analyze with AI", "用 AI 分析"),
            // 未配置时按钮禁用，这一句说明去哪儿配（不画成一句错误）。
            CrashAiNotConfigured => (
                "Set up the assistant in Settings → Assistant to analyze crashes.",
                "在 设置 → 助手 里配置之后才能分析崩溃。"
            ),
            // 自动 / 手动分析没能开始时的那一条（可展开，含具体原因）。
            CrashAiFailed => ("Analysis did not start", "分析没能开始"),
            CrashAiFailureBusy => (
                "The assistant is still answering the previous message.",
                "助手还在回答上一句。"
            ),
            CrashAiShowFailure => ("Show details", "展开详情"),
            CrashAiHideFailure => ("Hide details", "收起详情"),
            // --- M672：运行中的会话行 ---
            // 运行中的会话不在索引里，没有时间/结局可报；选择器只画「实例 · 运行中」。
            LogsSessionRunning => ("{instance} · running", "{instance}｜运行中"),
        } }
    };
}

pub(crate) use logs_entries;
