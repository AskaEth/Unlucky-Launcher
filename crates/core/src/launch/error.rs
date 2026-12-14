//! launch 模块统一错误类型。
//!
//! 设计依据：`DevDocs/PlanDoc/06-launch-and-diagnostics.md` §1、`analyse/02` §8.4-3
//! （缺库/缺组件必须结构化报错并显式失败，而不是交给运行时 `NoClassDefFoundError`）。

use std::fmt;
use std::path::{Path, PathBuf};

use crate::setting::error::io_reason;
use crate::update::neutral::clean_user_data_arg_value;

/// launch 相关操作的统一结果类型。
pub type Result<T> = std::result::Result<T, LaunchError>;

/// 缺失的组件（库 / natives / 资产），供 UI 与 agent 直接展示与修复。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingComponent {
    /// 逻辑名，例如 `org.lwjgl:lwjgl:3.3.1` 或 `libraries/foo/bar.jar`。
    pub name: String,
    /// 期望落盘路径（未知时为 `None`）。
    pub path: Option<PathBuf>,
}

impl MissingComponent {
    /// 只按名字构造（路径未知）。
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            path: None,
        }
    }

    /// 带期望路径构造。
    pub fn at_path(name: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self {
            name: name.into(),
            path: Some(path.into()),
        }
    }
}

/// 命令行组装阶段的失败原因（全部是“启动前就能确定”的错误）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssemblyError {
    /// 清单里没有主类，无法启动（HMCL 在此直接抛异常）。
    MissingMainClass,
    /// classpath 为空（一个库和主 jar 都没有）。
    EmptyClasspath,
    /// Java 可执行文件路径为空。
    EmptyJavaPath,
    /// 组件不完整：启动前显式失败，附结构化清单。
    MissingComponents(Vec<MissingComponent>),
    /// 清单参数畸形（例如空参数项）。
    MalformedArgument {
        /// 原始参数项文本。
        entry: String,
        /// 原因说明。
        reason: &'static str,
    },
    /// natives 解压失败（jar 缺失/损坏、目录不可写）。
    ///
    /// 归到「启动前失败」而不是运行时错误：native 库没落地时游戏只会给出
    /// `UnsatisfiedLinkError`，那时候已经离「到底哪个 jar 坏了」太远了。
    NativesExtraction {
        /// 人读原因（含失败路径）。
        message: String,
    },
}

impl fmt::Display for AssemblyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingMainClass => f.write_str("版本清单缺少主类（mainClass）"),
            Self::EmptyClasspath => f.write_str("classpath 为空：没有任何库或主 jar"),
            Self::EmptyJavaPath => f.write_str("Java 可执行文件路径为空"),
            Self::MissingComponents(items) => {
                write!(f, "组件缺失 {} 项", items.len())?;
                for item in items.iter().take(8) {
                    write!(f, "; {}", item.name)?;
                }
                Ok(())
            }
            Self::MalformedArgument { entry, reason } => {
                write!(f, "参数畸形（{reason}）：{entry}")
            }
            Self::NativesExtraction { message } => {
                write!(f, "natives 解压失败：{message}")
            }
        }
    }
}

impl std::error::Error for AssemblyError {}

impl AssemblyError {
    /// 清单缺主类。
    pub const CODE_MISSING_MAIN_CLASS: &'static str = "launch.assembly.missing_main_class";
    /// classpath 为空。
    pub const CODE_EMPTY_CLASSPATH: &'static str = "launch.assembly.empty_classpath";
    /// Java 路径为空。
    pub const CODE_EMPTY_JAVA_PATH: &'static str = "launch.assembly.empty_java_path";
    /// 组件缺失。
    pub const CODE_MISSING_COMPONENTS: &'static str = "launch.assembly.missing_components";
    /// 清单参数畸形。
    pub const CODE_MALFORMED_ARGUMENT: &'static str = "launch.assembly.malformed_argument";
    /// natives 解压失败。
    pub const CODE_NATIVES_EXTRACTION: &'static str = "launch.assembly.natives_extraction";

    /// 稳定机读码（ASCII 点分 slug）。`Display` 仍是中文，码只给 UI / 日志分流用。
    ///
    /// 会话事件流里 `assembly_failed.error_code` 取的是这条码的**最后一段**
    /// （`launch::session_payload::assembly_failed`），两处共用同一份词表。
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::MissingMainClass => Self::CODE_MISSING_MAIN_CLASS,
            Self::EmptyClasspath => Self::CODE_EMPTY_CLASSPATH,
            Self::EmptyJavaPath => Self::CODE_EMPTY_JAVA_PATH,
            Self::MissingComponents(_) => Self::CODE_MISSING_COMPONENTS,
            Self::MalformedArgument { .. } => Self::CODE_MALFORMED_ARGUMENT,
            Self::NativesExtraction { .. } => Self::CODE_NATIVES_EXTRACTION,
        }
    }

    /// 语言中立参数：只放机器事实（数量、组件名、原始参数项），**不放 `Display` 的中文**。
    ///
    /// - `MissingComponents`：`{count}` + `{components}`（分号连接的组件名，全部给出）；
    /// - `MalformedArgument`：`{entry}` `{reason}`。`reason` 不是 ASCII 时说明这条是
    ///   `launch::launcher::launch_error_assembly` 把非组装失败折进来的包装
    ///   （它的 `entry` 是 `LaunchError` 的中文 `Display`），此时**两个参数都不给**；
    /// - `NativesExtraction`：只有人读 `message`（含路径但已拼成句子），今天没有结构化来源，
    ///   暂不交参数——不把中文句子塞进参数位。
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::MissingMainClass | Self::EmptyClasspath | Self::EmptyJavaPath => Vec::new(),
            Self::MissingComponents(items) => vec![
                ("count", items.len().to_string()),
                (
                    "components",
                    items
                        .iter()
                        .map(|item| item.name.as_str())
                        .collect::<Vec<_>>()
                        .join("; "),
                ),
            ],
            Self::MalformedArgument { entry, reason } if reason.is_ascii() => {
                vec![("entry", entry.clone()), ("reason", (*reason).to_string())]
            }
            Self::MalformedArgument { .. } | Self::NativesExtraction { .. } => Vec::new(),
        }
    }
}

/// launch 模块的统一错误。
#[derive(Debug)]
pub enum LaunchError {
    /// 命令行组装失败（纯计算，可单测）。
    Assembly(AssemblyError),
    /// 文件系统操作失败。
    Io {
        /// 操作名（`create_session` / `read_argfile` 等）。
        op: &'static str,
        /// 相关路径。
        path: PathBuf,
        /// 底层错误。
        source: std::io::Error,
    },
    /// 进程派生失败（Java 不存在、权限不足等）。
    Spawn {
        /// 被执行的程序。
        program: PathBuf,
        /// 底层错误。
        source: std::io::Error,
    },
    /// 会话事件流写入/解析失败。
    Session {
        /// 会话文件路径。
        path: PathBuf,
        /// 原因说明。
        reason: String,
    },
    /// 进程树 kill 失败。
    Kill {
        /// 目标进程号。
        pid: u32,
        /// 底层错误。
        source: std::io::Error,
    },
    /// 看门狗到点**停止等待**（D6）：进程仍在运行，我们只是不再等它了。
    Watchdog {
        /// 目标进程号（没有被结束）。
        pid: u32,
        /// 判据 id：`startup_timeout` / `shutdown_timeout`。
        reason: &'static str,
        /// 已经等了多久（毫秒）。
        waited_ms: u64,
        /// 判据上限（毫秒）。
        limit_ms: u64,
        /// 会话事件流（现场）。
        log_path: PathBuf,
    },
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Assembly(err) => write!(f, "命令行组装失败：{err}"),
            Self::Io { op, path, source } => {
                write!(f, "{op} 失败（{}）：{source}", path.display())
            }
            Self::Spawn { program, source } => {
                write!(f, "启动进程失败（{}）：{source}", program.display())
            }
            Self::Session { path, reason } => {
                write!(f, "会话事件流错误（{}）：{reason}", path.display())
            }
            Self::Kill { pid, source } => {
                write!(f, "结束进程树失败（pid {pid}）：{source}")
            }
            Self::Watchdog {
                pid,
                reason,
                waited_ms,
                limit_ms,
                log_path,
            } => {
                let what = if *reason == "shutdown_timeout" {
                    "游戏已开始关闭但一直没退出"
                } else {
                    "启动后一直没有任何日志、也没出现游戏窗口"
                };
                write!(
                    f,
                    "{what}：等了 {:.0}s（上限 {:.0}s）就停止等待了。进程 {pid} 仍在运行、没有被结束\
                     （可能只是加载得慢，也可能真卡住了）；事件流见 {}。放宽上限：设环境变量 \
                     ULL_LAUNCH_STARTUP_TIMEOUT_SECS / ULL_LAUNCH_SHUTDOWN_GRACE_SECS（秒，0 = 不限）",
                    *waited_ms as f64 / 1000.0,
                    *limit_ms as f64 / 1000.0,
                    log_path.display()
                )
            }
        }
    }
}

impl std::error::Error for LaunchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Assembly(err) => Some(err),
            Self::Io { source, .. } | Self::Spawn { source, .. } | Self::Kill { source, .. } => {
                Some(source)
            }
            Self::Session { .. } => None,
            Self::Watchdog { .. } => None,
        }
    }
}

impl LaunchError {
    /// 文件系统操作失败。
    pub const CODE_IO: &'static str = "launch.io";
    /// 进程派生失败。
    pub const CODE_SPAWN: &'static str = "launch.spawn";
    /// 会话事件流失败。
    pub const CODE_SESSION: &'static str = "launch.session";
    /// 进程树 kill 失败。
    pub const CODE_KILL: &'static str = "launch.kill";
    /// 看门狗到点停止等待。
    pub const CODE_WATCHDOG: &'static str = "launch.watchdog";
    /// 模板里的 `{path}` 清洗后为空（模板不含占位符）。
    ///
    /// 与 `launch.io` / `launch.session` 分开：路径丢了以后用户要换目录 / 重开文件夹，
    /// 而不是读日志里的 errno。`NativesError` / `GameError` 的 `{path}` 模板共用这一条码。
    pub const CODE_PATH_MISSING: &'static str = "launch.path_missing";
    /// 模板里的 `{program}` 清洗后为空（模板不含占位符）。
    ///
    /// 与 `launch.spawn` 分开：程序路径丢了以后用户要回去看 Java 路径 / 实例设置，
    /// 而不是读 errno。
    pub const CODE_PROGRAM_MISSING: &'static str = "launch.program_missing";
    /// 模板里的 `{log_path}` 清洗后为空（模板不含占位符）。
    ///
    /// 与 `launch.watchdog` 分开：会话日志路径丢了以后用户要重开实例让它重新落日志。
    pub const CODE_LOG_MISSING: &'static str = "launch.log_missing";

    /// 稳定机读码。`Assembly` 直接透传 [`AssemblyError::code`]：启动失败链要的是叶子原因
    /// （`launch.assembly.missing_main_class`），而不是一层没有信息量的 `launch.assembly`。
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Assembly(err) => err.code(),
            Self::Io { .. } => Self::CODE_IO,
            Self::Spawn { .. } => Self::CODE_SPAWN,
            Self::Session { .. } => Self::CODE_SESSION,
            Self::Kill { .. } => Self::CODE_KILL,
            Self::Watchdog { .. } => Self::CODE_WATCHDOG,
        }
    }

    /// **实际使用的码**：用户数据占位符清洗后为空时换成对应的缺参码。
    ///
    /// - `Io` / `Session` 的 `{path}` → [`Self::CODE_PATH_MISSING`]；
    /// - `Spawn` 的 `{program}` → [`Self::CODE_PROGRAM_MISSING`]；
    /// - `Watchdog` 的 `{log_path}` → [`Self::CODE_LOG_MISSING`]。
    ///
    /// 缺参码的模板都不含对应占位符，[`Self::args`] 也同步丢弃空值。
    #[must_use]
    pub fn effective_code(&self) -> &'static str {
        match self {
            Self::Io { path, .. } | Self::Session { path, .. } if path_is_missing(path) => {
                Self::CODE_PATH_MISSING
            }
            Self::Spawn { program, .. } if path_is_missing(program) => Self::CODE_PROGRAM_MISSING,
            Self::Watchdog { log_path, .. } if path_is_missing(log_path) => Self::CODE_LOG_MISSING,
            _ => self.code(),
        }
    }

    /// 语言中立参数：
    ///
    /// - `Io` / `Spawn` / `Kill` 的底层错误走 [`io_reason`]（`kind` + errno），
    ///   **不是** `io::Error` 的 `Display`（它随系统界面语言）；
    /// - `Watchdog` 的 `{pid}` `{reason}` `{waited_ms}` `{limit_ms}` 来自构造点
    ///   （`launch_session::abandon` 用的就是 `WatchVerdict` 的那几个数）；`{log_path}` 清洗后为空时不交；
    /// - `Session` 的 `{reason}` 是 serde_json 的英文错误，`{path}` 是会话文件。
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::Assembly(err) => err.args(),
            Self::Io { op, path, source } => {
                let mut args = vec![("op", (*op).to_string())];
                push_path(&mut args, path);
                args.push(("reason", io_reason(source)));
                args
            }
            Self::Spawn { program, source } => {
                let mut args = Vec::new();
                push_user_arg(&mut args, "program", &program.display().to_string());
                args.push(("reason", io_reason(source)));
                args
            }
            Self::Session { path, reason } => {
                let mut args = Vec::new();
                push_path(&mut args, path);
                args.push(("reason", reason.clone()));
                args
            }
            Self::Kill { pid, source } => {
                vec![("pid", pid.to_string()), ("reason", io_reason(source))]
            }
            Self::Watchdog {
                pid,
                reason,
                waited_ms,
                limit_ms,
                log_path,
            } => {
                let mut args = vec![
                    ("pid", pid.to_string()),
                    ("reason", (*reason).to_string()),
                    ("waited_ms", waited_ms.to_string()),
                    ("limit_ms", limit_ms.to_string()),
                ];
                push_user_arg(&mut args, "log_path", &log_path.display().to_string());
                args
            }
        }
    }
}

/// 路径清洗后是否为空（剥 Cc / Cf / Zl / Zp）。
fn path_is_missing(path: &Path) -> bool {
    clean_user_data_arg_value(&path.display().to_string()).is_empty()
}

/// 收一个 `{path}` 参数（清洗后为空才丢弃）。
fn push_path(args: &mut Vec<(&'static str, String)>, path: &Path) {
    push_user_arg(args, "path", &path.display().to_string());
}

/// 收一个用户数据参数（剥 Cc / Cf / Zl / Zp；清洗后为空才丢弃）。
fn push_user_arg(args: &mut Vec<(&'static str, String)>, key: &'static str, raw: &str) {
    let cleaned = clean_user_data_arg_value(raw);
    if !cleaned.is_empty() {
        args.push((key, cleaned));
    }
}

impl From<AssemblyError> for LaunchError {
    fn from(err: AssemblyError) -> Self {
        Self::Assembly(err)
    }
}

#[cfg(test)]
#[path = "error/tests.rs"]
mod tests;
