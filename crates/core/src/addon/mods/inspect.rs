//! 从磁盘上的 `mods/` 到「重复 / 前置」报告（M312 · MODDUP）。
//!
//! 这一层只做一件事：把 [`ModEntry`]（文件名那一层）逐个读成 [`ModRecord`]（id / 版本 / 前置那一层），
//! 然后把记录整体交给 [`super::report::audit`] 判定。**判定逻辑不在这里**——重复与前置的判据
//! 只有 [`mod@super::report`] 一份，读盘失败的降级也只有这一处。
//!
//! # 读不到元数据 = 普通 jar
//!
//! [`ModMeta`] 读不出来（[`meta::MetaGap`]）时退回 [`ModRecord::from_file_name`]：文件名里的 `-版本号`
//! 猜解仍然给出 id/版本，前置为空。于是"一个没有元数据的 jar"不会让整份报告变成错误，
//! 只是它不参与前置判定的**声明**一侧（它自己没声明前置），也不影响别人——它读不出 id，
//! 但它的文件名 id 仍然在"盘上有哪些 id"的集合里（少报优于误报）。
//!
//! # jar-in-jar 的 id 也算「本 jar 提供」（M592）
//!
//! `fabric.mod.json` 的 `jars[]` 里那些嵌套 jar 声明的 id，在这里被摊平成
//! [`ProvidedMod`]（**外层 jar 的磁盘文件名** + 嵌套路径）喂给判定：依赖方声明的是模块 id、
//! 由 bundle 提供时不再报「缺前置」。嵌套 id 不进 [`ModRecord`]——它不是"装了第二个 mod"，
//! 不参与重复判定。
//!
//! # 溯源只到判定层为止
//!
//! 「哪一条依赖命中了哪个 jar 的哪个嵌套文件」由 [`super::report::audit`] 产出
//! （[`super::report::ModAudit::provided`]）。[`ModInspection`] 的字段形状被 presenter 的构造点
//! 钉住（`host::mods` 的用例是字面量构造，不在 M592 的改动范围内），所以**产品路径这一拍暂时
//! 丢掉**那一段：报告本身（缺什么）是对的，溯源留给 `inspect_traced` 与直接调 `audit` 的调用方。
//!
//! # 只读、不写、不阻塞
//!
//! 纯只读：不建目录、不改名、不删文件。调用方（presenter 的 `host::mods`）在**后台线程**里跑它，
//! UI 只收一份快照——与 [`super::scan`] 同一条纪律。
//!
//! # 量级
//!
//! 每个 jar 只做「打开 zip + 读中央目录名字 + 解最多四份小文件」，不做全量解压；
//! bundle 再多一层「读 `jars[]` 里列出的那几个嵌套 jar」（层数/个数/字节都有上限，见
//! [`mod@super::meta`]）。200 个 mod 的实测数据见 M312 的交付报告（同一台机器、debug 构建）。

use std::path::Path;

use super::list::ModEntry;
use super::meta::{self, ModMeta};
use super::report::{self, ModReport, NestedProvide, ProvidedMod};
use super::suffix::suffix_variant;
use crate::diagnose::collectors::ModRecord;

/// 一次检查的产物。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModInspection {
    /// 每个文件读出来的记录（`.old` 不进；元数据读不到的退回文件名启发式）。
    pub records: Vec<ModRecord>,
    /// 「本该读到却没读到元数据」的文件数（[`meta::MetaGap::is_suspicious`]）。
    ///
    /// 不是问题，是**证据**：它说明这份报告的「前置是否满足」少看了几个文件。
    pub opaque: usize,
    /// 判定结果。
    pub report: ModReport,
}

/// 读一个已经列好的 `mods/` 目录。
///
/// `dir` 是 [`super::mods_dir`] 的结果（单根语义：不自己派生、不合并共享目录）。
#[must_use]
pub fn inspect(dir: &Path, entries: &[ModEntry]) -> ModInspection {
    run(dir, entries).0
}

/// 同 [`inspect`]，但把「嵌套 jar 命中了哪条前置」的溯源一起交出来（M592）。
///
/// 只给 in-crate 测试用的观察窗（AGENTS §6：生产零调用的观察窗写 `cfg(test)`，而不是
/// `allow(dead_code)`）——产品路径的字段形状不在本单范围内，见模块文档。
#[cfg(test)]
pub(super) fn inspect_traced(
    dir: &Path,
    entries: &[ModEntry],
) -> (ModInspection, Vec<NestedProvide>) {
    run(dir, entries)
}

fn run(dir: &Path, entries: &[ModEntry]) -> (ModInspection, Vec<NestedProvide>) {
    let mut records = Vec::with_capacity(entries.len());
    let mut provides = Vec::new();
    let mut opaque = 0_usize;
    for entry in entries {
        // `.old` 是旧版本残留：游戏不加载它，读它的元数据只是白花 IO。
        if suffix_variant(&entry.file).is_old() {
            continue;
        }
        match meta::read(&dir.join(&entry.file)) {
            Ok(meta) => {
                for nested in &meta.nested {
                    provides.push(ProvidedMod {
                        id: nested.id.clone(),
                        jar: entry.file.clone(),
                        path: nested.path.clone(),
                        version: nested.version.clone(),
                    });
                }
                records.push(record_of(entry, meta));
            }
            Err(gap) => {
                if gap.is_suspicious() {
                    opaque += 1;
                }
                records.push(ModRecord::from_file_name(&entry.file));
            }
        }
    }
    let audit = report::audit(&records, &provides);
    (
        ModInspection {
            records,
            opaque,
            report: audit.report,
        },
        audit.provided,
    )
}

/// 元数据 + 磁盘上的事实 → 一条记录。
fn record_of(entry: &ModEntry, meta: ModMeta) -> ModRecord {
    ModRecord {
        id: meta.id,
        // 展示名缺了就用列表里那个（去掉两个后缀的名字），总比空着强。
        name: meta.name.or_else(|| Some(entry.name.clone())),
        version: meta.version,
        file: Some(entry.file.clone()),
        enabled: entry.enabled,
        deps: meta.deps,
    }
}
