//! jar-in-jar：Fabric `fabric.mod.json` 的 `jars[]`（M592 · MODDEPS）。
//!
//! # 为什么只做 Fabric
//!
//! Forge / NeoForge 的 jarjar 用的是 **另一种文件**（`META-INF/jarjar/metadata.json`），
//! 本单不改（现状写在 [`super`] 的「已知边界」里）。这里只读 Fabric / Quilt 的 `jars[]`。
//!
//! # 闸门：一条既有上限都没放大
//!
//! | 抓什么 | 用什么挡 |
//! |---|---|
//! | 一个嵌套 jar（容器）的字节数 | [`super::MAX_META_BYTES`]（单条） |
//! | 一个 jar 里嵌套内容的**总量** | [`MAX_NESTED_BYTES`]（容器 + 嵌套元数据，跨层累加；读失败也按单条上限记账） |
//! | 一个嵌套 zip 的条目数 | [`MAX_ENTRIES`] |
//! | 压缩炸弹 | [`super::MAX_RATIO`]（`read_capped` 里同一条判据） |
//! | 层数 / 个数 | [`super::MAX_NESTED_DEPTH`] / [`super::MAX_NESTED_JARS`] |
//!
//! 顶层那四份元数据仍走 [`super::MAX_META_TOTAL`]；嵌套内容走自己的账（[`MAX_NESTED_BYTES`]）。
//! 一个 jar 的读取总量因此是 ≤ [`super::MAX_META_TOTAL`] + [`MAX_NESTED_BYTES`]，
//! **不随层数 / 嵌套个数放大**（旧的写法是「每层每包各自 2 MiB」，最坏 128 × 2 MiB）。
//!
//! # 读不出就当「没提供」
//!
//! 坏 zip、零字节、`jars[]` 指到不存在的条目、内层没有 `fabric.mod.json`、内层 JSON 解析不出、
//! 触到任何一道闸门（含预算耗尽）、层数到顶——**都不是错误**：那一条嵌套跳过，父 jar 的元数据
//! 照常可用（与 [`super`] 的「读不到就优雅降级」同一条纪律）。
//!
//! # 嵌套路径
//!
//! [`NestedMod::path`] 是**从外层 jar 起**的条目链：第 1 层就是条目名本身（`META-INF/jars/x.jar`），
//! 更深层用 `!/` 接起来（`top.jar!/META-INF/jars/middle.jar`）——排障时要能一眼看出「哪个文件里
//! 面的哪个文件」。

use std::io::{Cursor, Read, Seek};

use super::json;
use super::{
    read_capped, source_of, MetaSource, MAX_ENTRIES, MAX_META_BYTES, MAX_NESTED_BYTES,
    MAX_NESTED_JARS,
};

/// 一个嵌套 jar 声明的 modid（本 jar 的 `jars[]` 里读出来的）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NestedMod {
    /// modid（**小写**，与 [`super::ModMeta::id`] 同一口径）。
    pub id: String,
    /// 嵌套 jar 自己写的版本（读不出为 `None`）。
    pub version: Option<String>,
    /// 嵌套链（见模块文档）。
    pub path: String,
}

/// 嵌套内容的读取账：**整个 jar 一份**，跨层共用（[`collect`] 递归时传同一个）。
///
/// 两个数各自封顶：`bytes` 对 [`MAX_NESTED_BYTES`]、`jars` 对 [`MAX_NESTED_JARS`]。
/// 容器字节与嵌套 jar 里的元数据**记在同一个 `bytes` 上**——这正是「多读一层不放大总量」的落点。
pub(super) struct Budget {
    /// 已经读掉的字节（容器 + 嵌套元数据）。
    bytes: u64,
    /// 还剩几个嵌套 jar 可解。
    jars: usize,
}

impl Budget {
    /// 一个 jar 一份新账。
    pub(super) fn new() -> Self {
        Self {
            bytes: 0,
            jars: MAX_NESTED_JARS,
        }
    }

    /// 这个账还剩多少字节可读。
    fn remaining(&self) -> u64 {
        MAX_NESTED_BYTES.saturating_sub(self.bytes)
    }
}

/// 读 `declared`（`jars[].file`）指到的那些嵌套 jar，最多再解 `depth` 层。
///
/// `budget` 是**整个父 jar** 的嵌套账：容器与内层元数据都记在它上面，跨层共用。
pub(super) fn collect<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    declared: &[String],
    depth: u8,
    budget: &mut Budget,
) -> Vec<NestedMod> {
    let mut out = Vec::new();
    if depth == 0 {
        return out;
    }
    for path in declared {
        if budget.jars == 0 || budget.remaining() == 0 {
            break;
        }
        budget.jars -= 1;
        let Ok(container) = read_budgeted(archive, path, budget) else {
            continue;
        };
        let Ok(mut inner) = zip::ZipArchive::new(Cursor::new(container)) else {
            continue;
        };
        if inner.len() > MAX_ENTRIES {
            continue;
        }
        let Some(text) = fabric_text(&mut inner, budget) else {
            continue;
        };
        let Some(meta) = json::fabric(&text) else {
            continue;
        };
        out.push(NestedMod {
            id: meta.id,
            version: meta.version,
            path: path.clone(),
        });
        // 第 2 层起：内层 jar 自己的 `jars[]`。路径接上 `!/`。
        let mut deeper = collect(&mut inner, &json::fabric_jars(&text), depth - 1, budget);
        for found in &mut deeper {
            found.path = format!("{path}!/{}", found.path);
        }
        out.append(&mut deeper);
    }
    out
}

/// 读一个条目：字节数封顶「单条上限」与「**剩余预算**」两者较小者，读出来的字节记进 `budget`。
///
/// 读**失败**也按单条上限记账（保守）：`read_capped` 最多可能读走 `min(单条上限, 剩余) + 1` 字节
/// （中央目录的尺寸可以撒谎），不记的话「一串坏条目」能把读取尝试量放大到 128 倍。真实 bundle
/// 里坏条目要么没有、要么是打包错误，宁可少读几个也不让坏料放大总量。
fn read_budgeted<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
    budget: &mut Budget,
) -> Result<Vec<u8>, super::MetaGap> {
    let left = budget.remaining();
    if left == 0 {
        return Err(super::MetaGap::TooBig);
    }
    match read_capped(archive, name, left) {
        Ok(bytes) => {
            budget.bytes += bytes.len() as u64;
            Ok(bytes)
        }
        Err(gap) => {
            budget.bytes += MAX_META_BYTES.min(left);
            Err(gap)
        }
    }
}

/// 一个嵌套 zip 里的 `fabric.mod.json` 正文（大小写不敏感，与顶层那份同一判据）。
fn fabric_text<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    budget: &mut Budget,
) -> Option<String> {
    let mut found = None;
    for name in archive.file_names() {
        let Ok(name) = name else { continue };
        if source_of(&name) == Some(MetaSource::Fabric) {
            found = Some(name.to_string());
            break;
        }
    }
    let bytes = read_budgeted(archive, &found?, budget).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}
