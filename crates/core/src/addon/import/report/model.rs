//! 导入报告的数据模型与基础谓词。

use std::path::PathBuf;

use serde::Serialize;

use super::super::error::ImportError;
use super::super::stage::RollbackOutcome;
use super::{
    ConflictChoice, ConflictFile, ImportIssue, ImportStatus, ImportedFile, LoaderTarget,
    MissingFile, ProcessorSummary, RegisteredInstance, RejectedComponent,
};

/// 一次导入的完整结果。
#[derive(Debug, Clone, Serialize)]
pub struct ImportReport {
    /// 三态。
    pub status: ImportStatus,
    /// 命中的格式 id（`curseforge` / `modrinth` / `multimc`）。
    pub format: Option<String>,
    /// 包名。
    pub pack_name: Option<String>,
    /// 包版本。
    pub pack_version: Option<String>,
    /// 游戏版本。
    pub game_version: Option<String>,
    /// 加载器安装计划输入（没有加载器时 `None` = 纯原版）。
    pub loader: Option<LoaderTarget>,
    /// 实例绑定的版本 id。
    pub version_id: Option<String>,
    /// 清单声明的加载器**这次真的装上了**吗（M311 第六跳）。
    ///
    /// `false` 有两种来源，都由注记说清：①清单没有加载器（纯原版包，没什么可装）；
    /// ②清单声明了加载器但这次没装（没接安装器），此时 [`ImportReport::loader`] 为 `Some`
    /// 而这一位为 `false` —— 界面据此提示「这个版本的加载器还没装」，不许画成一切正常。
    /// 装不上的情形**不落在这里**：那是致命失败（`error` 的 `import_loader`），实例压根不登记。
    pub loader_installed: bool,
    /// 第六跳 processor 链的逐步骤结果（M321）：`None` = 这次没有 processor 段，
    /// `Some` 时**每一步都在里面**（含跳过的步）。「链跑完了却什么也不说」正是本 mission
    /// 要消灭的缺口，界面与 `--json` 都读这一位。
    pub processors: Option<ProcessorSummary>,
    /// 目标实例目录。
    pub target: PathBuf,
    /// 落地的文件（含 `SkippedIdentical`）。
    pub files: Vec<ImportedFile>,
    /// 冲突清单。
    pub conflicts: Vec<ConflictFile>,
    /// 缺文件清单（容忍）。
    pub missing: Vec<MissingFile>,
    /// MultiMC 不支持的 component（逐项）。
    pub rejected_components: Vec<RejectedComponent>,
    /// 注记（**每条带级别**：`Warning` = 要用户处理，`Note` = 事实陈述；M339）。
    pub warnings: Vec<ImportIssue>,
    /// 致命错误（`status == Failed` 时必有）。
    pub error: Option<ImportError>,
    /// 登记的实例。
    pub registered: Option<RegisteredInstance>,
    /// 回滚结果（只有真的执行过回滚才有）。[`ImportReport::rolled_back`] 只在它**完整**时为真。
    pub rollback: Option<RollbackOutcome>,
    /// `instance.cfg` 里受开关门控的内存上限（MB；仅 MultiMC / Prism 有）。
    pub max_memory_mb: Option<u64>,
    /// 本次写入的字节数。
    pub bytes_written: u64,
    /// 是否已确认"目标目录与导入前一致"：回滚**完整**完成、或从未写过目标目录时为 `true`；
    /// 回滚有失败项时为 `false`（失败项在 [`ImportReport::rollback`] 里）。
    pub rolled_back: bool,
}

impl ImportReport {
    /// 一次尚未发生任何事的空报告（失败路径的起点）。
    #[must_use]
    pub fn empty(target: PathBuf) -> Self {
        Self {
            status: ImportStatus::Success,
            format: None,
            pack_name: None,
            pack_version: None,
            game_version: None,
            loader: None,
            version_id: None,
            loader_installed: false,
            processors: None,
            target,
            files: Vec::new(),
            conflicts: Vec::new(),
            missing: Vec::new(),
            rejected_components: Vec::new(),
            warnings: Vec::new(),
            error: None,
            registered: None,
            rollback: None,
            max_memory_mb: None,
            bytes_written: 0,
            rolled_back: false,
        }
    }

    /// 真正写了盘的文件数。
    #[must_use]
    pub fn installed(&self) -> usize {
        self.files.iter().filter(|file| file.action.wrote()).count()
    }

    /// 是否"部分成功"。
    ///
    /// 判据是**结果对用户是否干净**：有"搞不到"的文件，或有保留了用户文件的冲突（说明整合包
    /// 与磁盘内容不一致）都不是干净的成功。用户选了"覆盖"的冲突不算——那侧的意图已落实。
    #[must_use]
    pub fn is_partial(&self) -> bool {
        !self.missing.is_empty()
            || self
                .conflicts
                .iter()
                .any(|conflict| conflict.choice == ConflictChoice::KeepUser)
    }

    /// 按 `error` / `missing` / `conflicts` 收敛三态（**唯一**算状态的地方）。
    pub fn finish_status(&mut self) {
        self.status = if self.error.is_some() {
            ImportStatus::Failed
        } else if self.is_partial() {
            ImportStatus::Partial
        } else {
            ImportStatus::Success
        };
    }

    /// 记一条致命错误并把状态落到 `Failed`。
    pub fn fail(&mut self, error: ImportError) {
        self.error = Some(error);
        self.status = ImportStatus::Failed;
    }
}
