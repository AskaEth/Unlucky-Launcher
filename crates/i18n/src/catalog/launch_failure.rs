//! K6a：启动失败链的 **core 稳定码 → 句子**（M698 已给 `code()` / `args()`，`Display` 冻结）。
//!
//! 这一域只负责「每种语言怎么说」：码的产地分别是 `AssemblyError` / `LaunchError` /
//! `NativesError` / `GameError`（core）与 `host/identity.rs` 的五个**调用点分支**（presenter）。
//! 模板里的占位符逐字取自 core / presenter 的 `args()`；`{reason}` / `{error}` 之类由 core 保证
//! 是语言中立机器串，`{path}` / `{instance}` 是用户数据。
//!
//! 逻辑上属启动失败弹窗（`catalog/toast.rs` 的 M681 那一段），但那个域与 `toast.rs` 都已贴 400 行，
//! 按纪律挂链尾（金表只追加）。
//!
//! 中文写法**刻意与 core 的 `Display` 不完全相同**：两者同形会让「原文有没有漏上屏」不可测
//! （与 K6c 的诊断包四句同一条取舍）。

macro_rules! launch_failure_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── AssemblyError（6 条；`launch::args_table` / `launcher.rs`）
            LaunchAssemblyMissingMainClass => (
                "The version manifest has no main class, so the game cannot start",
                "版本清单缺少主类，游戏无法启动"
            ),
            LaunchAssemblyEmptyClasspath => (
                "The classpath is empty: the version has no libraries and no main jar",
                "classpath 为空：这个版本既没有库也没有主 jar"
            ),
            LaunchAssemblyEmptyJavaPath => (
                "The Java executable path is empty",
                "Java 可执行文件路径是空的"
            ),
            LaunchAssemblyMissingComponents => (
                "{count} components are missing: {components}",
                "缺少 {count} 项组件：{components}"
            ),
            LaunchAssemblyMalformedArgument => (
                "A launch argument is malformed ({reason}): {entry}",
                "启动参数畸形（{reason}）：{entry}"
            ),
            LaunchAssemblyNativesExtraction => (
                "Could not extract the native libraries",
                "natives 解压失败"
            ),
            // ── LaunchError（5 条；`Launcher::spawn` / `finish`）
            LaunchIo => (
                "Could not {op} ({path}): {reason}",
                "{op} 失败（{path}）：{reason}"
            ),
            LaunchSpawn => (
                "The game process could not start ({program}): {reason}",
                "启动游戏进程失败（{program}）：{reason}"
            ),
            LaunchSession => (
                "The session event stream is broken ({path}): {reason}",
                "会话事件流错误（{path}）：{reason}"
            ),
            LaunchKill => (
                "Could not stop the process tree (pid {pid}): {reason}",
                "结束进程树失败（pid {pid}）：{reason}"
            ),
            LaunchWatchdog => (
                "Stopped waiting ({reason}) after {waited_ms} ms (limit {limit_ms} ms); process {pid} is still running. Session log: {log_path}",
                "停止等待（{reason}）：已等 {waited_ms} 毫秒（上限 {limit_ms} 毫秒）；进程 {pid} 仍在运行。会话日志：{log_path}"
            ),
            // ── NativesError（3 条；今天由 `AssemblyError::NativesExtraction` 折走，码表仍备着）
            NativesNoDir => (
                "The natives directory is not configured",
                "natives 目录未配置"
            ),
            NativesIo => (
                "Could not {op} ({path}): {reason}",
                "{op} 失败（{path}）：{reason}"
            ),
            NativesZip => (
                "The natives jar is not a valid zip ({path}): {reason}",
                "natives jar 不是有效的 zip（{path}）：{reason}"
            ),
            // ── GameError（启动链可达的 6 条）
            GameJson => (
                "Could not parse the {context} JSON: {reason}",
                "解析 {context} JSON 失败：{reason}"
            ),
            GameMissingVersionId => (
                "The version manifest has no id",
                "版本清单缺少 id"
            ),
            GameMissingParent => (
                "The parent version {parent} is missing (required by {required_by})",
                "父版本 {parent} 缺失（由 {required_by} 要求）"
            ),
            GameCircularInheritance => (
                "The inheritance chain loops: {chain}",
                "继承链成环：{chain}"
            ),
            GameIo => (
                "A file operation failed ({path}): {reason}",
                "文件操作失败（{path}）：{reason}"
            ),
            GameCustomIsolationWithoutDir => (
                "Isolation mode is custom, but instance {instance} has no game directory",
                "隔离档位是 custom，但实例 {instance} 没有设置游戏目录"
            ),
            // ── AuthError 的五个调用点分支（presenter `host/identity.rs`）
            //    `{code}` 是 `AuthError::code()`（`network` / `denied` / `malformed` …），不是散文。
            LaunchIdentityOfflineParse => (
                "Could not resolve the offline account ({code})",
                "离线账户解析失败（{code}）"
            ),
            LaunchIdentityMsUnavailable => (
                "Microsoft sign-in is unavailable ({code})",
                "微软登录不可用（{code}）"
            ),
            LaunchIdentityMsTokenRefresh => (
                "Could not refresh the Microsoft token ({code})",
                "微软令牌刷新失败（{code}）"
            ),
            LaunchIdentityMsIdentityConvert => (
                "Could not convert the Microsoft identity ({code})",
                "微软身份转换失败（{code}）"
            ),
            LaunchIdentityAuthlibIdentityConvert => (
                "Could not convert the third-party identity ({code})",
                "第三方身份转换失败（{code}）"
            ),
            // ── 看门狗到点（P3-1）：按 `args.reason` 选子句；未知 reason 回退上面那条通用句。
            //    追加在链尾，避免平移 `tail8` 里已有的行。事实取自 core 的旧 `Display`：
            //    进程仍活着、事件流路径、可调的环境变量（秒，0 = 不限）。
            LaunchWatchdogStartupTimeout => (
                "The game produced no log output and never opened a window; stopped waiting after {waited_ms} ms (limit {limit_ms} ms). Process {pid} is still running and was not stopped. Session log: {log_path}. To wait longer, set ULL_LAUNCH_STARTUP_TIMEOUT_SECS (seconds; 0 = no limit).",
                "启动后一直没有任何日志、也没出现游戏窗口：等了 {waited_ms} 毫秒（上限 {limit_ms} 毫秒）就不再等待。进程 {pid} 仍在运行、没有被结束。会话日志：{log_path}。要等更久，设环境变量 ULL_LAUNCH_STARTUP_TIMEOUT_SECS（秒，0 = 不限）。"
            ),
            LaunchWatchdogShutdownTimeout => (
                "The game had started closing but never exited; stopped waiting after {waited_ms} ms (limit {limit_ms} ms). Process {pid} is still running and was not stopped. Session log: {log_path}. To wait longer, set ULL_LAUNCH_SHUTDOWN_GRACE_SECS (seconds; 0 = no limit).",
                "游戏已开始关闭但一直没退出：等了 {waited_ms} 毫秒（上限 {limit_ms} 毫秒）就不再等待。进程 {pid} 仍在运行、没有被结束。会话日志：{log_path}。要等更久，设环境变量 ULL_LAUNCH_SHUTDOWN_GRACE_SECS（秒，0 = 不限）。"
            ),
        } }
    };
}

pub(crate) use launch_failure_entries;

/// M712：启动链的缺参码（`{path}` 清洗后为空）。单独一段挂在装配链**链尾**。
///
/// 不追加进上面那个宏里：本域在装配链中间，往里追加会把 `Key::ALL` 的既有顺序平移，
/// 金表（`tail15` 之后无段可挪）整片红。按「只追加」的纪律用一个独立宏挂链尾。
macro_rules! launch_pm_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── 缺参码（M712）：`Io` / `Session` / `NativesError` / `GameError` 的 `{path}`
            //    模板在路径清洗后为空时换成这一条（模板不含占位符）。
            LaunchPathMissing => (
                "The launch path is empty or unusable; reopen the instance and retry",
                "启动路径为空或不可用；重新打开实例后再试"
            ),
        } }
    };
}

pub(crate) use launch_pm_entries;

/// M736：`GameCustomIsolationWithoutDir` 的 `instance` 清洗后为空时的句子。
///
/// 与上一条缺参码同形（模板不含占位符），但**不换码**：生产端仍发
/// `game.custom_isolation_without_dir`，由 UI 的 `key_of` 按 `args.instance` 是否为空选句。
/// 句内把实例位替换为「该实例 / this instance」，空串不会再渲染成「实例  的…」。
macro_rules! launch_instance_missing_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            LaunchCustomIsolationWithoutInstance => (
                "Isolation mode is custom, but this instance has no game directory",
                "隔离档位是 custom，但该实例没有设置游戏目录"
            ),
        } }
    };
}

pub(crate) use launch_instance_missing_entries;
