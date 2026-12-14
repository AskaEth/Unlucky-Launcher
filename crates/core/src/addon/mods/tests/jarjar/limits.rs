//! jar-in-jar 的边界：层数上限 / 坏容器 / 版本区间（M592 · MODDEPS）。
//!
//! 夹具与读盘的帮手在父模块（`tests/jarjar.rs`）：这里只放「上限在哪、坏料怎么降级」的三条。
//!
//! | 用例 | 抓得住 | 抓不住 |
//! |---|---|---|
//! | `nesting_beyond_the_depth_cap_is_not_provided` | 上限**恰好**是 2 层 | 第 4 层以后（一律不看，用例只到第 3 层） |
//! | `the_nested_jar_count_cap_stops_reading` | 个数上限的使用点（`Budget::new`）被改大 / 判断被删 | 改**常量本身**（夹具与断言都从常量派生，改常量只是把夹具一起挪走） |
//! | `the_nested_byte_budget_stops_the_scan` | 容器字节**真的累加**（不累加 ⇒ 全部读完 ⇒ 红） | 单条上限与预算被同时改（本条只看「停」这个行为） |
//! | `broken_nested_containers_degrade_to_not_provided` | 坏 zip / 零字节 / 缺条目 / 坏 JSON / 超大容器都不 panic、当没提供 | 内层 zip 的压缩炸弹（走同一条 `MAX_RATIO`，没有单独夹具） |
//! | `nested_version_feeds_the_range_check` | 嵌套版本参与区间判定 | 完整版本范围语法（本仓不解，判不了就进「无法判定」） |

use std::fs::File;
use std::io::Write;
use std::path::Path;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::*;

/// 嵌套层数上限：第 2 层算提供、第 3 层不算（上限是 `meta::MAX_NESTED_DEPTH`）。
///
/// 抓得住：上限被静默调大（第 3 层也算 ⇒ 后半句红）或被调成 1（第 2 层不算 ⇒ 前半句红）。
/// 抓不住：更深的层数——第 4 层以后一律不看，本用例只到第 3 层。
#[test]
fn nesting_beyond_the_depth_cap_is_not_provided() {
    let root = run("jarjar-depth");
    let dir = mods_dir(&root);

    let deepest = nested_jar("depth-three-mod", "1.0.0", &[]);
    let middle = nested_jar(
        "depth-two-mod",
        "1.0.0",
        &[("META-INF/jars/deepest.jar", deepest)],
    );
    let top = nested_jar(
        "depth-one-mod",
        "1.0.0",
        &[("META-INF/jars/middle.jar", middle)],
    );
    bundle_jar(
        &dir,
        "bundle-1.0.0.jar",
        "bundle",
        "1.0.0",
        &[],
        &[("META-INF/jars/top.jar", top)],
    );
    fabric_jar(
        &dir,
        "wants-two.jar",
        "wants-two",
        "1.0.0",
        &[("depth-two-mod", "*")],
    );
    fabric_jar(
        &dir,
        "wants-three.jar",
        "wants-three",
        "1.0.0",
        &[("depth-three-mod", "*")],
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
        ["depth-three-mod"],
        "第 2 层算提供、第 3 层不算（上限={}）：{:?}",
        meta::MAX_NESTED_DEPTH,
        inspection.report.missing
    );
}

/// 坏容器一律「当没提供」：不 panic、不把父 jar 判成可疑。
#[test]
fn broken_nested_containers_degrade_to_not_provided() {
    let root = run("jarjar-broken");
    let dir = mods_dir(&root);

    // 内层是合法 zip，但容器本身 > MAX_META_BYTES（外层 Stored，声明值 = 实际值）。
    let mut oversized = zip_bytes(&[(
        "fabric.mod.json",
        br#"{"id":"oversized-mod","version":"1.0.0"}"#.as_slice(),
    )]);
    let filler = vec![b'x'; meta::MAX_META_BYTES as usize];
    let mut inner = zip_bytes(&[("blob.bin", filler.as_slice())]);
    oversized.append(&mut inner);

    let body = fabric_meta(
        "bundle",
        "1.0.0",
        &[],
        &[
            "META-INF/jars/half.jar",
            "META-INF/jars/zero.jar",
            "META-INF/jars/notzip.jar",
            "META-INF/jars/badjson.jar",
            "META-INF/jars/oversized.jar",
            "META-INF/jars/ghost.jar",
        ],
    );
    let bad_json = zip_bytes(&[("fabric.mod.json", b"{not json".as_slice())]);
    write_jar(
        &dir,
        "bundle-1.0.0.jar",
        &[
            ("fabric.mod.json", body.as_bytes()),
            ("META-INF/jars/half.jar", b"PK\x03\x04half"),
            ("META-INF/jars/zero.jar", b""),
            ("META-INF/jars/notzip.jar", b"not a zip at all"),
            ("META-INF/jars/badjson.jar", bad_json.as_slice()),
            ("META-INF/jars/oversized.jar", oversized.as_slice()),
            // `ghost.jar` 只在 `jars[]` 里声明，条目根本不存在。
        ],
    );
    fabric_jar(
        &dir,
        "wants.jar",
        "wants",
        "1.0.0",
        &[
            ("oversized-mod", "*"),
            ("half-mod", "*"),
            ("zero-mod", "*"),
            ("ghost-mod", "*"),
        ],
    );

    let inspection = inspect_dir(&root);
    assert_eq!(inspection.records.len(), 2, "两个文件的元数据都读得出来");
    assert_eq!(
        inspection.opaque, 0,
        "父 jar 自己的元数据是好的：「嵌套读不出」不算可疑"
    );
    let ids = inspection
        .report
        .missing
        .iter()
        .map(|item| item.id.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        ids,
        ["ghost-mod", "half-mod", "oversized-mod", "zero-mod"],
        "读不出的嵌套 ⇒ 当没提供（不 panic、不静默算提供）：{:?}",
        inspection.report.missing
    );
}

/// 嵌套 jar 的版本参与区间判定：确认满足就闭嘴，确认不满足进「无法判定」（**不是**缺失）。
#[test]
fn nested_version_feeds_the_range_check() {
    let root = run("jarjar-version");
    let dir = mods_dir(&root);

    let module = nested_jar("fabric-resource-loader-v0", "1.2.3", &[]);
    bundle_jar(
        &dir,
        "fabric-api-0.92.12.jar",
        "fabric-api",
        "0.92.12",
        &[],
        &[("META-INF/jars/fabric-resource-loader-v0-1.2.3.jar", module)],
    );
    fabric_jar(
        &dir,
        "happy.jar",
        "happy",
        "1.0.0",
        &[("fabric-resource-loader-v0", ">=1.0")],
    );
    fabric_jar(
        &dir,
        "grumpy.jar",
        "grumpy",
        "1.0.0",
        &[("fabric-resource-loader-v0", ">=2.0")],
    );

    let inspection = inspect_dir(&root);
    assert!(
        inspection.report.missing.is_empty(),
        "提供了就不是缺：{:?}",
        inspection.report.missing
    );
    assert_eq!(
        inspection.report.unverifiable.len(),
        1,
        "{:?}",
        inspection.report.unverifiable
    );
    let item = &inspection.report.unverifiable[0];
    assert_eq!(item.id, "fabric-resource-loader-v0");
    assert_eq!(item.installed_version.as_deref(), Some("1.2.3"));
    assert_eq!(item.required_by, vec!["grumpy.jar"]);
}

/// 个数上限：`jars[]` 声明 `MAX_NESTED_JARS + 1` 个 ⇒ 前 N 个算提供，第 N+1 个仍报缺。
///
/// 抓得住：`Budget::new` 里那个上限被改大（第 N+1 个也会被读 ⇒ `nested.len()` 与「仍报缺」两句都红）
/// 或判断被删（同上）。
/// 抓不住：改**常量本身**——夹具与断言都从 `MAX_NESTED_JARS` 派生，改常量只是把夹具一起挪走；
/// 所以这条钉的是**使用点**，常量值本身靠代码审阅。
#[test]
fn the_nested_jar_count_cap_stops_reading() {
    let root = run("jarjar-count-cap");
    let dir = mods_dir(&root);
    let cap = meta::MAX_NESTED_JARS;

    // 129 个「空模块」的小 jar：字节预算远远用不完，能停下来的只可能是个数上限。
    let modules = (0..=cap)
        .map(|index| {
            let id = format!("module-{index}");
            (
                format!("META-INF/jars/m{index}.jar"),
                nested_jar(&id, "1.0.0", &[]),
            )
        })
        .collect::<Vec<_>>();
    let declared = modules
        .iter()
        .map(|(path, _)| path.as_str())
        .collect::<Vec<_>>();
    let body = fabric_meta("bundle", "1.0.0", &[], &declared);
    let mut entries: Vec<(&str, &[u8])> = vec![("fabric.mod.json", body.as_bytes())];
    for (path, bytes) in &modules {
        entries.push((path.as_str(), bytes.as_slice()));
    }
    write_jar(&dir, "bundle-1.0.0.jar", &entries);

    let found = meta::read(&dir.join("bundle-1.0.0.jar")).expect("读得出");
    assert_eq!(
        found.nested.len(),
        cap,
        "只解前 {cap} 个嵌套 jar（声明了 {} 个）",
        cap + 1
    );

    // 第 N 个（下标 cap-1）算提供；第 N+1 个（下标 cap）仍报缺。
    let last = format!("module-{}", cap - 1);
    let overflow = format!("module-{cap}");
    fabric_jar(
        &dir,
        "wants.jar",
        "wants",
        "1.0.0",
        &[(&last, "*"), (&overflow, "*")],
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
        [overflow.as_str()],
        "第 {cap} 个算提供，第 {} 个（超出上限）仍报缺",
        cap + 1
    );
}

/// 字节预算：嵌套容器**累计**超过 `MAX_NESTED_BYTES` ⇒ 停读，后面的 id 当没提供（不 panic）。
///
/// 每个容器 `MAX_META_BYTES / 2`（Stored，压缩比 1、单条也在上限内），所以「停下来」只可能是
/// 累计预算在起作用。声明个数 ≈ 预算/容器 + 2，离个数上限（128）还很远。
///
/// 抓得住：`read_budgeted` 不累加（33+ 个全读完 ⇒ `nested.len()` 变满 ⇒ 红）。
/// 抓不住：单条上限被放大（本条只数「读进去几个」，不量单条）。
#[test]
fn the_nested_byte_budget_stops_the_scan() {
    let root = run("jarjar-byte-budget");
    let dir = mods_dir(&root);

    // 容器放 1 MiB 的填充：写盘是流式的（不把整包留在内存里）。
    let container = meta::MAX_META_BYTES / 2;
    let payload = vec![b'x'; container as usize];
    let count = usize::try_from(meta::MAX_NESTED_BYTES / container).expect("装得下") + 2;
    let declared = (0..count)
        .map(|index| format!("META-INF/jars/m{index}.jar"))
        .collect::<Vec<_>>();
    let body = fabric_meta(
        "bundle",
        "1.0.0",
        &[],
        &declared.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    write_bundle(&dir.join("bundle-1.0.0.jar"), &body, &declared, &payload);

    let found = meta::read(&dir.join("bundle-1.0.0.jar")).expect("读得出");
    assert!(
        !found.nested.is_empty(),
        "预算之前的那几个要读进来（不然这条用例可能因为别的原因空转）"
    );
    assert!(
        found.nested.len() < count,
        "累计预算必须让扫描停下来：读了 {} 个 / 声明 {} 个",
        found.nested.len(),
        count
    );

    // 停读 ⇒ 最后那个 id 当没提供 ⇒ 仍报缺（不 panic）。
    let last = format!("module-{}", count - 1);
    fabric_jar(&dir, "wants.jar", "wants", "1.0.0", &[(&last, "*")]);
    let inspection = inspect_dir(&root);
    assert_eq!(
        inspection
            .report
            .missing
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        [last.as_str()],
        "预算耗尽后那条 id 当没提供"
    );
}

/// 流式写一个 bundle：`fabric.mod.json` + `declared` 里每个条目都塞同一段填充的内层 jar。
///
/// 小夹具（几十字节）用父模块的 `write_jar`；这条的容器是 `MAX_META_BYTES / 2` 量级，
/// 全留在内存里会让用例峰值到几十 MiB，所以边造边写。
fn write_bundle(path: &Path, body: &str, declared: &[String], payload: &[u8]) {
    let file = File::create(path).expect("建 jar");
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    writer
        .start_file("fabric.mod.json", options)
        .expect("写元数据");
    writer.write_all(body.as_bytes()).expect("写内容");
    for (index, name) in declared.iter().enumerate() {
        let id = format!("module-{index}");
        let module = fabric_meta(&id, "1.0.0", &[], &[]);
        let inner = zip_bytes(&[
            ("fabric.mod.json", module.as_bytes()),
            ("blob.bin", payload),
        ]);
        writer.start_file(name.as_str(), options).expect("写容器");
        writer.write_all(&inner).expect("写内容");
    }
    writer.finish().expect("收尾");
}
