//! platform 层错误类型与结果别名。
//!
//! 设计出处：`DevDocs/PlanDoc/04-data-and-config.md` §1（三模式 + 迁移收据）、
//! `DevDocs/analyse/07-settings-packaging-update.md` §1.6（保存通道）、§1.8（遗留迁移收据）。

use std::fmt;
use std::io;
use std::path::PathBuf;

/// platform 层的结果别名。
pub type PlatformResult<T> = Result<T, PlatformError>;

/// 退出码：数据根被另一个实例独占（可重试）。
///
/// 75 = BSD `EX_TEMPFAIL` 的语义（临时失败、邀请重试）。刻意避开 CLI 现有的 0/1/2：
/// 脚本看到 1 会当作「用户错误」，看到 2 会当作「内部 bug」，两者都会误导。
pub const EXIT_DATA_ROOT_LOCKED: i32 = 75;

/// 两个数据根重叠的形状（[`PlatformError::OverlappingDataRoots`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootOverlap {
    /// 同一个目录：启动器数据与游戏文件互相覆盖。
    Same,
    /// 一个套在另一个里：迁移/清分会把对方当成自己的内容。
    Nested,
}

/// 数据目录解析、文件系统原语、目录迁移可能出的问题。
#[derive(Debug)]
pub enum PlatformError {
    /// 文件系统操作失败（带出错路径）。
    Io {
        /// 出错的文件或目录。
        path: PathBuf,
        /// 底层 IO 错误。
        source: io::Error,
    },
    /// Portable 模式拿不到可执行文件所在目录。
    NoExecutableDir,
    /// Standard 模式拿不到宿主标准数据目录（环境变量缺失）。
    NoStandardDataDir {
        /// 平台名（`windows` / `macos` / `linux` / `other`）。
        platform: &'static str,
    },
    /// 数据根不合法：没给目录，或给的不是绝对路径。
    ///
    /// `core.data_custom_root` 与两个高级覆盖键（`core.launcher_home` / `core.game_home`）走
    /// **同一套**判定，`key` 点名是哪一格。
    InvalidDataRoot {
        /// 出问题的配置键。
        key: &'static str,
        /// 用户给的值（没给时为空）。
        root: PathBuf,
    },
    /// 两个数据根相等或互相嵌套：数据根不许指进自己内部。
    ///
    /// 相等时启动器数据与游戏文件互相覆盖；嵌套时迁移/清分会把对方当成自己的内容。
    OverlappingDataRoots {
        /// 启动器数据根。
        launcher_home: PathBuf,
        /// 游戏目录。
        game_home: PathBuf,
        /// 重叠的形状。
        overlap: RootOverlap,
    },
    /// 实例 id 非法（只允许 `[A-Za-z0-9_-]`，挡掉 `../` 路径穿越）。
    InvalidInstanceId {
        /// 用户/档案里给的 id。
        id: String,
    },
    /// `redirect.json` 链超过跳数上限或成环。
    RedirectCycle {
        /// 起始目录。
        dir: PathBuf,
        /// 实际跳数。
        hops: usize,
    },
    /// `redirect.json` 内容损坏。
    RedirectCorrupt {
        /// 指针文件路径。
        path: PathBuf,
        /// 原因。
        reason: String,
    },
    /// `redirect.json` 指向的目标根不可用（不存在 / 不是目录）——拒绝跟随。
    ///
    /// 「目标盘符被另一个盘占」与「目标目录被删」在这一层是同一种形状：路径不存在。
    RedirectTargetUnusable {
        /// 指针所在目录（旧根）。
        from: PathBuf,
        /// 指针指向的新根。
        target: PathBuf,
    },
    /// 拒绝迁移（目标已有数据、源不存在等），原因写在消息里。
    MigrationRefused {
        /// 拒绝原因。
        reason: String,
    },
    /// 迁移失败且回滚也失败——需要人工介入，不能当成普通失败吞掉。
    RollbackFailed {
        /// 原始失败 + 回滚失败串起来的原因。
        reason: String,
    },
    /// 数据根已被独占，拿不到 `<launcher_home>/.lock` 的操作系统文件锁。
    ///
    /// 来源是 [`super::data_lock`]。这是**可重试**的临时失败：`reentrant == false`（另一个
    /// 启动器实例占着）对应退出码 [`EXIT_DATA_ROOT_LOCKED`]，调用方必须明确拒绝启动，不能当成
    /// 普通 IO 错误静默继续。
    ///
    /// `reentrant == true` 是**本进程重复获取**——把「另一个实例占着」那套文案套上去会让用户
    /// 去关一个不存在的实例，永远关不掉。它是调用方的接线 bug（句柄应当传下去，不是再取一次），
    /// 所以没有结构化退出码（[`Self::exit_code`] 给 `None`），由调用方按内部错误处理。
    DataRootLocked {
        /// 数据根。
        root: PathBuf,
        /// 锁文件路径。
        lock_path: PathBuf,
        /// 是不是本进程重复获取（[`super::data_lock::LockError::Reentrant`]）。
        reentrant: bool,
    },
    /// 迁移收据损坏。
    ReceiptCorrupt {
        /// 收据文件路径。
        path: PathBuf,
        /// 原因。
        reason: String,
    },
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "IO 失败 @ {}: {source}", path.display()),
            Self::NoExecutableDir => write!(f, "Portable 模式无法定位可执行文件所在目录"),
            Self::NoStandardDataDir { platform } => {
                write!(
                    f,
                    "Standard 模式在 {platform} 上拿不到标准数据目录（环境变量缺失）"
                )
            }
            Self::InvalidDataRoot { key, root } => {
                if root.as_os_str().is_empty() {
                    write!(f, "数据目录不合法（{key}）：没有给目录")
                } else {
                    write!(
                        f,
                        "数据目录不合法（{key}）：{} 不是绝对路径——相对路径会随当前工作目录漂移（表现为「配置全丢」）",
                        root.display()
                    )
                }
            }
            Self::OverlappingDataRoots {
                launcher_home,
                game_home,
                overlap,
            } => {
                let shape = match overlap {
                    RootOverlap::Same => "是同一个目录（启动器数据与游戏文件会互相覆盖）",
                    RootOverlap::Nested => "互相嵌套（一个套在另一个里，数据根指进了自己内部）",
                };
                write!(
                    f,
                    "数据根重叠：启动器目录 {} 与游戏目录 {} {shape}",
                    launcher_home.display(),
                    game_home.display()
                )
            }
            Self::RedirectTargetUnusable { from, target } => write!(
                f,
                "redirect.json 目标不可用 @ {} → {}（不存在或不是目录）：拒绝跟随，以免在错盘新建空数据根",
                from.display(),
                target.display()
            ),
            Self::InvalidInstanceId { id } => {
                write!(f, "实例 id 非法（只允许 [A-Za-z0-9_-]）: {id:?}")
            }
            Self::RedirectCycle { dir, hops } => write!(
                f,
                "redirect.json 跳转成环或超限（{hops} 跳）@ {}",
                dir.display()
            ),
            Self::RedirectCorrupt { path, reason } => {
                write!(f, "redirect.json 损坏 @ {}: {reason}", path.display())
            }
            Self::MigrationRefused { reason } => write!(f, "拒绝迁移: {reason}"),
            Self::RollbackFailed { reason } => write!(f, "迁移回滚失败，需人工介入: {reason}"),
            Self::DataRootLocked {
                root,
                lock_path,
                reentrant: false,
            } => write!(
                f,
                "数据根已被另一个启动器实例占用 @ {}（锁文件 {}）：同一数据根只允许一个写者，请关闭另一个实例后重试",
                root.display(),
                lock_path.display()
            ),
            Self::DataRootLocked {
                root,
                lock_path,
                reentrant: true,
            } => write!(
                f,
                "本进程已持有数据根锁 @ {}（锁文件 {}）：这不是「另一个实例」，重复获取是接线 bug——把同一个句柄传下去",
                root.display(),
                lock_path.display()
            ),
            Self::ReceiptCorrupt { path, reason } => {
                write!(f, "迁移收据损坏 @ {}: {reason}", path.display())
            }
        }
    }
}

impl std::error::Error for PlatformError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl PlatformError {
    /// 进程级结构化退出码；`None` 表示按调用方常规映射处理。
    ///
    /// 只有「**另一个**实例占着数据根」需要与普通失败区分开（[`EXIT_DATA_ROOT_LOCKED`]）。
    /// 本进程重复获取（[`Self::DataRootLocked`] 的 `reentrant`）是接线 bug，走调用方的内部
    /// 错误通道，不给可重试码。二进制可以原样 `std::process::exit(code)`。
    #[must_use]
    pub const fn exit_code(&self) -> Option<i32> {
        match self {
            Self::DataRootLocked {
                reentrant: false, ..
            } => Some(EXIT_DATA_ROOT_LOCKED),
            _ => None,
        }
    }
}

/// 把 `io::Error` 绑上路径，给 `map_err` 用。
pub(crate) fn io_at<P: Into<PathBuf>>(path: P) -> impl FnOnce(io::Error) -> PlatformError {
    let path = path.into();
    move |source| PlatformError::Io { path, source }
}
