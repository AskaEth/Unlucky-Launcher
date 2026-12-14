//! 预检 / 完成 / 失败 / 事件态（K8 从 `dto/adopt.rs` 拆出守 400 行硬线）。
//!
//! 拆分是**纯搬移**：字段、`apply` 的优先级与 `stage()` 的行为逐字未变；只给
//! [`AdoptFailureView`] 加了 `reason`（`#[serde(default)]`，老事件仍然能反序列化）。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{AdoptEvent, AdoptIsolationView, AdoptProblemView, AdoptScanView, AdoptTargetView};
use crate::dto::Reason;

/// 预检结果：落点 + 后果原文 + 将写的展示名。**零写盘**。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdoptPlanView {
    /// 版本 id
    pub version_id: String,
    /// 将写进档案的展示名（空名已回落到版本 id）
    pub name: String,
    /// 运行目录选择
    pub target: AdoptTargetView,
    /// 生效隔离档
    pub isolation: AdoptIsolationView,
    /// **生效运行目录**（可能是顺延后的 `-2`/`-3`；页面不许自己派生）
    pub run_dir: PathBuf,
    /// 人读提示（含 `target_notes()` 的原文：共享档/版本目录档会把玩家数据写进别人的目录）
    pub notes: Vec<String>,
}

/// 登记完成。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdoptDoneView {
    /// 实例 id（配置根 = 稳定 UUID；外部根 = `ext-<fnv64(根键, 版本)>`，M729）
    pub instance_id: String,
    /// 展示名
    pub name: String,
    /// 绑定的版本 id
    pub version_id: String,
    /// 生效隔离档
    pub isolation: AdoptIsolationView,
    /// 生效运行目录（**唯一来源**：启动时用的就是它）
    pub run_dir: PathBuf,
    /// 是否新建了缺省运行目录（`false` = 目录已存在但为空、直接复用）
    pub dir_created: bool,
    /// 人读提示（与预检同一份）
    pub notes: Vec<String>,
}

/// 一次失败（整次调用，不是单条候选问题）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdoptFailureView {
    /// 渲染码：与 [`Self::reason`] 的 `code` **同源**，都是 `AdoptError::effective_code()`
    /// （清洗后为空时是 `adopt.failure.path_missing`，否则是 `adopt_not_adoptable` /
    /// `adopt_duplicate_name` / `adopt_target_not_empty` …）。
    pub code: String,
    /// 人读原因（core 的 `Display` 原文）。只给日志 / 老事件回退。
    pub message: String,
    /// 码 + 语言中立参数 + 原文（K8）。`None` = 老事件，页面回退画 `message`。
    #[serde(default)]
    pub reason: Option<Reason>,
    /// 候选问题清单（`adopt_not_adoptable` 时逐条给出；其它失败为空）
    pub problems: Vec<AdoptProblemView>,
}

/// 向导的**事件态**（`AppState::adopt` 的全部内容）。
///
/// 只有从 [`AdoptEvent`] 来的事实：扫描结果、预检结果、失败、完成。页面的表单字段
/// （选中的版本、展示名输入、目标选择、面板开没开）属于 UI 本地态，**不在这里**——
/// 状态只有一个写入点，才不会有「页面显示的落点和真正写盘的落点不是一回事」。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AdoptState {
    /// 最近一次扫描（`None` = 还没扫过 / 已被新一轮顶掉）
    pub scan: Option<AdoptScanView>,
    /// 最近一次预检（`None` = 还没预检 / 已过期）
    pub plan: Option<AdoptPlanView>,
    /// 最近一次失败
    pub failure: Option<AdoptFailureView>,
    /// 最近一次完成的登记
    pub done: Option<AdoptDoneView>,
}

impl AdoptState {
    /// 事件 → 状态（**唯一**写入点，与 `PackState::apply` 同一条纪律）。
    pub fn apply(&mut self, event: AdoptEvent) {
        match event {
            AdoptEvent::Scan(scan) => {
                // 新一轮扫描：上一轮的预检/失败/完成都作废（候选集合可能已经变了）
                self.scan = Some(*scan);
                self.plan = None;
                self.failure = None;
                self.done = None;
            }
            AdoptEvent::Planned(plan) => {
                self.plan = Some(*plan);
                self.failure = None;
                self.done = None;
            }
            AdoptEvent::Failed(failure) => {
                // 预检失败时上一份预检必须消失：留着会让确认按钮继续亮着
                self.plan = None;
                self.failure = Some(*failure);
            }
            AdoptEvent::Done(done) => {
                // 登记成功：预检与失败都过期（这一轮已经有结论）
                self.plan = None;
                self.failure = None;
                self.done = Some(*done);
            }
            AdoptEvent::Cleared => {
                self.scan = None;
                self.plan = None;
                self.failure = None;
                self.done = None;
            }
        }
    }

    /// 面板此刻该画的那一段（扫描 / 选版本 / 预检 / 结果）。
    ///
    /// 优先级：完成 > 失败 > 预检 > 扫描列表。写成一个方法而不是让页面各判一遍，
    /// 是为了「同一时刻只画一段」在单测里可断言。
    #[must_use]
    pub fn stage(&self) -> AdoptStage {
        if self.done.is_some() {
            return AdoptStage::Done;
        }
        if self.failure.is_some() {
            return AdoptStage::Failed;
        }
        if self.plan.is_some() {
            return AdoptStage::Preview;
        }
        AdoptStage::Pick
    }
}

/// 面板当前画哪一段（[`AdoptState::stage`] 的产物）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdoptStage {
    /// 扫出来的候选列表（选版本）
    Pick,
    /// 预检结果（落点 + 后果原文 + 确认按钮）
    Preview,
    /// 失败（原因逐条）
    Failed,
    /// 完成
    Done,
}

impl AdoptStage {
    /// 稳定 slug（进日志/测试断言用）。
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Pick => "pick",
            Self::Preview => "preview",
            Self::Failed => "failed",
            Self::Done => "done",
        }
    }
}
