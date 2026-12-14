//! 金表第八段：K6a 启动失败链的 **27 条**文案（25 条码 + 看门狗两条子句）。
//!
//! 顺序 = `catalog/launch_failure.rs` 的声明顺序 = [`super::rows`] 链尾
//! （`tail7` 之后）。与其它段一样**只追加**：重排会让这一整片逐字节断言变红。

pub(super) const ROWS: &[(&str, &str, &str)] = &[
    (
        "LaunchAssemblyMissingMainClass",
        "The version manifest has no main class, so the game cannot start",
        "版本清单缺少主类，游戏无法启动",
    ),
    (
        "LaunchAssemblyEmptyClasspath",
        "The classpath is empty: the version has no libraries and no main jar",
        "classpath 为空：这个版本既没有库也没有主 jar",
    ),
    (
        "LaunchAssemblyEmptyJavaPath",
        "The Java executable path is empty",
        "Java 可执行文件路径是空的",
    ),
    (
        "LaunchAssemblyMissingComponents",
        "{count} components are missing: {components}",
        "缺少 {count} 项组件：{components}",
    ),
    (
        "LaunchAssemblyMalformedArgument",
        "A launch argument is malformed ({reason}): {entry}",
        "启动参数畸形（{reason}）：{entry}",
    ),
    (
        "LaunchAssemblyNativesExtraction",
        "Could not extract the native libraries",
        "natives 解压失败",
    ),
    (
        "LaunchIo",
        "Could not {op} ({path}): {reason}",
        "{op} 失败（{path}）：{reason}",
    ),
    (
        "LaunchSpawn",
        "The game process could not start ({program}): {reason}",
        "启动游戏进程失败（{program}）：{reason}",
    ),
    (
        "LaunchSession",
        "The session event stream is broken ({path}): {reason}",
        "会话事件流错误（{path}）：{reason}",
    ),
    (
        "LaunchKill",
        "Could not stop the process tree (pid {pid}): {reason}",
        "结束进程树失败（pid {pid}）：{reason}",
    ),
    (
        "LaunchWatchdog",
        "Stopped waiting ({reason}) after {waited_ms} ms (limit {limit_ms} ms); process {pid} is still running. Session log: {log_path}",
        "停止等待（{reason}）：已等 {waited_ms} 毫秒（上限 {limit_ms} 毫秒）；进程 {pid} 仍在运行。会话日志：{log_path}",
    ),
    (
        "NativesNoDir",
        "The natives directory is not configured",
        "natives 目录未配置",
    ),
    (
        "NativesIo",
        "Could not {op} ({path}): {reason}",
        "{op} 失败（{path}）：{reason}",
    ),
    (
        "NativesZip",
        "The natives jar is not a valid zip ({path}): {reason}",
        "natives jar 不是有效的 zip（{path}）：{reason}",
    ),
    (
        "GameJson",
        "Could not parse the {context} JSON: {reason}",
        "解析 {context} JSON 失败：{reason}",
    ),
    (
        "GameMissingVersionId",
        "The version manifest has no id",
        "版本清单缺少 id",
    ),
    (
        "GameMissingParent",
        "The parent version {parent} is missing (required by {required_by})",
        "父版本 {parent} 缺失（由 {required_by} 要求）",
    ),
    (
        "GameCircularInheritance",
        "The inheritance chain loops: {chain}",
        "继承链成环：{chain}",
    ),
    (
        "GameIo",
        "A file operation failed ({path}): {reason}",
        "文件操作失败（{path}）：{reason}",
    ),
    (
        "GameCustomIsolationWithoutDir",
        "Isolation mode is custom, but instance {instance} has no game directory",
        "隔离档位是 custom，但实例 {instance} 没有设置游戏目录",
    ),
    (
        "LaunchIdentityOfflineParse",
        "Could not resolve the offline account ({code})",
        "离线账户解析失败（{code}）",
    ),
    (
        "LaunchIdentityMsUnavailable",
        "Microsoft sign-in is unavailable ({code})",
        "微软登录不可用（{code}）",
    ),
    (
        "LaunchIdentityMsTokenRefresh",
        "Could not refresh the Microsoft token ({code})",
        "微软令牌刷新失败（{code}）",
    ),
    (
        "LaunchIdentityMsIdentityConvert",
        "Could not convert the Microsoft identity ({code})",
        "微软身份转换失败（{code}）",
    ),
    (
        "LaunchIdentityAuthlibIdentityConvert",
        "Could not convert the third-party identity ({code})",
        "第三方身份转换失败（{code}）",
    ),
    (
        "LaunchWatchdogStartupTimeout",
        "The game produced no log output and never opened a window; stopped waiting after {waited_ms} ms (limit {limit_ms} ms). Process {pid} is still running and was not stopped. Session log: {log_path}. To wait longer, set ULL_LAUNCH_STARTUP_TIMEOUT_SECS (seconds; 0 = no limit).",
        "启动后一直没有任何日志、也没出现游戏窗口：等了 {waited_ms} 毫秒（上限 {limit_ms} 毫秒）就不再等待。进程 {pid} 仍在运行、没有被结束。会话日志：{log_path}。要等更久，设环境变量 ULL_LAUNCH_STARTUP_TIMEOUT_SECS（秒，0 = 不限）。",
    ),
    (
        "LaunchWatchdogShutdownTimeout",
        "The game had started closing but never exited; stopped waiting after {waited_ms} ms (limit {limit_ms} ms). Process {pid} is still running and was not stopped. Session log: {log_path}. To wait longer, set ULL_LAUNCH_SHUTDOWN_GRACE_SECS (seconds; 0 = no limit).",
        "游戏已开始关闭但一直没退出：等了 {waited_ms} 毫秒（上限 {limit_ms} 毫秒）就不再等待。进程 {pid} 仍在运行、没有被结束。会话日志：{log_path}。要等更久，设环境变量 ULL_LAUNCH_SHUTDOWN_GRACE_SECS（秒，0 = 不限）。",
    ),
];
