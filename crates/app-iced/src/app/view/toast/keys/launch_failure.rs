//! K6a：启动失败链的 **core 稳定码 → 目录 `Key`**（装配 / 启动 / natives / 游戏）。
//!
//! 码本身不在这里定义：core 的 `AssemblyError::CODE_*` / `LaunchError::CODE_*` /
//! `NativesError::CODE_*` / `GameError::CODE_*` 是唯一真源。身份五分支的码住在 presenter
//! （`dto::launch_failure_reasons`，按调用点分）。
//!
//! 与 [`super::crash_bundle`] 同一做法：单独成表、挂进 [`super::table`] 链尾。认不出的码仍由
//! [`super::render_reason`] 退回 `prose` 并打一行日志。

use unlucky_core::game::GameError;
use unlucky_core::launch::error::{AssemblyError, LaunchError};
use unlucky_core::launch::natives::NativesError;
use unlucky_i18n::Key;
use unlucky_presenter::dto::{
    LAUNCH_IDENTITY_AUTHLIB_IDENTITY_CONVERT_CODE, LAUNCH_IDENTITY_MS_IDENTITY_CONVERT_CODE,
    LAUNCH_IDENTITY_MS_TOKEN_REFRESH_CODE, LAUNCH_IDENTITY_MS_UNAVAILABLE_CODE,
    LAUNCH_IDENTITY_OFFLINE_PARSE_CODE,
};

/// 启动失败链的码 → 目录 key（顺序 = `catalog/launch_failure.rs` 的声明顺序）。
pub(super) const TABLE: &[(&str, Key)] = &[
    // ── AssemblyError（6）
    (
        AssemblyError::CODE_MISSING_MAIN_CLASS,
        Key::LaunchAssemblyMissingMainClass,
    ),
    (
        AssemblyError::CODE_EMPTY_CLASSPATH,
        Key::LaunchAssemblyEmptyClasspath,
    ),
    (
        AssemblyError::CODE_EMPTY_JAVA_PATH,
        Key::LaunchAssemblyEmptyJavaPath,
    ),
    (
        AssemblyError::CODE_MISSING_COMPONENTS,
        Key::LaunchAssemblyMissingComponents,
    ),
    (
        AssemblyError::CODE_MALFORMED_ARGUMENT,
        Key::LaunchAssemblyMalformedArgument,
    ),
    (
        AssemblyError::CODE_NATIVES_EXTRACTION,
        Key::LaunchAssemblyNativesExtraction,
    ),
    // ── LaunchError（5）
    (LaunchError::CODE_IO, Key::LaunchIo),
    (LaunchError::CODE_SPAWN, Key::LaunchSpawn),
    (LaunchError::CODE_SESSION, Key::LaunchSession),
    (LaunchError::CODE_KILL, Key::LaunchKill),
    (LaunchError::CODE_WATCHDOG, Key::LaunchWatchdog),
    // ── 缺参码（M712）：Io / Session / NativesError / GameError 的 `{path}` 模板共用
    (LaunchError::CODE_PATH_MISSING, Key::LaunchPathMissing),
    // ── 字段级缺参码（M713）：`{program}` / `{log_path}` 清洗后为空
    (LaunchError::CODE_PROGRAM_MISSING, Key::LaunchProgramMissing),
    (LaunchError::CODE_LOG_MISSING, Key::LaunchLogMissing),
    // ── NativesError（3）
    (NativesError::CODE_NO_DIR, Key::NativesNoDir),
    (NativesError::CODE_IO, Key::NativesIo),
    (NativesError::CODE_ZIP, Key::NativesZip),
    // ── GameError（启动链可达的 6 条）
    (GameError::CODE_JSON, Key::GameJson),
    (
        GameError::CODE_MISSING_VERSION_ID,
        Key::GameMissingVersionId,
    ),
    (GameError::CODE_MISSING_PARENT, Key::GameMissingParent),
    (
        GameError::CODE_CIRCULAR_INHERITANCE,
        Key::GameCircularInheritance,
    ),
    (GameError::CODE_IO, Key::GameIo),
    (
        GameError::CODE_CUSTOM_ISOLATION_WITHOUT_DIR,
        Key::GameCustomIsolationWithoutDir,
    ),
    // ── AuthError 的五个调用点分支（presenter）
    (
        LAUNCH_IDENTITY_OFFLINE_PARSE_CODE,
        Key::LaunchIdentityOfflineParse,
    ),
    (
        LAUNCH_IDENTITY_MS_UNAVAILABLE_CODE,
        Key::LaunchIdentityMsUnavailable,
    ),
    (
        LAUNCH_IDENTITY_MS_TOKEN_REFRESH_CODE,
        Key::LaunchIdentityMsTokenRefresh,
    ),
    (
        LAUNCH_IDENTITY_MS_IDENTITY_CONVERT_CODE,
        Key::LaunchIdentityMsIdentityConvert,
    ),
    (
        LAUNCH_IDENTITY_AUTHLIB_IDENTITY_CONVERT_CODE,
        Key::LaunchIdentityAuthlibIdentityConvert,
    ),
];

/// 码 + 参数 → 目录 key。
///
/// `launch.watchdog` 是唯一按参数选句的码：`args.reason` 是 `startup_timeout` /
/// `shutdown_timeout` 时给对应的解释与调参建议；未知 reason 回退通用句（模板里仍带 `{reason}`，
/// 于是 slug 会原样出现，不静默丢信息）。其余码直接查 [`TABLE`]。
pub(super) fn key_of(code: &str, args: &[(String, String)]) -> Option<Key> {
    // M736：`{instance}` 为空 / 只有不可见字符时换用不含占位符的「该实例」句。
    // 判据与 core 的缺参清洗同源（`clean_path_arg` 剥 Cc / Cf / Zl / Zp 后判空）。
    if code == GameError::CODE_CUSTOM_ISOLATION_WITHOUT_DIR {
        let instance_missing =
            args.iter()
                .find(|(name, _)| name == "instance")
                .is_none_or(|(_, value)| {
                    unlucky_core::addon::import::keys::clean_path_arg(value)
                        .is_none_or(|clean| clean.trim().is_empty())
                });
        if instance_missing {
            return Some(Key::LaunchCustomIsolationWithoutInstance);
        }
    }
    if code == LaunchError::CODE_WATCHDOG {
        let reason = args
            .iter()
            .find(|(name, _)| name == "reason")
            .map(|(_, value)| value.as_str());
        return Some(match reason {
            Some("startup_timeout") => Key::LaunchWatchdogStartupTimeout,
            Some("shutdown_timeout") => Key::LaunchWatchdogShutdownTimeout,
            _ => Key::LaunchWatchdog,
        });
    }
    super::of(code)
}
