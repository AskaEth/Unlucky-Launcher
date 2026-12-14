//! 五类信号的具体采集器（推送类 2 个 + 磁盘类 3 个）。
//!
//! 由 `collectors.rs` 用 `#[path]` 声明并统一导出；拆分只为守单文件 400 行上限。

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::diagnose::hs_err;

use super::{
    CapturedText, CollectError, CollectedSources, CollectionContext, EnvironmentSnapshot,
    ExitSignal, SignalBundle, SignalCollector, SignalKind, SignalOrigin,
};

/// `crash-reports/*.txt` 只读开头这么多字节（崩溃报告的 Description + 栈都在前部）。
///
/// 超过就截断而不是失败：超大文件多半根本不是崩溃报告，可读的部分仍然有用。
pub const CRASH_REPORT_MAX_BYTES: u64 = 2 * 1024 * 1024;

/// `hs_err_pid*.log` 只读开头这么多字节（JVM 转储头 + 失败帧在前部）。
pub const HS_ERR_MAX_BYTES: u64 = 2 * 1024 * 1024;

/// `logs/latest.log` 只读**尾部**这么多字节（「取最新一局」的语义，超限丢最老的部分）。
pub const LATEST_LOG_MAX_BYTES: u64 = 8 * 1024 * 1024;

/// `latest.log` 默认保留行数（与展示侧 `DEFAULT_TAIL` 同量级）。
pub const LATEST_LOG_MAX_LINES: usize = 2000;

/// 推送类：退出信号（launch 的 `exit` 事件已算好）。
#[derive(Debug, Clone)]
pub struct ExitCollector {
    signal: ExitSignal,
}

impl ExitCollector {
    /// 构造。
    #[must_use]
    pub fn new(signal: ExitSignal) -> Self {
        Self { signal }
    }
}

impl SignalCollector for ExitCollector {
    fn kind(&self) -> SignalKind {
        SignalKind::Exit
    }

    fn collect(
        &self,
        _ctx: &CollectionContext,
        out: &mut SignalBundle,
    ) -> Result<CollectedSources, CollectError> {
        out.exit = Some(self.signal.clone());
        Ok(CollectedSources::new())
    }
}

/// 推送类：环境快照 + mod 清单（launch/game 侧已有数据）。
#[derive(Debug, Clone, Default)]
pub struct EnvironmentCollector {
    snapshot: EnvironmentSnapshot,
}

impl EnvironmentCollector {
    /// 构造。
    #[must_use]
    pub fn new(snapshot: EnvironmentSnapshot) -> Self {
        Self { snapshot }
    }
}

impl SignalCollector for EnvironmentCollector {
    fn kind(&self) -> SignalKind {
        SignalKind::Environment
    }

    fn collect(
        &self,
        _ctx: &CollectionContext,
        out: &mut SignalBundle,
    ) -> Result<CollectedSources, CollectError> {
        out.mods = self.snapshot.mods.clone();
        out.environment = Some(self.snapshot.clone());
        Ok(CollectedSources::new())
    }
}

/// 磁盘类：`crash-reports/crash-*.txt`（双通道里的「权威全文」）。
#[derive(Debug, Clone, Default)]
pub struct CrashReportCollector {
    dir: Option<PathBuf>,
}

impl CrashReportCollector {
    /// 默认扫 `<run_dir>/crash-reports`。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 指定目录。
    #[must_use]
    pub fn with_dir(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: Some(dir.into()),
        }
    }
}

impl SignalCollector for CrashReportCollector {
    fn kind(&self) -> SignalKind {
        SignalKind::CrashReport
    }

    fn collect(
        &self,
        ctx: &CollectionContext,
        out: &mut SignalBundle,
    ) -> Result<CollectedSources, CollectError> {
        let dir = self
            .dir
            .clone()
            .unwrap_or_else(|| ctx.run_dir.join("crash-reports"));
        let path = newest_file(&dir, ctx.started_at, |name| {
            name.starts_with("crash-") && name.ends_with(".txt")
        })
        .map_err(|error| CollectError::io(SignalKind::CrashReport, &dir, &error))?;
        let Some(path) = path else {
            return Ok(CollectedSources::new());
        };
        let text = read_head(SignalKind::CrashReport, &path, CRASH_REPORT_MAX_BYTES)?;
        let modified = modified_at(&path);
        let mut sources = CollectedSources::new();
        sources.push(&path);
        out.sources.push(path.clone());
        out.crash_report = Some(CapturedText {
            path,
            text,
            modified,
        });
        Ok(sources)
    }
}

/// 磁盘类：`hs_err_pid*.log`（HMCL 的空白区，显卡驱动类崩溃的唯一权威证据）。
#[derive(Debug, Clone, Default)]
pub struct HsErrCollector {
    dirs: Vec<PathBuf>,
}

impl HsErrCollector {
    /// 默认扫 `<run_dir>`（JVM 把 hs_err 写在进程工作目录）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 指定候选目录表（**整表替换**，不是追加；给出后不再自动扫 `run_dir`）。
    ///
    /// 典型用法：`HsErrCollector::with_dirs([run_dir.clone(), home_dir])`。
    #[must_use]
    pub fn with_dirs(dirs: impl IntoIterator<Item = PathBuf>) -> Self {
        Self {
            dirs: dirs.into_iter().collect(),
        }
    }
}

impl SignalCollector for HsErrCollector {
    fn kind(&self) -> SignalKind {
        SignalKind::HsErr
    }

    fn collect(
        &self,
        ctx: &CollectionContext,
        out: &mut SignalBundle,
    ) -> Result<CollectedSources, CollectError> {
        let dirs = if self.dirs.is_empty() {
            vec![ctx.run_dir.clone()]
        } else {
            self.dirs.clone()
        };
        let mut newest: Option<PathBuf> = None;
        let mut read_error: Option<(PathBuf, io::Error)> = None;
        for dir in dirs {
            let found = match newest_file(&dir, ctx.started_at, |name| {
                name.starts_with("hs_err_pid") && name.ends_with(".log")
            }) {
                Ok(found) => found,
                Err(error) => {
                    read_error.get_or_insert((dir, error));
                    continue;
                }
            };
            if let Some(path) = found {
                newest = match newest {
                    Some(current) => match (modified_at(&current), modified_at(&path)) {
                        (Some(a), Some(b)) if b <= a => Some(current),
                        _ => Some(path),
                    },
                    None => Some(path),
                };
            }
        }
        let Some(path) = newest else {
            // 一个 hs_err 都没找到：读目录失败（权限 / 不是目录）要如实报，纯缺失不算错误。
            return match read_error {
                Some((dir, error)) => Err(CollectError::io(SignalKind::HsErr, &dir, &error)),
                None => Ok(CollectedSources::new()),
            };
        };
        let text = read_head(SignalKind::HsErr, &path, HS_ERR_MAX_BYTES)?;
        let mut report = hs_err::parse(&text);
        report.path = Some(path.clone());
        let mut sources = CollectedSources::new();
        sources.push(&path);
        out.sources.push(path);
        out.hs_err = Some(report);
        Ok(sources)
    }
}

/// 磁盘类：`logs/latest.log` 尾巴（内存缓冲不够长时的兜底）。
#[derive(Debug, Clone)]
pub struct LatestLogCollector {
    path: Option<PathBuf>,
    max_lines: usize,
    max_bytes: u64,
}

impl Default for LatestLogCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl LatestLogCollector {
    /// 默认读 `<run_dir>/logs/latest.log` 的最后 [`LATEST_LOG_MAX_LINES`] 行
    /// （最多读尾部 [`LATEST_LOG_MAX_BYTES`] 字节）。
    #[must_use]
    pub fn new() -> Self {
        Self {
            path: None,
            max_lines: LATEST_LOG_MAX_LINES,
            max_bytes: LATEST_LOG_MAX_BYTES,
        }
    }

    /// 保留行数上限。
    #[must_use]
    pub fn with_max_lines(mut self, max_lines: usize) -> Self {
        self.max_lines = max_lines.max(1);
        self
    }

    /// 最多读尾部多少字节（超限丢最老的部分；用例用小值就能覆盖「过大」这一档）。
    #[must_use]
    pub fn with_max_bytes(mut self, max_bytes: u64) -> Self {
        self.max_bytes = max_bytes.max(1);
        self
    }

    /// 指定文件。
    #[must_use]
    pub fn with_path(path: impl Into<PathBuf>) -> Self {
        Self {
            path: Some(path.into()),
            ..Self::new()
        }
    }
}

impl SignalCollector for LatestLogCollector {
    fn kind(&self) -> SignalKind {
        SignalKind::Log
    }

    fn collect(
        &self,
        ctx: &CollectionContext,
        out: &mut SignalBundle,
    ) -> Result<CollectedSources, CollectError> {
        let path = self
            .path
            .clone()
            .unwrap_or_else(|| ctx.run_dir.join("logs").join("latest.log"));
        if !path.is_file() {
            return Ok(CollectedSources::new());
        }
        let text = read_tail(SignalKind::Log, &path, self.max_bytes)?;
        let lines = text.lines().collect::<Vec<_>>();
        let start = lines.len().saturating_sub(self.max_lines);
        out.log
            .extend(SignalOrigin::LatestLog, lines[start..].iter().copied());
        let mut sources = CollectedSources::new();
        sources.push(&path);
        out.sources.push(path);
        Ok(sources)
    }
}

/// 目录里最新的匹配文件。
///
/// 目录不存在 = 这一类信号缺失（`Ok(None)`）；其它读目录失败（权限 / 同名文件不是目录）
/// 必须报出来，否则「一类信号没采到」在结果里就变成无声的缺失（M622）。
fn newest_file(
    dir: &Path,
    since: Option<SystemTime>,
    matches: impl Fn(&str) -> bool,
) -> io::Result<Option<PathBuf>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !matches(&name) {
                return None;
            }
            let path = entry.path();
            let modified = modified_at(&path)?;
            if since.is_some_and(|since| modified < since) {
                return None;
            }
            Some((modified, path))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, path)| path))
}

fn modified_at(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}

/// 读文件开头最多 `max_bytes`（崩溃报告 / hs_err 的有效信息都在前部）。
fn read_head(kind: SignalKind, path: &Path, max_bytes: u64) -> Result<String, CollectError> {
    let file = File::open(path).map_err(|error| CollectError::io(kind, path, &error))?;
    let mut bytes = Vec::new();
    file.take(max_bytes)
        .read_to_end(&mut bytes)
        .map_err(|error| CollectError::io(kind, path, &error))?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// 读文件尾部最多 `max_bytes`（`latest.log` 的「取最新一局」语义）。
///
/// 截断点上可能落着半行 / 半个多字节字符，**丢掉第一行**再交回去；否则尾窗第一条
/// 就是一段从中间开始的乱码，还可能把一条证据行的前半截抹掉。
fn read_tail(kind: SignalKind, path: &Path, max_bytes: u64) -> Result<String, CollectError> {
    let mut file = File::open(path).map_err(|error| CollectError::io(kind, path, &error))?;
    let len = file
        .metadata()
        .map_err(|error| CollectError::io(kind, path, &error))?
        .len();
    let truncated = len > max_bytes;
    if truncated {
        file.seek(SeekFrom::Start(len - max_bytes))
            .map_err(|error| CollectError::io(kind, path, &error))?;
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|error| CollectError::io(kind, path, &error))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if !truncated {
        return Ok(text);
    }
    Ok(text
        .find('\n')
        .map_or_else(String::new, |end| text[end + 1..].to_owned()))
}
