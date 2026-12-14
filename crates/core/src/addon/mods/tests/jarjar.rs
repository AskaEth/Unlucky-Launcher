//! jar-in-jar（Fabric `fabric.mod.json` 的 `jars[]`）的用例（M592 · MODDEPS）。
//!
//! # 为什么单独一个文件
//!
//! 这里要**两级打 zip**（内层 jar 的字节是外层 jar 的一个条目），夹具与 `moddup.rs` 那批
//! 「一层 jar」的用例不是一回事。用例自己打 zip、**不下载任何真实 mod**：真实 Fabric API
//! 0.92.12 只是形状来源（它把模块 jar 塞在 `META-INF/jars/` 下），不是夹具。
//!
//! # 每条用例的「抓得住 / 抓不住」
//!
//! | 用例 | 抓得住 | 抓不住 |
//! |---|---|---|
//! | [`nested_ids_count_as_provided`] | 嵌套 jar 里的 id 算「本 jar 提供」 | 真实 mod 的 `jars[]` 写法差异（只按 `file` 字段读） |
//! | [`meta_lists_nested_ids_with_their_path`] | id / 版本 / 嵌套路径都读出来了 | 深层嵌套链的 `!/` 拼接（只到第 1 层） |
//! | [`the_trace_names_the_jar_and_the_nested_path`] | 溯源到 jar 文件名 + 嵌套路径 + 声明者 | 产品路径的 DTO（不在本单 scope，见 `inspect` 文档） |
//! | [`renaming_the_nested_id_brings_the_missing_back`] | 正向断言不是「把检查关了」 | 文件名兜底那条路（`by_file_name`） |
//! | [`a_real_gap_next_to_a_provided_one_is_still_reported`] | 真缺仍然报 | 版本区间（`limits` 子模块那条管） |
//!
//! 层数上限 / 坏容器 / 版本区间三条在子模块 [`limits`] 里（夹具仍在本文件）。

use std::io::{Cursor, Write};
use std::path::Path;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::super::*;
use crate::addon::temp::TempRoot;

/// 边界（层数上限 / 坏容器 / 版本区间）：夹具在父模块，用例在子模块里。
mod limits;

/// 一个运行目录 + 空的 `mods/`。
fn run(tag: &str) -> TempRoot {
    let root = TempRoot::under(tag, "run");
    std::fs::create_dir_all(mods_dir(&root)).expect("建 mods");
    root
}

/// 打一个 zip 到内存里（内层 jar 的字节就是这么来的）。
fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut buffer);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        for &(name, body) in entries {
            writer.start_file(name, options).expect("写条目");
            writer.write_all(body).expect("写内容");
        }
        writer.finish().expect("收尾");
    }
    buffer.into_inner()
}

/// 把一个 zip 写进 `mods/`。
fn write_jar(dir: &Path, file: &str, entries: &[(&str, &[u8])]) {
    std::fs::write(dir.join(file), zip_bytes(entries)).expect("写 jar");
}

/// `fabric.mod.json` 的正文（`deps` 进 `depends`，`jars` 进 `jars[]`）。
fn fabric_meta(id: &str, version: &str, deps: &[(&str, &str)], jars: &[&str]) -> String {
    let deps = deps
        .iter()
        .map(|(id, range)| format!(r#""{id}":"{range}""#))
        .collect::<Vec<_>>()
        .join(",");
    let jars = jars
        .iter()
        .map(|file| format!(r#"{{"file":"{file}"}}"#))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r#"{{"schemaVersion":1,"id":"{id}","version":"{version}","name":"{id}",
            "depends":{{{deps}}},"jars":[{jars}]}}"#
    )
}

/// 一个普通 mod jar（没有嵌套）。
fn fabric_jar(dir: &Path, file: &str, id: &str, version: &str, deps: &[(&str, &str)]) {
    let body = fabric_meta(id, version, deps, &[]);
    write_jar(dir, file, &[("fabric.mod.json", body.as_bytes())]);
}

/// 一个 bundle jar：自己的元数据 + `jars[]` 声明的条目（`nested` 的键就是声明名）。
fn bundle_jar(
    dir: &Path,
    file: &str,
    id: &str,
    version: &str,
    deps: &[(&str, &str)],
    nested: &[(&str, Vec<u8>)],
) {
    let declared = nested.iter().map(|(path, _)| *path).collect::<Vec<_>>();
    let body = fabric_meta(id, version, deps, &declared);
    let mut entries: Vec<(&str, &[u8])> = vec![("fabric.mod.json", body.as_bytes())];
    for (path, bytes) in nested {
        entries.push((path, bytes.as_slice()));
    }
    write_jar(dir, file, &entries);
}

/// 内层 jar 的字节：自己的 `fabric.mod.json` + 它自己再嵌的 jar（`deeper`）。
fn nested_jar(id: &str, version: &str, deeper: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let declared = deeper.iter().map(|(path, _)| *path).collect::<Vec<_>>();
    let body = fabric_meta(id, version, &[], &declared);
    let mut entries: Vec<(&str, &[u8])> = vec![("fabric.mod.json", body.as_bytes())];
    for (path, bytes) in deeper {
        entries.push((path, bytes.as_slice()));
    }
    zip_bytes(&entries)
}

/// 从 `inspect` 的列表读一遍（测试里只关心报告）。
fn inspect_dir(root: &TempRoot) -> ModInspection {
    let scan = scan(root).expect("列目录");
    inspect(&mods_dir(root), &scan.entries)
}

/// **主判据**：父 jar 的 `jars[]` 里那个 id 算「本 jar 提供」⇒ 依赖它的 mod 不再报「缺前置」。
///
/// 形态照抄真实故障：`fabric-api` 把 `fabric-key-binding-api-v1` 这类模块塞在 `META-INF/jars/` 下，
/// `modmenu` 直接依赖模块 id。修之前这条必红（报一条「缺 fabric-key-binding-api-v1」）。
#[test]
fn nested_ids_count_as_provided() {
    let root = run("jarjar-provided");
    let dir = mods_dir(&root);

    let module = nested_jar("fabric-key-binding-api-v1", "1.2.3", &[]);
    bundle_jar(
        &dir,
        "fabric-api-0.92.12.jar",
        "fabric-api",
        "0.92.12",
        &[],
        &[("META-INF/jars/fabric-key-binding-api-v1-1.2.3.jar", module)],
    );
    fabric_jar(
        &dir,
        "modmenu-7.2.2.jar",
        "modmenu",
        "7.2.2",
        &[("fabric-key-binding-api-v1", "*")],
    );

    let inspection = inspect_dir(&root);
    assert_eq!(inspection.records.len(), 2, "两个文件两条记录");
    assert!(
        inspection.report.missing.is_empty(),
        "嵌套 jar 提供的 id 不该报缺：{:?}",
        inspection.report.missing
    );
    assert!(inspection.report.is_clean(), "{:?}", inspection.report);
    // 嵌套 id **不是**「另装了一个 mod」：不参与重复判定。
    assert!(
        inspection.report.duplicates.is_empty(),
        "{:?}",
        inspection.report.duplicates
    );
}

/// 解析层：嵌套 jar 的 id 与**嵌套路径**要落进 [`meta::ModMeta::nested`]。
///
/// 抓得住：`jars[]` 没被读、嵌套 jar 里的 `fabric.mod.json` 没被读、路径没带出来。
/// 抓不住：路径里的 `!/` 深层链（那条在 [`nesting_beyond_the_depth_cap_is_not_provided`] 的
/// 夹具里，但用例只断言缺什么，不看路径）。
#[test]
fn meta_lists_nested_ids_with_their_path() {
    let root = run("jarjar-meta");
    let dir = mods_dir(&root);

    let module = nested_jar("fabric-screen-api-v1", "2.0.8", &[]);
    bundle_jar(
        &dir,
        "fabric-api-0.92.12.jar",
        "fabric-api",
        "0.92.12",
        &[],
        &[("META-INF/jars/fabric-screen-api-v1-2.0.8.jar", module)],
    );

    let meta = meta::read(&dir.join("fabric-api-0.92.12.jar")).expect("读得出");
    assert_eq!(meta.id, "fabric-api");
    assert_eq!(
        meta.nested,
        vec![meta::NestedMod {
            id: "fabric-screen-api-v1".to_string(),
            version: Some("2.0.8".to_string()),
            path: "META-INF/jars/fabric-screen-api-v1-2.0.8.jar".to_string(),
        }]
    );
    // 普通 jar 没有这一段。
    fabric_jar(&dir, "sodium.jar", "sodium", "0.5.11", &[]);
    assert!(meta::read(&dir.join("sodium.jar"))
        .expect("读得出")
        .nested
        .is_empty());
}

/// 判定层的溯源：哪条依赖命中了哪个 jar 的哪个嵌套文件（`inspect` 负责把文件名接上去）。
#[test]
fn the_trace_names_the_jar_and_the_nested_path() {
    let root = run("jarjar-trace");
    let dir = mods_dir(&root);

    let module = nested_jar("fabric-key-binding-api-v1", "1.2.3", &[]);
    bundle_jar(
        &dir,
        "fabric-api-0.92.12.jar",
        "fabric-api",
        "0.92.12",
        &[],
        &[("META-INF/jars/fabric-key-binding-api-v1-1.2.3.jar", module)],
    );
    fabric_jar(
        &dir,
        "modmenu-7.2.2.jar",
        "modmenu",
        "7.2.2",
        &[("fabric-key-binding-api-v1", "*")],
    );

    let scan = scan(&root).expect("列目录");
    let (inspection, provided) = super::super::inspect::inspect_traced(&dir, &scan.entries);
    assert!(
        inspection.report.missing.is_empty(),
        "{:?}",
        inspection.report
    );
    assert_eq!(provided.len(), 1, "{provided:?}");
    let hit = &provided[0];
    assert_eq!(hit.id, "fabric-key-binding-api-v1");
    assert_eq!(hit.jar, "fabric-api-0.92.12.jar", "到 jar 文件名");
    assert_eq!(
        hit.path, "META-INF/jars/fabric-key-binding-api-v1-1.2.3.jar",
        "到嵌套路径"
    );
    assert_eq!(hit.version.as_deref(), Some("1.2.3"));
    assert_eq!(hit.required_by, vec!["modmenu-7.2.2.jar"]);
}

/// 反向断言：同一份夹具把嵌套里的 id 改个名 ⇒ 立刻重新报缺原名。
///
/// 抓得住「把检查整体关掉」那种"修法"——只有真去读嵌套元数据，这条才会红。
#[test]
fn renaming_the_nested_id_brings_the_missing_back() {
    let root = run("jarjar-renamed");
    let dir = mods_dir(&root);

    let module = nested_jar("fabric-key-binding-api-v9", "1.2.3", &[]);
    bundle_jar(
        &dir,
        "fabric-api-0.92.12.jar",
        "fabric-api",
        "0.92.12",
        &[],
        &[("META-INF/jars/fabric-key-binding-api-v1-1.2.3.jar", module)],
    );
    fabric_jar(
        &dir,
        "modmenu-7.2.2.jar",
        "modmenu",
        "7.2.2",
        &[("fabric-key-binding-api-v1", "*")],
    );

    let inspection = inspect_dir(&root);
    let ids = inspection
        .report
        .missing
        .iter()
        .map(|item| item.id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        ids,
        ["fabric-key-binding-api-v1"],
        "嵌套里是 `…-v9`，依赖的还是 `…-v1` ⇒ 仍是真缺"
    );
    assert_eq!(
        inspection.report.missing[0].required_by,
        vec!["modmenu-7.2.2.jar"]
    );
}

/// 真缺与「已由嵌套提供」同时出现：只报真的那个。
#[test]
fn a_real_gap_next_to_a_provided_one_is_still_reported() {
    let root = run("jarjar-mixed");
    let dir = mods_dir(&root);

    let module = nested_jar("fabric-lifecycle-events-v1", "2.2.0", &[]);
    bundle_jar(
        &dir,
        "fabric-api-0.92.12.jar",
        "fabric-api",
        "0.92.12",
        &[],
        &[("META-INF/jars/fabric-lifecycle-events-v1-2.2.0.jar", module)],
    );
    fabric_jar(
        &dir,
        "modmenu-7.2.2.jar",
        "modmenu",
        "7.2.2",
        &[
            ("fabric-lifecycle-events-v1", "*"),
            ("architectury", ">=9.0"),
        ],
    );

    let inspection = inspect_dir(&root);
    let ids = inspection
        .report
        .missing
        .iter()
        .map(|item| item.id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        ids,
        ["architectury"],
        "嵌套提供的那个不报，盘上没有的那个照报：{:?}",
        inspection.report.missing
    );
}
