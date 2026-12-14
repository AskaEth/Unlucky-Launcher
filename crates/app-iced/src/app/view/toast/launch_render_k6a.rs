//! K6a 启动失败链 28 条码的中 / 英关键片段（数据表；`launch_render.rs` 守 400 行）。
//!
//! 装配 6 + 启动 5 + natives 3 + 游戏 6 + 身份 5 + M712 缺参码 1 + M713 字段级缺参码 2；判据在父模块的两条用例里。

use super::Case;

pub(super) const K6A_CASES: &[Case] = &[
    // ── AssemblyError（6）
    (
        "launch.assembly.missing_main_class",
        "缺少主类",
        "no main class",
    ),
    (
        "launch.assembly.empty_classpath",
        "classpath 为空",
        "classpath is empty",
    ),
    (
        "launch.assembly.empty_java_path",
        "Java 可执行文件路径是空的",
        "Java executable path is empty",
    ),
    (
        "launch.assembly.missing_components",
        "缺少 2 项组件",
        "2 components are missing",
    ),
    (
        "launch.assembly.malformed_argument",
        "启动参数畸形（the value is empty）",
        "launch argument is malformed",
    ),
    (
        "launch.assembly.natives_extraction",
        "natives 解压失败",
        "extract the native libraries",
    ),
    // ── LaunchError（5）
    (
        "launch.io",
        "create_session 失败（D:/ULL/.minecraft/logs/sessions）",
        "Could not create_session",
    ),
    (
        "launch.spawn",
        "启动游戏进程失败（C:/Java/bin/java.exe）",
        "game process could not start",
    ),
    (
        "launch.session",
        "会话事件流错误（D:/ULL/.minecraft/logs/sessions/s.log）",
        "session event stream is broken",
    ),
    (
        "launch.kill",
        "结束进程树失败（pid 1234）",
        "stop the process tree (pid 1234)",
    ),
    (
        "launch.watchdog",
        "启动后一直没有任何日志、也没出现游戏窗口：等了 120000 毫秒（上限 60000 毫秒）",
        "produced no log output and never opened a window; stopped waiting after 120000 ms (limit 60000 ms)",
    ),
    // ── NativesError（3）
    (
        "natives.no_dir",
        "natives 目录未配置",
        "natives directory is not configured",
    ),
    (
        "natives.io",
        "extract 失败（D:/ULL/.minecraft/versions/1.20.1/natives）",
        "Could not extract",
    ),
    (
        "natives.zip",
        "natives jar 不是有效的 zip",
        "natives jar is not a valid zip",
    ),
    // ── GameError（6）
    (
        "game.json",
        "解析 version_manifest JSON 失败",
        "parse the version_manifest JSON",
    ),
    (
        "game.missing_version_id",
        "版本清单缺少 id",
        "version manifest has no id",
    ),
    (
        "game.missing_parent",
        "父版本 1.20 缺失（由 1.20.1 要求）",
        "parent version 1.20 is missing",
    ),
    (
        "game.circular_inheritance",
        "继承链成环：a -> b -> a",
        "inheritance chain loops: a -> b -> a",
    ),
    (
        "game.io",
        "文件操作失败（D:/ULL/.minecraft/versions/1.20.1）",
        "file operation failed",
    ),
    (
        "game.custom_isolation_without_dir",
        "实例 my-world 没有设置游戏目录",
        "instance my-world has no game directory",
    ),
    // ── AuthError 五个调用点分支（5）
    (
        "launch.identity.offline_parse",
        "离线账户解析失败（malformed）",
        "resolve the offline account (malformed)",
    ),
    (
        "launch.identity.ms_unavailable",
        "微软登录不可用（unsupported）",
        "Microsoft sign-in is unavailable (unsupported)",
    ),
    (
        "launch.identity.ms_token_refresh",
        "微软令牌刷新失败（network）",
        "refresh the Microsoft token (network)",
    ),
    (
        "launch.identity.ms_identity_convert",
        "微软身份转换失败（malformed）",
        "convert the Microsoft identity (malformed)",
    ),
    (
        "launch.identity.authlib_identity_convert",
        "第三方身份转换失败（credential_expired）",
        "convert the third-party identity (credential_expired)",
    ),
    // ── 缺参码（M712）：`Io` / `Session` / `NativesError` / `GameError` 的 `{path}` 模板共用
    (
        "launch.path_missing",
        "启动路径为空或不可用",
        "launch path is empty or unusable",
    ),
    // ── 字段级缺参码（M713）：`{program}` / `{log_path}` 清洗后为空
    (
        "launch.program_missing",
        "启动程序路径为空或不可用",
        "launcher executable path is empty or unusable",
    ),
    (
        "launch.log_missing",
        "会话日志路径为空或不可用",
        "session log path is empty or unusable",
    ),
];
