//! 「把旧目录的资料搬过来」的状态（M490）：计划 → 用户确认 → 复制 → 收据。
//!
//! ## 为什么状态里**只存摘要**，不存一份可执行的计划
//!
//! core 那两版执行（`dir_migration::copy::execute` 与搬动式 `dir_migration::execute`）都收
//! `&ResolvedData` 并在内部**重新出一次计划**：计划态与执行态之间隔了用户思考的几秒，这期间目标
//! 目录完全可能被别人写进东西。拿一份旧计划直接执行等于绕过「目标非空则拒绝」那条护栏。
//!
//! 这个取舍顺带把「出图夹具」变成无害的：种子（[`Migrate::seed`]）只往 [`Planned`] 里塞一份
//! **摘要**——摘要装不下一份计划，界面上的假数字无法变成一次真写；何况种子态下 [`Migrate::begin`]
//! 直接拒绝执行（用例 `a_seeded_state_never_copies`）。
//!
//! ## 三条纪律
//!
//! 1. **不自动跑**：只有 [`Migrate::plan_at`]（点「看一下要复制什么」）与 [`Migrate::begin`]（点
//!    「复制」）碰磁盘，构造、渲染、改草稿都不碰；
//! 2. **失败要么真回滚、要么说清人工介入**：core 的四个结局一一对应到 [`Outcome`]，界面照实画；
//! 3. **重启语义**：复制完这一节的三个生效值**不动**（`data_state::State::commit_ok` 那条纪律），
//!    收据里另给一句「下次启动才生效」——绝不假装当场切了目录。

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use unlucky_core::platform::data_dir::{DataMode, ResolvedData};
use unlucky_core::platform::dir_migration::copy::{self, CopyOutcome, PlanSummary};
use unlucky_core::platform::dir_migration::DirMigrationOptions;
use unlucky_core::platform::layout::Partition;

/// 计划态：两份解析结果 + 一份**只读**摘要。
///
/// 两份 `ResolvedData` 保留下来只为「执行时把同一对源/目标交给 core 复核」——摘要里的路径是给人看的，
/// 不是执行的输入。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Planned {
    /// 旧根（本进程真的在用的那一份，构造时算出来后就不动了）。
    pub(crate) from: ResolvedData,
    /// 新根（文件里存的那份 = 下次启动会用的那份）。
    pub(crate) to: ResolvedData,
    /// 「要复制多少」：只读扫描出来的数字。
    pub(crate) summary: PlanSummary,
}

/// 一次复制的收据（成功那一支）：每个数字都来自 core 的真实统计。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    /// 源（旧根）。
    pub(crate) from: PathBuf,
    /// 目标（新根）。
    pub(crate) to: PathBuf,
    /// 真的复制成功的文件数。
    pub(crate) files: u64,
    /// 字节数。
    pub(crate) bytes: u64,
    /// 没跟着复制的条目（符号链接等）。
    pub(crate) skipped: u64,
    /// **旧**根的游戏目录（`<旧根>/.minecraft`）：存档与模组真的留在这里（r2 复审 P2-1）。
    ///
    /// 换数据根时游戏目录跟着根走，而迁移只复制 `.ULL` 四分区 ⇒ 存档**不在新根**、在旧根。
    /// 界面上「存档还在哪」这句话必须指向它；指向新根等于给了一个具体但错的落点——
    /// 比不说更坏（用户去看那个目录，是空的）。
    pub(crate) old_game_home: PathBuf,
    /// **新**根的游戏目录（`<新根>/.minecraft`）：下次启动是**空的**（同一条 P2-1 的另一半）。
    ///
    /// 两句话合起来才是完整的真话：「存档仍在 `<旧根>/.minecraft`；新根的同名目录下次启动是空的」。
    pub(crate) new_game_home: PathBuf,
    /// 收据落盘路径（新根 `config/` 下）。
    pub(crate) receipt_path: PathBuf,
    /// 旧根 `redirect.json` 的路径。
    pub(crate) pointer_path: PathBuf,
}

/// 一次复制的结局（界面按分支各画各的那几句）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// 复制完成：收据与旧根指针都写好了，**旧根仍在**。
    Done(Copied),
    /// 计划复核被拒（目标非空 / 旧根不见了）：一个字节都没动。
    Refused {
        /// 目标（说清「哪两个目录之间没有动」）。
        to: PathBuf,
    },
    /// 中途失败**并已回滚**：新根回到「干净」，旧根一字未动。
    RolledBack {
        /// 目标（回滚后它是干净的）。
        to: PathBuf,
        /// 回滚前已复制、随后被撤掉的文件数。
        files: u64,
        /// 同上，字节数。
        bytes: u64,
    },
    /// 回滚也失败：要人工介入（旧根仍是完整的）。
    Stuck {
        /// 目标（可能残留半份副本）。
        to: PathBuf,
        /// 已复制的文件数。
        files: u64,
        /// 已复制的字节数。
        bytes: u64,
    },
}

/// 计划没能出来（每条都直接对应界面上一句话，用户照着就能改）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Blocked {
    /// 没有设置文件，或两个数据根里有一个解析不出来。
    Unresolved,
    /// 旧根与新根是同一个（数据根还没改到别处 / 还没保存）。
    SameRoot,
    /// core 复核拒绝（目标非空、旧根不存在、源目标互相包含）。
    Refused,
}

/// 这一节「搬旧目录」的全部状态。
///
/// `Default` 是空的（不碰磁盘）：这一节的状态住在 `data_state::State` 里，那个结构的 `Default`
/// 已经背了「构造时读一次便携配置」这条唯一的 I/O，这里不再加第二处。
#[derive(Debug, Default)]
pub(crate) struct Migrate {
    /// 已算出的计划（用户还没点确认）。
    planned: Option<Planned>,
    /// 最近一次复制的结局（收据 / 回滚 / 拒绝）。
    outcome: Option<Outcome>,
    /// 上一次出计划的拒绝原因。
    blocked: Option<Blocked>,
    /// 正在后台复制的那些数字（`Some` ⇒ 界面画「复制中…」并隐藏按钮）。
    ///
    /// 另存一份摘要而不是复用 `planned`：复制一开始 `planned` 就被取走了（它要整个 move 进后台
    /// 闭包），而界面还得知道「正在搬多少」。
    running: Option<PlanSummary>,
    /// 出图夹具（`ULL_DATA_MIGRATE_STATE`）：只影响**画什么**，执行一律拒绝。
    seeded: bool,
}

impl Migrate {
    /// 计划（`None` = 还没点过「看一下要复制什么」）。
    #[must_use]
    pub(crate) fn planned(&self) -> Option<&Planned> {
        self.planned.as_ref()
    }

    /// 最近一次的结局。
    #[must_use]
    pub(crate) fn outcome(&self) -> Option<&Outcome> {
        self.outcome.as_ref()
    }

    /// 上一次出计划被拒的原因。
    #[must_use]
    pub(crate) fn blocked(&self) -> Option<Blocked> {
        self.blocked
    }

    /// 正在后台复制吗（`Some` = 界面画「复制中…」并隐藏按钮）。
    #[must_use]
    pub(crate) fn busy(&self) -> Option<&PlanSummary> {
        self.running.as_ref()
    }

    /// 清掉计划与收据（改草稿、保存成功之后调：它们说的是上一次那份配置）。
    pub(crate) fn reset(&mut self) {
        self.planned = None;
        self.outcome = None;
        self.blocked = None;
        // `running` **不清**：后台那一次还在跑，它的结果回来时仍然要走 `finish` 落成结局。
    }

    /// 出计划：**只读**（core 的 `summary` 只扫盘，不建目录、不写文件）。
    ///
    /// 两份解析结果任缺一份（没有设置文件 / 某个根解析不出来）→ [`Blocked::Unresolved`]；
    /// 两个根是同一组目录 → [`Blocked::SameRoot`]（还没把数据根改到别处，没东西可搬）。
    pub(crate) fn plan_at(&mut self, from: Option<ResolvedData>, to: Option<ResolvedData>) {
        self.outcome = None;
        let (Some(from), Some(to)) = (from, to) else {
            self.planned = None;
            self.blocked = Some(Blocked::Unresolved);
            return;
        };
        if from.same_target(&to) {
            self.planned = None;
            self.blocked = Some(Blocked::SameRoot);
            return;
        }
        match copy::summary(&from, &to, &DirMigrationOptions::default()) {
            Ok(summary) => {
                self.blocked = None;
                self.planned = Some(Planned { from, to, summary });
            }
            Err(error) => {
                eprintln!("[settings] 迁移计划被拒：{error}");
                self.planned = None;
                self.blocked = Some(Blocked::Refused);
            }
        }
    }

    /// 取走计划、进入「复制中」——**产品路径的第一步**（第二步在后台线程，第三步是 [`Migrate::finish`]）。
    ///
    /// 返回 `None` = 没有可执行的计划。包括出图种子态：种子里的路径与数字都不是真值，
    /// 一个字节都不许写（用例 `a_seeded_state_never_copies` 守着）。
    ///
    /// 计划当场作废（执行过的计划不能再点一次）。
    pub(crate) fn begin(&mut self) -> Option<Planned> {
        let planned = self.planned.take()?;
        if self.seeded {
            eprintln!("[settings] 出图种子状态下不执行迁移");
            self.outcome = Some(Outcome::Refused {
                to: planned.to.launcher_home.clone(),
            });
            return None;
        }
        self.running = Some(planned.summary.clone());
        self.blocked = None;
        Some(planned)
    }

    /// **产品路径的第三步**：后台结果回来，退出「复制中」并落成结局。
    pub(crate) fn finish(&mut self, outcome: Outcome) {
        self.running = None;
        self.blocked = None;
        self.outcome = Some(outcome);
    }

    /// core 的结局 + 那一份计划 → 界面结局（纯函数；后台线程里跑的就是它）。
    ///
    /// `game_home` 取**目标**侧的（下次启动会用的那个游戏目录）：收据要说「它没被搬」并给出路径。
    #[must_use]
    pub(crate) fn outcome_of(copy: CopyOutcome, planned: &Planned) -> Outcome {
        match copy {
            CopyOutcome::Done(receipt) => Outcome::Done(Copied {
                from: receipt.from,
                to: receipt.to,
                files: receipt.files,
                bytes: receipt.bytes,
                skipped: receipt.skipped,
                old_game_home: planned.from.game_home.clone(),
                new_game_home: planned.to.game_home.clone(),
                receipt_path: receipt.receipt_path,
                pointer_path: receipt.pointer_path,
            }),
            CopyOutcome::Refused { reason } => {
                eprintln!("[settings] 迁移被拒：{reason}");
                Outcome::Refused {
                    to: planned.to.launcher_home.clone(),
                }
            }
            CopyOutcome::RolledBack {
                cause,
                files,
                bytes,
            } => {
                eprintln!("[settings] 迁移失败已回滚：{cause}（撤掉 {files} 个文件）");
                Outcome::RolledBack {
                    to: planned.to.launcher_home.clone(),
                    files,
                    bytes,
                }
            }
            CopyOutcome::Stuck {
                cause,
                files,
                bytes,
            } => {
                eprintln!("[settings] 迁移失败且回滚失败，需要人工介入：{cause}");
                Outcome::Stuck {
                    to: planned.to.launcher_home.clone(),
                    files,
                    bytes,
                }
            }
        }
    }

    /// 测试用：把「取计划 → 复制 → 落结局」三步同步跑完。
    ///
    /// 产品路径由 iced 在**执行器线程**上跑同样的三步（`Task::perform`，见
    /// `app/update/settings/general.rs`）；这里去掉线程只是因为用例不需要它，三步本身同一份代码。
    #[cfg(test)]
    pub(crate) fn run_now(&mut self) {
        let Some(planned) = self.begin() else {
            return;
        };
        self.finish(execute_offthread(planned));
    }

    /// 出图夹具 `ULL_DATA_MIGRATE_STATE=<plan|running|done>`（只给 `--screenshot` 用，D30 可复现）。
    ///
    /// 三档对应三张图：计划态（「要复制多少」+ 两颗按钮）/ 复制中（按钮消失、只剩一句进度）/
    /// 完成态（收据五行）。与 `ULL_JAVA_STATE` 同一族：只影响这一次进程，产品路径不设它。
    ///
    /// 与那一族的**唯一差别**：那个开关要被 `App` 的 `options.screenshot` 判一次，而这一节的
    /// 状态在 `Groups::default()` 里就构造完了（页面层拿不到 `options`）。所以这里只判环境变量本身，
    /// 安全性因此**不靠那个判断**，靠两条硬事实：①种子只塞摘要（装不下可执行的计划）；
    /// ②[`Migrate::begin`] 在种子态下直接拒绝执行。
    #[must_use]
    pub(crate) fn seed(raw: &str) -> Option<Self> {
        let from = ResolvedData {
            mode: DataMode::Custom,
            launcher_home: PathBuf::from("C:/ULL-evidence/old/.ULL"),
            game_home: PathBuf::from("C:/ULL-evidence/old/.minecraft"),
            redirected_from: None,
        };
        let to = ResolvedData {
            mode: DataMode::Custom,
            launcher_home: PathBuf::from("D:/ULL-data/.ULL"),
            game_home: PathBuf::from("D:/ULL-data/.minecraft"),
            redirected_from: None,
        };
        let summary = PlanSummary {
            from: from.launcher_home.clone(),
            to: to.launcher_home.clone(),
            partitions: vec![
                Partition::Config,
                Partition::Data,
                Partition::Logs,
                Partition::Cache,
            ],
            files: 1_284,
            bytes: 1_934_522_368,
            skipped: 0,
        };
        let mut seeded = Self {
            planned: Some(Planned { from, to, summary }),
            outcome: None,
            blocked: None,
            running: None,
            seeded: true,
        };
        match raw.trim() {
            "plan" => Some(seeded),
            // 复制中：`planned` 已被取走（按钮不该在），只剩一句「正在复制 N 个文件…」。
            "running" => {
                let summary = seeded
                    .planned
                    .as_ref()
                    .map(|planned| planned.summary.clone())?;
                seeded.planned = None;
                seeded.running = Some(summary);
                Some(seeded)
            }
            "done" => {
                seeded.planned = None;
                seeded.outcome = Some(Outcome::Done(Copied {
                    from: PathBuf::from("C:/ULL-evidence/old/.ULL"),
                    to: PathBuf::from("D:/ULL-data/.ULL"),
                    files: 1_284,
                    bytes: 1_934_522_368,
                    skipped: 0,
                    old_game_home: PathBuf::from("C:/ULL-evidence/old/.minecraft"),
                    new_game_home: PathBuf::from("D:/ULL-data/.minecraft"),
                    receipt_path: PathBuf::from("D:/ULL-data/.ULL/config/migration-receipt.json"),
                    pointer_path: PathBuf::from("C:/ULL-evidence/old/.ULL/redirect.json"),
                }));
                Some(seeded)
            }
            _ => None,
        }
    }
}

/// **后台线程里跑的那一段**：一整次复制（纯阻塞 IO，不碰任何界面状态）。
///
/// 它是自由函数、而不是 `Migrate` 的方法，就为了让 `Task::perform` 能把 `Planned` 整个 move 进去、
/// 拿回一个可以跨线程传的 [`Outcome`]。UI 线程在复制期间**一直可用**——与仓库里
/// `settings/java/scan.rs` 的 `ScanSlot`（连一次 Java 扫盘都不许压在 UI 线程上）同一条口径。
///
/// 为什么必须这么做（M490 r1 复审第二条）：几分钟不动的窗口会让用户**结束进程**，那时既没有回滚、
/// 新根又留半份副本，而配置早已指向新根——下次启动读到半份数据，正是这条 mission 要防的画面。
#[must_use]
pub(crate) fn execute_offthread(planned: Planned) -> Outcome {
    let outcome = copy::execute(
        &planned.from,
        &planned.to,
        &DirMigrationOptions::default(),
        now_ms(),
    );
    Migrate::outcome_of(outcome, &planned)
}

/// 当前毫秒（since UNIX_EPOCH；收据里的 `applied_at_ms` 用它）。
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "state/tests.rs"]
mod tests;
