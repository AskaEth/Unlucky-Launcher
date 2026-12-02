//! 前置的三桶（必需缺失 / 判不了 / 可选缺失）+ jar-in-jar 提供的溯源（M312 · M592）。
//!
//! 从上级模块（`report`）拆出来只为行数：判据本身没变。M592 加的只有两件事——
//! 「一个 id 也算**已提供**」的那一侧多了嵌套 jar（[`ProvidedMod`]），以及判定时顺手记下
//! 「哪一条依赖命中了哪个 jar 的哪个嵌套文件」（[`NestedProvide`]）。
//!
//! # 已提供 = 盘上的记录 ∪ 嵌套 jar 声明的 id
//!
//! 盘上那条路（`installed`）照旧：写着的就是装着，禁用中的也算。嵌套那条路（[`ProvidedMod`]）
//! 只回答「这个 id 是不是由某个 jar 里带进来的」——它**不是**第二个 mod：
//!
//! - 不进报告（`report`）的重复判定（一个 bundle 里同一个模块出现两次不是"装了两份"）；
//! - 版本取嵌套 jar 自己写的（读不到就判不了，落「无法判定」而不是「缺失」）；
//! - 同一个 id 被多个嵌套 jar 提供时取**先扫到的那一份**（`inspect` 的扫描顺序是文件名的
//!   字典序，所以结论可复现）。
//!
//! # 溯源要能答一个具体问题
//!
//! 「这条依赖为什么不算缺？」——[`NestedProvide`] 答到「哪个 jar 的哪个嵌套文件」，
//! 排障时不用再手工解 zip。它**不是问题清单**：空 = 没有前置是被嵌套 jar 命中的。

use std::collections::BTreeMap;

use super::{satisfies, ModPrerequisite, Satisfaction};
use crate::addon::mods::suffix::display_name;
use crate::diagnose::collectors::ModRecord;

/// 加载器 / 平台**自己**提供的前置：它们永远不是 `mods/` 里的 jar。
///
/// 这张表是"少报"的一侧：漏一条的下场是给用户报一条假的缺失（让他去装 `minecraft` 这个"模组"），
/// 多一条的下场是某个真前置不检查。所以表里每一条都是**确定由加载器提供**的。
const PLATFORM_IDS: &[&str] = &[
    "minecraft",
    "java",
    "fabricloader",
    "fabric-loader",
    "quilt_loader",
    "quilt-loader",
    "forge",
    "neoforge",
    "liteloader",
    "javafml",
    "lowcodefml",
    "mixin",
];

/// 「某个 jar 的嵌套文件声明了这个 id」——判定的**输入**（`inspect` 从元数据里捡出来）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvidedMod {
    /// 嵌套 jar 声明的 modid（小写）。
    pub id: String,
    /// 外层 jar 的**磁盘文件名**（`fabric-api-0.92.12.jar`）。
    pub jar: String,
    /// 嵌套链（`META-INF/jars/x.jar`，深层用 `!/` 接起来）。
    pub path: String,
    /// 嵌套 jar 自己写的版本（读不出为 `None`）。
    pub version: Option<String>,
}

/// 一条**命中**了嵌套 jar 的前置——判定的**输出**（溯源）。
///
/// 「命中」比「满足」宽：可选前置、以及版本区间判不了（落「无法判定」）的依赖**也会记一条**。
/// 它答的是「这条依赖是从哪来的」，不是「这条依赖没问题」——排障时别把它读成结论。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NestedProvide {
    /// 被命中的前置 id。
    pub id: String,
    /// 提供它的那个 jar 的磁盘文件名。
    pub jar: String,
    /// 那个 jar 里的嵌套路径。
    pub path: String,
    /// 嵌套 jar 自己写的版本。
    pub version: Option<String>,
    /// 谁声明了这条前置（磁盘文件名，排序去重；空 = 没人引用它）。
    pub required_by: Vec<String>,
}

/// 一条前置的事（三桶共用的中间表）。
type Buckets = (
    Vec<ModPrerequisite>,
    Vec<ModPrerequisite>,
    Vec<ModPrerequisite>,
);

/// 三桶前置（必需缺失 / 判不了 / 可选缺失）+ 嵌套提供的溯源。
pub(super) fn prerequisites(
    records: &[&ModRecord],
    provides: &[ProvidedMod],
) -> (Buckets, Vec<NestedProvide>) {
    // 盘上有哪几个 id（含禁用中的：它**装着**，只是没启用——那属于启停区的事，不是"缺失"）。
    let installed: BTreeMap<String, &ModRecord> = records
        .iter()
        .filter_map(|record| {
            let id = record.id.trim().to_ascii_lowercase();
            (!id.is_empty()).then_some((id, *record))
        })
        .collect();
    // 嵌套 jar 能提供哪几个 id（先扫到的那一份说了算，见模块文档）。
    let mut nested: BTreeMap<String, &ProvidedMod> = BTreeMap::new();
    for provided in provides {
        let id = provided.id.trim().to_ascii_lowercase();
        if !id.is_empty() {
            nested.entry(id).or_insert(provided);
        }
    }

    let mut missing: BTreeMap<String, ModPrerequisite> = BTreeMap::new();
    let mut unverifiable: BTreeMap<String, ModPrerequisite> = BTreeMap::new();
    let mut optional: BTreeMap<String, ModPrerequisite> = BTreeMap::new();
    let mut hits: BTreeMap<(String, String, String), NestedProvide> = BTreeMap::new();

    for record in records {
        let owner = record.id.trim().to_ascii_lowercase();
        let by = record.file.clone().unwrap_or_else(|| record.id.clone());
        for dep in &record.deps {
            let id = dep.id.trim().to_ascii_lowercase();
            if id.is_empty() || id == owner || PLATFORM_IDS.contains(&id.as_str()) {
                continue;
            }
            let found = installed
                .get(&id)
                .copied()
                .or_else(|| by_file_name(records, &id));
            // 版本取「装着的那一份」或「嵌套提供者的那一份」，两者都没有才是真缺。
            let (version, provider) = match found {
                Some(found) => (found.version.as_deref(), None),
                None => match nested.get(&id).copied() {
                    Some(provided) => (provided.version.as_deref(), Some(provided)),
                    None => {
                        let bucket = if dep.mandatory {
                            &mut missing
                        } else {
                            &mut optional
                        };
                        let entry = bucket
                            .entry(id.clone())
                            .or_insert_with(|| ModPrerequisite::new(id.clone()));
                        entry.declare(&by);
                        entry.range = dep.version_range.clone();
                        continue;
                    }
                },
            };
            if let Some(provided) = provider {
                let key = (id.clone(), provided.jar.clone(), provided.path.clone());
                let entry = hits.entry(key).or_insert_with(|| NestedProvide {
                    id: id.clone(),
                    jar: provided.jar.clone(),
                    path: provided.path.clone(),
                    version: provided.version.clone(),
                    required_by: Vec::new(),
                });
                if !entry.required_by.iter().any(|known| known == &by) {
                    entry.required_by.push(by.clone());
                    entry.required_by.sort();
                }
            }
            // 装了（或由嵌套提供）：只有「能确认满足」才闭嘴。判不了 / 判出不满足都进"无法判定"——
            // 我们不解完整的版本范围语法，主张"缺失"会误报。
            if !dep.mandatory {
                continue;
            }
            if matches!(
                satisfies(version, dep.version_range.as_deref()),
                Satisfaction::No | Satisfaction::Unknown
            ) {
                let entry = unverifiable
                    .entry(id.clone())
                    .or_insert_with(|| ModPrerequisite::new(id.clone()));
                entry.declare(&by);
                entry.range = dep.version_range.clone();
                entry.installed_version = version.map(str::to_string);
            }
        }
    }

    (
        (
            missing.into_values().collect(),
            unverifiable.into_values().collect(),
            optional.into_values().collect(),
        ),
        hits.into_values().collect(),
    )
}

/// 元数据读不出时的兜底：文件名以 `<id>` 开头，且后面紧跟**扩展名或 `-<数字>`**。
///
/// | 文件名 | 认成 `<id>` = `fabric-api`？ |
/// |---|---|
/// | `fabric-api-0.92.2.jar` | ✅（`-0` 是版本） |
/// | `fabric-api.jar` | ✅（`.jar` 是扩展名） |
/// | `fabric-api-unofficial.jar` | ❌（`-u` 不是版本，那是另一个 mod） |
///
/// 只用来**少报**一种假缺失：那个 jar 的元数据读不出来时，它的 id 是文件名猜的
/// （`fabric-api-0`），精确匹配查不到，于是「装着的说没装」。宁可少报，不要误报。
/// 边界：版本段以字母开头的（`sodium-unofficial`）认不出来 ⇒ 仍然按「缺失」报——那一种
/// 我们**不能**确认是同一个 mod。
fn by_file_name<'a>(records: &[&'a ModRecord], id: &str) -> Option<&'a ModRecord> {
    records.iter().copied().find(|record| {
        let Some(file) = record.file.as_deref() else {
            return false;
        };
        let name = display_name(file).to_ascii_lowercase();
        name.strip_prefix(id).is_some_and(|rest| {
            rest.starts_with('.')
                || rest
                    .strip_prefix('-')
                    .is_some_and(|tail| tail.starts_with(|ch: char| ch.is_ascii_digit()))
        })
    })
}
