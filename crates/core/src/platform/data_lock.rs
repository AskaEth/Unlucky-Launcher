//! 数据根独占锁（M661）：同一个 `launcher_home` 同时只允许一个**写者**进程。
//!
//! ## 为什么需要
//!
//! ETag 表、下载索引、`launcher.json` 全是「先读后写」。两个启动器实例（双击两次 / GUI 与
//! CLI 同时跑）指到同一个数据根时，后写者会用自己加载的旧快照覆盖先写者刚写的键，而且
//! **无错误、无提示**。这是安全问题，不是体验问题。
//!
//! ## 路径、命名与生命期
//!
//! - 锁文件 = `<launcher_home>/.lock`（[`LauncherLayout::lock_file`] 是唯一拼路径的地方）。
//! - 获取时按需建出数据根与锁文件；**释放时不删锁文件**。删掉一个正在被别人 `flock` 的文件
//!   会让下一个进程在**新 inode** 上成功加锁，互斥当场失效——留一个零字节锚点是安全默认。
//! - 生命期 = [`DataRootLock`] 句柄的生命期。`Drop` 关闭文件句柄即释放；进程退出（包括
//!   强杀）时由操作系统释放。长驻形态（GUI、`ull agent serve`）启动时取一次、句柄活到进程
//!   结束；一次性 CLI 命令在 `run()` 内取**局部句柄**、命令结束即放（测试夹具会在同一个进程里
//!   反复 `run()`，进程级单例会让第二条命令撞 [`LockError::Reentrant`]）。**不要**在每次
//!   `save()` 里重新获取。
//!
//! ## 语义（M661 的三条定案）
//!
//! 1. **同进程重入 = 拒绝**。锁代表「本进程在生命期内拥有这个数据根」，不是每次写盘的
//!    互斥量。同一进程第二次获取返回 [`LockError::Reentrant`]（与另一个进程持锁的
//!    [`LockError::Held`] 可区分；两者都**不是**可重试的 75——只有 Held 才是）。需要共享
//!    时把句柄传下去，或在获取锁之前跑完进程内的 CLI 子命令。
//! 2. **进程崩溃留下的锁文件 = 无害**。`flock` / `LockFileEx` 的锁附着在打开的句柄上，
//!    进程死亡时内核自动释放，文件本身留着也不代表被占用。这里**不做 PID 存活探测**：
//!    PID 会被复用，「锁文件里那个 pid 还活着」不能证明锁还在，反而会把正常启动判死。
//! 3. **锁保护可变状态，而不是「一个字节都不许写」**：设置 / 清单 / 索引这类 read-modify-write
//!    必须持锁。**没有下载引擎的只读命令**（`config get`、`instances list` 等）不取锁；
//!    `update check` / `java vendors` 会建下载引擎，但用的是「不落 region 缓存」的只读变体
//!    （`RegionCache::ReadOnly`），因此也不取锁。
//!    **登记例外：审计**。`agent serve --readonly` 仍会写 append-only 的审计 JSONL，但文件名
//!    按进程命名空间化（`audit-readonly-<pid>-<date>.jsonl`）：多个只读实例各写各的 inode，
//!    不构成「后写覆盖先写」，所以审计不参与取锁判据（M616 的并发只读 AI 用途得以保留）。
//!    截图通道（`--screenshot`）是完整 GUI 启动，会写日志 / 跑设置迁移 / 初始化目录，**必须取锁**；
//!    与正在运行的 GUI 冲突时按结构化拒绝退出，CI 用隔离的 `--data-dir` 即可避免。
//!
//! ## 实现与失败面
//!
//! 用 std 的 [`File::try_lock`]：Unix 走 `flock(LOCK_EX | LOCK_NB)`，Windows 走
//! `LockFileEx(LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY)`。非阻塞、无自旋；
//! 本 crate `#![forbid(unsafe_code)]`，而这是 std 的安全 API。
//!
//! **没有「退化成不锁」的回退路径**：`WouldBlock` 是结构化的
//! [`LockError::Held`]；其它错误（例如不支持文件锁的网络盘）是 [`LockError::Io`]，调用方
//! 应当拒绝启动（fail closed）。代价是这类盘上启动器起不来——但静默地让两个实例互相覆盖
//! 更糟。`Io` 会在错误里带路径与底层原因，不会只剩一行日志。

use std::collections::HashSet;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};

use super::error::{PlatformError, EXIT_DATA_ROOT_LOCKED};
use super::layout::LauncherLayout;

/// 本进程已持有的数据根（规范化后的路径）。
///
/// 只用于把「同进程重入」与「别的进程持锁」分开报；真正的互斥始终由操作系统的文件锁负责。
static HELD_BY_THIS_PROCESS: LazyLock<Mutex<HashSet<PathBuf>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

/// 获取数据根锁失败的原因。
#[derive(Debug)]
pub enum LockError {
    /// 另一个进程正持有该数据根（操作系统的文件锁说了算）。
    Held {
        /// 数据根（`launcher_home`）。
        root: PathBuf,
        /// 锁文件路径。
        lock_path: PathBuf,
    },
    /// 本进程已经持有该数据根（重复获取；见模块文档的「同进程重入 = 拒绝」）。
    Reentrant {
        /// 数据根（`launcher_home`）。
        root: PathBuf,
        /// 锁文件路径。
        lock_path: PathBuf,
    },
    /// 建目录 / 打开锁文件 / 加锁本身失败（含「文件系统不支持文件锁」）。
    Io {
        /// 出错路径。
        path: PathBuf,
        /// 底层 IO 错误。
        source: io::Error,
    },
}

impl LockError {
    /// 进程级退出码：**只有另一个进程持锁（[`Self::Held`]）**给
    /// [`EXIT_DATA_ROOT_LOCKED`]，其余交给调用方常规映射。
    ///
    /// 同进程重入（[`Self::Reentrant`]）是接线 bug，不是「关掉另一个实例再重试」——给 75 会把
    /// 用户指向一个不存在的实例。二进制可以原样 `std::process::exit(code)`；`None` 表示
    /// 「按你的普通错误处理」（与 [`PlatformError::exit_code`] 同一口径）。
    #[must_use]
    pub const fn exit_code(&self) -> Option<i32> {
        match self {
            Self::Held { .. } => Some(EXIT_DATA_ROOT_LOCKED),
            Self::Reentrant { .. } | Self::Io { .. } => None,
        }
    }

    /// 是否为「已被持有」这一类（含同进程重入）。
    #[must_use]
    pub const fn is_conflict(&self) -> bool {
        matches!(self, Self::Held { .. } | Self::Reentrant { .. })
    }
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Held { root, lock_path } => write!(
                f,
                "数据根已被另一个启动器实例占用 @ {}（锁文件 {}）：请关闭另一个实例后重试",
                root.display(),
                lock_path.display()
            ),
            Self::Reentrant { root, lock_path } => write!(
                f,
                "本进程已持有数据根锁 @ {}（锁文件 {}）：不要重复获取，把同一个句柄传下去",
                root.display(),
                lock_path.display()
            ),
            Self::Io { path, source } => {
                write!(f, "获取数据根锁失败 @ {}: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for LockError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<LockError> for PlatformError {
    fn from(error: LockError) -> Self {
        match error {
            LockError::Held { root, lock_path } => Self::DataRootLocked {
                root,
                lock_path,
                reentrant: false,
            },
            LockError::Reentrant { root, lock_path } => Self::DataRootLocked {
                root,
                lock_path,
                reentrant: true,
            },
            LockError::Io { path, source } => Self::Io { path, source },
        }
    }
}

/// 一个数据根独占锁的句柄；`Drop` 即释放。
///
/// 别把它 `let _ =` 掉：临时值在语句结束就释放，锁等于没拿。
#[must_use = "句柄一释放锁就没了；请存到进程/会话结束"]
#[derive(Debug)]
pub struct DataRootLock {
    root: PathBuf,
    lock_path: PathBuf,
    process_key: PathBuf,
    file: Option<File>,
}

impl DataRootLock {
    /// 尝试独占 `root`（`ResolvedData::launcher_home`）。
    ///
    /// 非阻塞：另一个进程持锁时立刻返回 [`LockError::Held`]，不会等待、不会自旋。
    ///
    /// # Errors
    /// - 同进程重入 → [`LockError::Reentrant`]；
    /// - 别的进程持锁 → [`LockError::Held`]；
    /// - 建目录 / 打开 `.lock` / OS 加锁失败 → [`LockError::Io`]。
    pub fn try_acquire(root: impl AsRef<Path>) -> Result<Self, LockError> {
        let root = root.as_ref().to_path_buf();
        std::fs::create_dir_all(&root).map_err(|source| LockError::Io {
            path: root.clone(),
            source,
        })?;
        let process_key = std::fs::canonicalize(&root).map_err(|source| LockError::Io {
            path: root.clone(),
            source,
        })?;
        let lock_path = LauncherLayout::new(&root).lock_file();

        // 先查同进程表，再交给 OS 锁。两件事在同一把互斥量下完成，避免线程竞争时把
        // 同进程重入误报成 Held。
        let mut held = HELD_BY_THIS_PROCESS
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if held.contains(&process_key) {
            return Err(LockError::Reentrant { root, lock_path });
        }

        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|source| LockError::Io {
                path: lock_path.clone(),
                source,
            })?;
        match file.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err(LockError::Held { root, lock_path });
            }
            Err(std::fs::TryLockError::Error(source)) => {
                return Err(LockError::Io {
                    path: lock_path,
                    source,
                });
            }
        }

        held.insert(process_key.clone());
        Ok(Self {
            root,
            lock_path,
            process_key,
            file: Some(file),
        })
    }

    /// 数据根。
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 锁文件（`<root>/.lock`）。
    #[must_use]
    pub fn lock_path(&self) -> &Path {
        &self.lock_path
    }
}

impl Drop for DataRootLock {
    fn drop(&mut self) {
        // 「关句柄 + 清表」必须在**同一把注册表互斥量内**完成（`try_acquire` 也是在同一把锁
        // 下查表再 `try_lock`）。任何让出互斥量的拆法都会留下误报窗口，且两种交错的误报**不同**：
        // - 先清表、后关句柄（中间让出锁）⇒ 表里说没人持有，OS 锁却还开在本进程手里，
        //   下一次获取会 `try_lock` 失败，被误报成 **Held**；
        // - 先关句柄、后清表（中间让出锁）⇒ OS 锁已放，表里却还有 key，下一次获取直接命中
        //   重入判据，被误报成 **Reentrant**。
        // 在同一临界区里先 `file.take()`（关句柄=放 OS 锁）再 `remove`（清表），两个窗口都不存在。
        let mut held = HELD_BY_THIS_PROCESS
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.file.take();
        held.remove(&self.process_key);
    }
}

#[cfg(test)]
mod tests {
    //! 分类瑕疵的回归（M662）：`Held` 与 `Reentrant` 不再合成同一句「另一个实例」文案。
    //!
    //! 跨进程的 `Held` 由 `crates/core/tests/platform/lock_cases.rs` 用真子进程验；这里只验
    //! 「两种原因 → `PlatformError` 的形状」，不需要第二个进程（`Reentrant` 在进程内就能造）。

    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("ull-data-lock-unit-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("创建临时目录");
        root
    }

    #[test]
    fn held_keeps_the_retryable_code_and_says_another_instance() {
        let root = temp_root("held");
        let error = LockError::Held {
            root: root.clone(),
            lock_path: root.join(".lock"),
        };
        let platform: PlatformError = error.into();
        assert_eq!(platform.exit_code(), Some(EXIT_DATA_ROOT_LOCKED));
        let text = platform.to_string();
        assert!(text.contains("另一个启动器实例"), "{text}");
        assert!(!text.contains("本进程已持有"), "{text}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reentrant_is_not_reported_as_another_instance() {
        let root = temp_root("reentrant-unit");
        let first = DataRootLock::try_acquire(&root).expect("第一次获取");
        let error = DataRootLock::try_acquire(&root).expect_err("同进程重入必须被拒绝");
        assert!(matches!(error, LockError::Reentrant { .. }), "{error:?}");

        let platform: PlatformError = error.into();
        assert_eq!(
            platform.exit_code(),
            None,
            "重入是接线 bug，不能给「关掉另一个实例再重试」的可重试码"
        );
        let text = platform.to_string();
        assert!(text.contains("本进程已持有"), "{text}");
        assert!(
            !text.contains("另一个启动器实例"),
            "重入文案不许把用户指向不存在的另一个实例：{text}"
        );

        drop(first);
        let _ = std::fs::remove_dir_all(&root);
    }
}
