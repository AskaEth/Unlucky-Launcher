//! 重复 mod 与前置缺失的判定（M312 · MODDUP）。
//!
//! 输入是 [`ModRecord`]（`diagnose::environment` 那一份），输出是给页面与诊断用的
//! [`ModReport`]。**判定只从这一条输入出发**——它以前在报告这条链上是零消费者，
//! 于是「读出来的 id/版本」没有任何用处。所有判定都在这里（三桶在 [`prereqs`]），不另读一遍盘
//! （读盘在 [`mod@super::inspect`]）。
//!
//! # 三条判据
//!
//! | 判据 | 结论 | 为什么不更激进 |
//! |---|---|---|
//! | 同一个 modid、**两个已知且不同的版本** | [`ModReport::duplicates`] 一条，给出建议保留哪一份 | 同 id 同版本（只是拷了两份）**不算重复**：那不是"装了两个版本"，删一份对用户毫无收益 |
//! | 必需前置**没装**（盘上没有、也没有 jar-in-jar 提供） | [`ModReport::missing`]（问题） | 这是用户真实痛点的原话：「装了附属 mod 却没装前置」 |
//! | 必需前置装了、但版本区间**判不了** | [`ModReport::unverifiable`]（"无法判定"，不是问题） | 宁可少报：判不了就说过判不了，别让用户去删一个其实没问题的 mod |
//!
//! 可选前置（Fabric 的 `recommends` / `mods.toml` 的 `mandatory = false`）缺失时进
//! [`ModReport::optional`]：**不**算问题、不计数、页面只当一句提示——那本来就是"作者客气地提了一句"。
//!
//! # jar-in-jar 提供的 id 也算「装了」（M592）
//!
//! `fabric-api` 把模块 jar 塞在自己的 `jars[]` 里，依赖方声明的是模块 id。判据多了一条输入
//! （[`ProvidedMod`]）：那些 id 算**已提供**，但**不是**另装了一个 mod（不进重复判定）。
//! 要这一条就调 [`audit`]；[`report`] 保持「只看盘上的 jar」的老口径。
//!
//! # 不删任何文件
//!
//! 报告只有文件名与建议，**没有**「已经帮你删掉/禁用」这种副作用。禁用是用户点开关
//! （[`super::set_enabled`]）之后的事：删用户的文件不可逆，而"重复"这件事我们可能有判错的时候
//! （版本号写歪、两个 jar 其实是同一个 mod 的两个模块……）。
//!
//! # `.old` 不算
//!
//! `x.jar.old` 是 HMCL 生态的旧版本残留，游戏**不会加载**它（名字不以 `.jar` 结尾）。
//! 把它算进重复会让用户去删一个本来就没用的文件，算进"已装"则会让前置判定谎报满足。

mod version;

mod prereqs;

#[cfg(test)]
mod tests;

pub use version::{cmp_version, satisfies, Satisfaction};

use std::collections::BTreeMap;

use super::suffix::suffix_variant;
use crate::diagnose::collectors::ModRecord;

pub use prereqs::{NestedProvide, ProvidedMod};

use prereqs::prerequisites;

/// 一次检查的结论（`Default` = 什么问题都没有）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModReport {
    /// 同一个 modid 装了多份**不同版本**。
    pub duplicates: Vec<ModDuplicate>,
    /// 必需前置没装（**问题**）。
    pub missing: Vec<ModPrerequisite>,
    /// 必需前置装了，但版本区间判不了（"无法判定"，**不是问题**，只作提示）。
    pub unverifiable: Vec<ModPrerequisite>,
    /// 可选前置没装（作者说"推荐"，缺失不影响启动）。
    pub optional: Vec<ModPrerequisite>,
}

impl ModReport {
    /// 有没有**问题**（重复 + 必需缺失）。「无法判定」与「可选」不算。
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.duplicates.is_empty() && self.missing.is_empty()
    }

    /// 问题的条数（重复组数 + 必需缺失项数）。
    #[must_use]
    pub fn problem_count(&self) -> usize {
        self.duplicates.len() + self.missing.len()
    }
}

/// 一族的重复（同一个 modid 的多份安装）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModDuplicate {
    /// modid（小写）。
    pub id: String,
    /// 展示名（元数据的 `name`，没有就用 id）。
    pub display: String,
    /// 建议保留的**磁盘文件名**。
    pub keep: String,
    /// 建议保留那一份的版本。
    pub keep_version: Option<String>,
    /// 这一族的全部副本（**含**建议保留的那一份，新的在前）。
    pub copies: Vec<ModCopy>,
}

/// 重复族里的一份。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModCopy {
    /// 磁盘文件名。
    pub file: String,
    /// 版本（读不出时为 `None`）。
    pub version: Option<String>,
    /// 是否启用。
    pub enabled: bool,
}

/// 一条前置的事（缺失 / 判不了 / 可选缺失）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModPrerequisite {
    /// 前置的 modid。
    pub id: String,
    /// 声明的版本范围原文（`None` = 没写）。
    pub range: Option<String>,
    /// 满足它的那一份的版本：盘上那份，或嵌套 jar 自己写的（都没有时为 `None`）。
    ///
    /// 只有「装了（或由嵌套提供）但判不了」这一桶才填。
    pub installed_version: Option<String>,
    /// 谁声明了它（磁盘文件名，已排序去重）。
    pub required_by: Vec<String>,
}

impl ModPrerequisite {
    fn new(id: String) -> Self {
        Self {
            id,
            range: None,
            installed_version: None,
            required_by: Vec::new(),
        }
    }

    fn declare(&mut self, file: &str) {
        if self.required_by.iter().any(|known| known == file) {
            return;
        }
        self.required_by.push(file.to_string());
        self.required_by.sort();
    }
}

/// 算一份报告（**不看**嵌套 jar：没有 provides 输入时的口径，等价于「只看盘上的 jar」）。
///
/// 纯函数：只读 [`ModRecord`]，不碰盘、不改任何状态。需要「嵌套 jar 也算已提供」的调用方用
/// [`audit`]。
#[must_use]
pub fn report(records: &[ModRecord]) -> ModReport {
    audit(records, &[]).report
}

/// 一次判定的完整产物：报告 + 嵌套提供的溯源（M592）。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModAudit {
    /// 重复 / 必需缺失 / 无法判定 / 可选缺失。
    pub report: ModReport,
    /// 被嵌套 jar **命中**的前置（「哪一条依赖命中了哪个 jar 的哪个嵌套文件」）。
    ///
    /// 空 = 没有任何前置是靠 jar-in-jar 命中的。它**不是**问题清单（不是问题、不计数），
    /// 也不等于「版本已确认满足」——可选前置与版本判不了的依赖同样会记（见 [`NestedProvide`]）。
    pub provided: Vec<NestedProvide>,
}

/// 算一份报告 + 嵌套提供的溯源（M592）。
///
/// `provides` 是 [`ProvidedMod`]：本目录里每个 jar 的嵌套文件声明了哪些 id（读盘那一步在
/// `inspect`）。纯函数：判定与溯源一次算完，两者不会各说各话。
#[must_use]
pub fn audit(records: &[ModRecord], provides: &[ProvidedMod]) -> ModAudit {
    let live = live_records(records);
    let ((missing, unverifiable, optional), provided) = prerequisites(&live, provides);
    ModAudit {
        report: ModReport {
            duplicates: duplicates(&live),
            missing,
            unverifiable,
            optional,
        },
        provided,
    }
}

/// 过滤掉 `.old`（游戏不加载它，见模块文档）。
fn live_records(records: &[ModRecord]) -> Vec<&ModRecord> {
    records
        .iter()
        .filter(|record| {
            record
                .file
                .as_deref()
                .is_none_or(|file| !suffix_variant(file).is_old())
        })
        .collect()
}

/// 按 modid 分组，只留「两个以上**已知且不同**版本」的族。
fn duplicates(records: &[&ModRecord]) -> Vec<ModDuplicate> {
    let mut groups: BTreeMap<String, Vec<&ModRecord>> = BTreeMap::new();
    for record in records {
        let id = record.id.trim().to_ascii_lowercase();
        if id.is_empty() {
            continue;
        }
        groups.entry(id).or_default().push(record);
    }
    groups
        .into_iter()
        .filter_map(|(id, group)| duplicate(id, group))
        .collect()
}

fn duplicate(id: String, group: Vec<&ModRecord>) -> Option<ModDuplicate> {
    if group.len() < 2 {
        return None;
    }
    // 「同 id 同版本」不是重复：那只是同一个文件拷了两份。版本读不出的副本也不参与这个判断
    // （判据要的是**已知且不同**的两个版本）。
    let mut versions = group
        .iter()
        .filter_map(|record| record.version.as_deref())
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .collect::<Vec<_>>();
    versions.sort_unstable();
    versions.dedup();
    if versions.len() < 2 {
        return None;
    }

    // 建议保留：版本新的 → 启用中的 → 文件名靠前的（最后一条只为两帧之间不抖）。
    let mut ranked = group;
    ranked.sort_by(|left, right| {
        cmp_version(
            right.version.as_deref().unwrap_or(""),
            left.version.as_deref().unwrap_or(""),
        )
        .then_with(|| right.enabled.cmp(&left.enabled))
        .then_with(|| left.file.cmp(&right.file))
    });
    let keep = ranked.first()?;
    let display = keep
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map_or_else(|| keep.id.clone(), str::to_string);
    Some(ModDuplicate {
        id,
        display,
        keep: keep.file.clone().unwrap_or_default(),
        keep_version: keep.version.clone(),
        copies: ranked
            .iter()
            .map(|record| ModCopy {
                file: record.file.clone().unwrap_or_default(),
                version: record.version.clone(),
                enabled: record.enabled,
            })
            .collect(),
    })
}
