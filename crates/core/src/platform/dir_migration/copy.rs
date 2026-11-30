//! 复制式数据目录迁移：**只复制、绝不删旧根**（M490 的产品口径）。
//!
//! ## 与 [`super::execute`]（搬动式）的分工
//!
//! `super` 那一版是 `DevDocs/PlanDoc/04-data-and-config.md` §1 的原始口径——「移动 + 原地留
//! `redirect.json` 指针」：同盘走 `rename`（源当场消失），跨盘走「复制 + 删源」。它今天**没有产品
//! 调用点**（只有 `crates/core/tests/setting/dir_migration.rs` 在用），因为「把用户的数据目录搬走 +
//! 删源」是不可逆操作里风险最高的一类：一旦搬了一半、回滚又失败，用户看到的是资料凭空消失。
//!
//! 设置页那条**显式动作**（用户点按钮才跑）走本模块。三条硬保证逐条对应实现：
//!
//! | 保证 | 怎么做到 |
//! |---|---|
//! | **绝不删旧数据** | 本文件里没有任何对源路径的写/删调用（唯一写源的地方是最后写 `redirect.json` 指针）；搬运只有 `std::fs::copy` |
//! | **失败必须真回滚** | 逆序删掉**这一次新建的目标分区**，回到「新根干净、旧根一字未动」；回滚本身失败升级为 [`CopyOutcome::Stuck`] 要求人工介入 |
//! | **收据可核** | 文件数与字节数来自 `std::fs::copy` 的**返回值**与逐条 `read_dir`，不是估的、不是四舍五入的 |
//!
//! ## 回滚为什么敢 `remove_dir_all`（以及它删的到底是什么）
//!
//! 删的**只**是这次执行里自己新建的目标分区目录：`super::plan` 已经要求目标根为空或不存在
//! （`is_non_empty_dir` 拒绝非空），所以 `to/config` `to/data` `to/logs` `to/cache` 在本次执行前
//! 全都不存在——`copy_step` 自己还会再判一次「目标已存在就拒绝合并」。因此回滚删掉的就是本次复制
//! 出来的那份副本，**旧根里那份原件不在任何待删清单里**。
//!
//! ⚠️ **登记时机是这个保证的命门**（M490 r1 P1-1）：清单必须在 `create_dir_all` **之前**收下那个
//! 目标路径，而不是等整棵树复制成功再收。反例（上一版就是这样）：复制 `data/` 到一半失败时，
//! `data/` 的目标目录已经建出来、里面躺着半份文件，却不在清单里 ⇒ 回滚「成功」了但新根不干净，
//! 而 `plan()` 的「目标非空则拒绝」会让用户**永久重试失败**、界面上还写着「两边都回到原样」。
//! 用例 `a_failure_inside_a_partition_leaves_the_new_root_clean` 用测试缝把这条钉死。
//!
//! ## 为什么 `execute` 收 `ResolvedData` 而不是一份 [`super::DirMigrationPlan`]
//!
//! 确认那一刻**重新出一次计划**：计划态与执行态之间隔了用户思考的几秒，这期间目标目录完全可能
//! 被别人写进东西（另一种启动器、另一个窗口、手动拷进去的文件）。拿一份旧计划直接执行，等于把
//! 「目标非空则拒绝」这条护栏跳过去。界面因此只需保存**摘要**（[`PlanSummary`]）——它装不下可执行
//! 的计划，也就无法把「界面上的假数字」变成一次真写的风险（出图夹具用的正是这一点，见
//! `pages/settings/general/migrate.rs` 的种子说明）。

use std::io;
use std::path::{Path, PathBuf};

use super::super::data_dir::ResolvedData;
use super::super::error::{PlatformError, PlatformResult};
use super::super::layout::{LauncherLayout, Partition};
use super::super::receipt::{self, MigrationReceipt};
use super::super::redirect::{self, RedirectPointer, REDIRECT_SCHEMA_VERSION};
use super::{plan, DirMigrationOptions};

/// 「要复制多少」那一段单开一个文件：`copy.rs` 加完 r1 的失败缝与文档已经贴到 400 行硬线。
mod summary;

pub use summary::{summary, PlanSummary};

/// 完成后的收据：每个数字都是这一次真复制出来的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyReceipt {
    /// 源（旧根）。
    pub from: PathBuf,
    /// 目标（新根）。
    pub to: PathBuf,
    /// 已复制的分区（按复制顺序）。
    pub partitions: Vec<Partition>,
    /// 真的复制成功的普通文件数。
    pub files: u64,
    /// 这些文件的字节数之和（`std::fs::copy` 的返回值累加）。
    pub bytes: u64,
    /// 没跟着复制的条目数（见 [`PlanSummary::skipped`]）。
    pub skipped: u64,
    /// 收据落盘路径（写在**新根**的 `config/` 下）。
    pub receipt_path: PathBuf,
    /// 旧根指针落盘路径（`<旧根>/redirect.json`）。
    pub pointer_path: PathBuf,
}

/// 一次复制式迁移的结局。四个分支都带**可核的数字**，界面照实画。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyOutcome {
    /// 全部复制完成，收据与旧根指针都写好了。**旧根仍在**（原件没被删、没被改）。
    Done(CopyReceipt),
    /// 计划复核被拒：一个字节都没动（目标非空 / 旧根不存在 / 源目标互相包含…）。
    Refused {
        /// 原始原因（core 的中文 `Display`，只进日志；界面用目录里的一句话）。
        reason: String,
    },
    /// 中途失败，**已回滚**：新根回到「不存在或空」，旧根一字未动。
    RolledBack {
        /// 原始失败原因（只进日志）。
        cause: String,
        /// **撤掉了多少**文件（= 回滚前已复制成功的文件数；写了一半的那些随目录一起删，不计入）。
        ///
        /// 语义选「撤掉了多少」而不是「试过多少」（M490 r1 P1-1 的第 3 条）：界面那句话说的是
        /// 「复制过的又被撤掉了」，而用户真正要核的是「新根里还剩什么」——剩 0 个，所以报撤掉的数。
        files: u64,
        /// 撤掉的那些文件的字节数。
        bytes: u64,
    },
    /// 回滚也失败：目标侧可能残留半份副本，需要人工介入（**旧根仍是完整的**）。
    Stuck {
        /// 原始失败 + 回滚失败串起来的原因（只进日志）。
        cause: String,
        /// 已复制的文件数。
        files: u64,
        /// 已复制的字节数。
        bytes: u64,
    },
}

/// 执行：复核 → 逐分区**复制** → 写收据 + 旧根指针；任何一步失败都逆序回滚。
///
/// 收据 / 指针写不进去也回滚：宁可「新根干净、什么都没发生」，也不留一份「数据复制了但没有任何
/// 记录」的中间态（下次启动看到新根里有数据、旧根里也有，用户无法判断哪份是活的）。
#[must_use]
pub fn execute(
    from: &ResolvedData,
    to: &ResolvedData,
    options: &DirMigrationOptions,
    now_ms: u64,
) -> CopyOutcome {
    // 1. 复核（`plan` 只读）：不复用界面那份摘要——见模块文档「为什么 execute 收 ResolvedData」。
    let plan = match plan(from, to, options) {
        Ok(plan) => plan,
        Err(error) => {
            return CopyOutcome::Refused {
                reason: error.to_string(),
            }
        }
    };

    // 2. 逐分区复制。`created` 只装**这一次新建**的目标分区（回滚清单），由 `copy_step` 在
    //    **建目录之前**登记——失败分区自己在里面，见模块文档那条 ⚠️。
    let mut created: Vec<PathBuf> = Vec::new();
    let mut files = 0;
    let mut bytes = 0;
    let mut skipped = 0;
    for step in &plan.steps {
        if let Err(error) = copy_step(
            &step.source,
            &step.target,
            &mut created,
            &mut files,
            &mut bytes,
            &mut skipped,
        ) {
            return rollback(&created, files, bytes, error);
        }
    }

    // 3. 收据 + 指针。
    let from_layout = LauncherLayout::new(plan.from.launcher_home.clone());
    let to_layout = LauncherLayout::new(plan.to.launcher_home.clone());
    let receipt_path = to_layout.migration_receipt();
    let pointer_path = from_layout.redirect_path();
    if let Err(error) = write_records(&plan, &to_layout, &from_layout, now_ms) {
        // 收据 / 指针落不了盘：把副本撤掉（`config/` 可能是为写收据才建的，也一并撤）。
        let mut targets = created;
        targets.push(to_layout.config());
        return rollback(&targets, files, bytes, error);
    }

    CopyOutcome::Done(CopyReceipt {
        from: plan.from.launcher_home,
        to: plan.to.launcher_home,
        partitions: plan.steps.iter().map(|step| step.partition).collect(),
        files,
        bytes,
        skipped,
        receipt_path,
        pointer_path,
    })
}

/// 写收据（新根 `config/migration-receipt.json`）+ 旧根 `redirect.json` 指针。
///
/// 两件事放在一个函数里：它们同属「这次迁移留痕」这一件事，只写一半就是半迁移。
fn write_records(
    plan: &super::DirMigrationPlan,
    to_layout: &LauncherLayout,
    from_layout: &LauncherLayout,
    now_ms: u64,
) -> PlatformResult<()> {
    std::fs::create_dir_all(to_layout.config()).map_err(|error| PlatformError::Io {
        path: to_layout.config(),
        source: error,
    })?;
    let receipt = MigrationReceipt::data_dir_move(
        plan.from.launcher_home.clone(),
        plan.to.launcher_home.clone(),
        now_ms,
    );
    receipt::write(&to_layout.migration_receipt(), &receipt)?;
    let pointer = RedirectPointer {
        schema_version: REDIRECT_SCHEMA_VERSION,
        mode: plan.to.mode,
        launcher_home: plan.to.launcher_home.clone(),
        game_home: plan.to.game_home.clone(),
        migrated_at_ms: now_ms,
    };
    redirect::write(from_layout.home(), &pointer)?;
    Ok(())
}

/// 逆序删掉**这次新建的目标分区**，回到「新根干净、旧根不动」。
///
/// `targets` 里每一项都由 [`copy_step`] 亲手建出来（它先判过「不存在」），所以删它们是撤销自己的
/// 写入，而不是删用户的数据。旧根路径不会出现在这个清单里（`copy_step` 只往 `step.target` 写）。
fn rollback(targets: &[PathBuf], files: u64, bytes: u64, cause: PlatformError) -> CopyOutcome {
    for target in targets.iter().rev() {
        if let Err(error) = remove_created(target) {
            return CopyOutcome::Stuck {
                cause: format!("{cause}；回滚 {} 失败：{error}", target.display()),
                files,
                bytes,
            };
        }
    }
    CopyOutcome::RolledBack {
        cause: cause.to_string(),
        files,
        bytes,
    }
}

/// 删一个「本次新建」的目录；它已经不在（没建出来 / 已删）算成功。
///
/// 「不在」有两种说法：路径上什么都没有（`NotFound`），或路径的**某一级父级是普通文件**
/// （Unix 的 `NotADirectory` / ENOTDIR）。后者是本模块失败注入的现实形态——目标根被一个普通文件
/// 占着时，`create_dir_all` 与 `remove_dir_all` 都报 ENOTDIR：这个目录**从来没建出来过**，回滚无事
/// 可做。把它当成回滚失败会误报 [`CopyOutcome::Stuck`]（要求人工介入），而盘上其实一个字节都没动。
fn remove_created(target: &Path) -> io::Result<()> {
    match std::fs::remove_dir_all(target) {
        Ok(()) => Ok(()),
        Err(error) if is_absent(target, &error) => Ok(()),
        Err(error) => Err(error),
    }
}

/// 这个删除错误是不是「路径本来就不存在」。
///
/// `NotADirectory` 有歧义：父级是普通文件时目标不可能存在（算成功），而**目标自己**是普通文件时
/// 它是真实阻碍——有人把我们登记要撤的位置占成了文件，回滚必须报失败。两者在 `remove_dir_all`
/// 眼里是同一个错误码，用 `symlink_metadata` 区分：父级是文件时它拿不到 metadata，目标自己是文件
/// 时拿得到（符号链接同理不碰）。
fn is_absent(target: &Path, error: &io::Error) -> bool {
    match error.kind() {
        io::ErrorKind::NotFound => true,
        io::ErrorKind::NotADirectory => std::fs::symlink_metadata(target).is_err(),
        _ => false,
    }
}

/// 复制一个分区：**预检 → 登记到撤销清单 → 才开始写**（顺序不能换，见下）。
///
/// - 源里没有这个分区：没东西要复制，不算失败，**不登记**（目标目录压根不会建）；
/// - 目标已有同名分区：**拒绝合并**（两个数据目录各有一份 `data/`，合并出来的东西没人能解释），
///   且**绝不登记**——那目录不是我们写的，回滚时一个字都不许动它；
/// - 其余情况：先 `created.push(target)`，再复制。失败时调用方的 `rollback` 一定会看见它
///   （M490 r1 P1-1：上一版等整棵树成功才登记，于是「在 data/ 里失败」会留下一半文件且无人撤销）。
fn copy_step(
    source: &Path,
    target: &Path,
    created: &mut Vec<PathBuf>,
    files: &mut u64,
    bytes: &mut u64,
    skipped: &mut u64,
) -> PlatformResult<()> {
    if !source.is_dir() {
        return Ok(());
    }
    if target.exists() {
        return Err(PlatformError::MigrationRefused {
            reason: format!("目标已存在，拒绝合并: {}", target.display()),
        });
    }
    // 登记在 `create_dir_all` 之前：从这一行起，这个路径就是「我们写的」，失败必须撤。
    created.push(target.to_path_buf());
    copy_tree(source, target, files, bytes, skipped).map_err(|error| PlatformError::Io {
        path: target.to_path_buf(),
        source: error,
    })
}

/// 递归复制：**只读源、只写目标**。
///
/// 取舍（与 `super::copy_tree` 一致）：不跟随符号链接——跟进去可能把一个外部大目录整棵拖进数据根，
/// 而且那条路径回溯起来没有边界。特殊条目**计入 `skipped`** 而不是静默跳过，界面照实说。
fn copy_tree(
    from: &Path,
    to: &Path,
    files: &mut u64,
    bytes: &mut u64,
    skipped: &mut u64,
) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let destination = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &destination, files, bytes, skipped)?;
        } else if kind.is_file() {
            // 测试缝：让第 N+1 个文件当场失败（CI 在 Linux 上造不出 Windows 文件锁，见 `seam`）。
            #[cfg(test)]
            seam::before_file()?;
            // 返回值 = 真的写过去多少字节（不是 `metadata().len()`：稀疏文件、并发改写都对不上）。
            *bytes += std::fs::copy(entry.path(), &destination)?;
            *files += 1;
        } else {
            *skipped += 1;
        }
    }
    Ok(())
}

/// 复制过程的**可注入失败缝**（M490 r1 P1-1）。
///
/// 为什么需要它：这条 P1 的真实触发条件是 Windows 上的独占文件锁（启动器自己正在写 `data/`、
/// 杀软临时锁住某个 jar），而 CI 跑在 Linux 上根本造不出那种锁。复审用锁复现出了「回滚报成功、
/// 新根留残骸」，本模块把这个失败面变成**确定性**的：装好后第 N+1 个文件的复制当场报错。
///
/// 只管测试：`#[cfg(test)]` 之外不存在，产品路径连编译都看不到它；预算用 `thread_local`（用例
/// 并行跑，全局静态会串味到别的用例里）。
#[cfg(test)]
mod seam {
    use std::cell::Cell;

    thread_local! {
        /// 还允许成功复制几个文件；`u64::MAX` = 不炸。
        static BUDGET: Cell<u64> = const { Cell::new(u64::MAX) };
    }

    /// 装好失败缝：**再成功复制 `after` 个文件之后**，下一次复制报错。
    pub(super) fn arm(after: u64) {
        BUDGET.with(|budget| budget.set(after));
    }

    /// 拆掉失败缝。
    pub(super) fn disarm() {
        BUDGET.with(|budget| budget.set(u64::MAX));
    }

    /// 每复制一个文件前问一次：预算用完了就报错（模拟那一刻 IO 失败）。
    pub(super) fn before_file() -> std::io::Result<()> {
        BUDGET.with(|budget| {
            let left = budget.get();
            if left == 0 {
                return Err(std::io::Error::other("注入的复制失败（测试缝）"));
            }
            if left != u64::MAX {
                budget.set(left - 1);
            }
            Ok(())
        })
    }
}

#[cfg(test)]
#[path = "copy/tests.rs"]
mod tests;
