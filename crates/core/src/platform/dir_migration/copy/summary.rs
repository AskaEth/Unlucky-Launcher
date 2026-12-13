//! 复制式迁移的**计划摘要**（只读扫描）：`summary()` 与它数树的那个函数。
//!
//! 从 `copy.rs` 拆出来的（M490 r1）：那个文件加完失败缝与回滚文档就越过 400 行硬线，而这两件
//! 是**纯只读**的一整块（`read_dir` + `metadata`，一个字节都不写），拆出去零行为变化。
//!
//! 口径与 `copy_tree` 逐条对齐（同一套「只算普通文件、链接计入 skipped」），否则「计划说 1,284、
//! 收据说 1,283」这种不一致会从两个实现之间漏出来。

use std::path::{Path, PathBuf};

use super::super::super::data_dir::ResolvedData;
use super::super::super::error::{PlatformError, PlatformResult};
use super::super::super::layout::Partition;
use super::super::{plan, DirMigrationOptions};

/// 计划摘要：一次**只读**扫描出来的「要复制多少」。
///
/// 只读：本结构由 [`summary`] 产出，而 `summary` 只 `read_dir` + `metadata`，不建目录、不写文件
/// （用例 `summary_writes_nothing` 把整棵树的字节数在前后各数一遍）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanSummary {
    /// 源（旧根）。
    pub from: PathBuf,
    /// 目标（新根）。
    pub to: PathBuf,
    /// 会被复制的分区（按复制顺序：`config` → `data` → `logs` → `cache`）。
    pub partitions: Vec<Partition>,
    /// 普通文件数。
    pub files: u64,
    /// 这些文件的字节数之和。
    pub bytes: u64,
    /// 不跟着复制的条目数（符号链接与其它特殊文件；口径见 `copy_tree` 的取舍）。
    pub skipped: u64,
}

/// 计划摘要：校验能迁 + 扫一遍源，算出「几个文件 / 多大」。
///
/// 不写任何字节（用例守着）。校验规则与 [`super::plan`] 完全同一份——这里只是多走一遍树。
///
/// # Errors
/// 同 [`super::plan`]；另加扫描源树时的 [`PlatformError::Io`]。
pub fn summary(
    from: &ResolvedData,
    to: &ResolvedData,
    options: &DirMigrationOptions,
) -> PlatformResult<PlanSummary> {
    let plan = plan(from, to, options)?;
    let mut files = 0;
    let mut bytes = 0;
    let mut skipped = 0;
    for step in &plan.steps {
        count_tree(&step.source, &mut files, &mut bytes, &mut skipped)?;
    }
    Ok(PlanSummary {
        from: plan.from.launcher_home,
        to: plan.to.launcher_home,
        partitions: plan.steps.iter().map(|step| step.partition).collect(),
        files,
        bytes,
        skipped,
    })
}

/// 数一棵树的普通文件与字节（只读；口径与 `super::copy_tree` 逐条对齐，否则计划数与收据数会对不上）。
fn count_tree(
    dir: &Path,
    files: &mut u64,
    bytes: &mut u64,
    skipped: &mut u64,
) -> PlatformResult<()> {
    let entries = std::fs::read_dir(dir).map_err(|error| PlatformError::Io {
        path: dir.to_path_buf(),
        source: error,
    })?;
    for entry in entries {
        let entry = entry.map_err(|error| PlatformError::Io {
            path: dir.to_path_buf(),
            source: error,
        })?;
        let kind = entry.file_type().map_err(|error| PlatformError::Io {
            path: entry.path(),
            source: error,
        })?;
        if kind.is_dir() {
            count_tree(&entry.path(), files, bytes, skipped)?;
        } else if kind.is_file() {
            let len = entry
                .metadata()
                .map_err(|error| PlatformError::Io {
                    path: entry.path(),
                    source: error,
                })?
                .len();
            *files += 1;
            *bytes += len;
        } else {
            *skipped += 1;
        }
    }
    Ok(())
}
