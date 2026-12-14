//! `game::roots` 的用例：key 归一 / 四类来源 / 去重 / 只读。

use std::path::{Path, PathBuf};

use super::*;

fn temp_root(tag: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("{tag}-{}-{seq}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).expect("建临时目录");
    path
}

/// 斜杠方向 / 尾斜杠 / verbatim 前缀不影响比较键。
///
/// 抓得住：忘了 `\`→`/`、忘了去 `//?/`、忘了去尾斜杠——那时同一个目录会得到两个键，实例列两遍。
#[test]
fn key_ignores_separators_trailing_slash_and_verbatim_prefix() {
    let root = temp_root("ull-roots-key");
    let nested = root.join("Minecraft/.minecraft");
    std::fs::create_dir_all(&nested).expect("建目录");
    let plain = key_of(&nested);
    assert_eq!(plain, key_of(Path::new(&format!("{plain}/"))));
    let mixed = PathBuf::from(plain.replace('/', "\\"));
    assert_eq!(plain, key_of(&mixed), "反斜杠写法必须是同一个根");
    assert!(
        !plain.starts_with("//?/"),
        "verbatim 前缀没去掉，两种写法永远不相等：{plain}"
    );

    let verbatim = PathBuf::from(format!("//?/{}", plain.trim_start_matches('/')));
    assert_eq!(
        key_of(&verbatim),
        plain.trim_start_matches('/'),
        "verbatim 前缀必须剥掉（与字面量归一后的路径相同）"
    );
    std::fs::remove_dir_all(&root).ok();
}

/// Windows / macOS 折小写：`C:\Mc` 与 `c:\mc` 是同一个根。
#[test]
#[cfg(any(windows, target_os = "macos"))]
fn keys_fold_case_on_case_insensitive_platforms() {
    let root = temp_root("ull-roots-case");
    let upper = root.join("MiXeD");
    let lower = root.join("mixed");
    assert_eq!(key_of(&upper), key_of(&lower));
    std::fs::remove_dir_all(&root).ok();
}

/// **四类来源**：配置根 / 官方标准位置 / 同级目录 / exe 同级各一条，且顺序与来源都对。
///
/// 抓得住：规则②③没接、官方根被当成 Extra（分类退化成「非配置一律 Sibling/Portable」）、
/// 去重把两个不同的物理目录并成一个。
#[test]
fn all_reports_the_four_root_sources() {
    let base = temp_root("ull-roots-four");
    let configured = base.join("game").join(".minecraft");
    let sibling = base.join("game").join("hmcl").join(".minecraft");
    let official = base.join("official").join(".minecraft");
    let portable = base.join("exe").join(".minecraft");
    for path in [&configured, &sibling, &official, &portable] {
        std::fs::create_dir_all(path).expect("建根");
    }
    let game = GameLayout::new(&configured);
    let roots = all(&game, Some(&official), Some(&base.join("exe")));

    let found: Vec<(&str, RootSource)> = roots
        .iter()
        .map(|root| (root.path().to_str().expect("utf-8"), root.source()))
        .collect();
    assert_eq!(roots.len(), 4, "四个来源应各一条：{found:?}");
    assert_eq!(roots[0].source(), RootSource::Configured);
    assert!(roots[0].configured());
    assert_eq!(roots[1].source(), RootSource::Official);
    assert_eq!(roots[1].path(), official.as_path());
    assert!(roots
        .iter()
        .any(|root| root.source() == RootSource::Sibling && root.path() == sibling));
    assert!(roots
        .iter()
        .any(|root| root.source() == RootSource::Portable && root.path() == portable));
    std::fs::remove_dir_all(&base).ok();
}

/// 官方位置与规则②同时命中同一个物理目录 ⇒ 只留一条，且是 `Official`（先到先得）。
#[test]
fn a_root_hit_by_two_rules_is_listed_once() {
    let base = temp_root("ull-roots-dedup");
    let configured = base.join("game").join(".minecraft");
    let official = base.join("game").join("official").join(".minecraft");
    std::fs::create_dir_all(&configured).expect("建配置根");
    std::fs::create_dir_all(&official).expect("建官方根");
    let game = GameLayout::new(&configured);
    let roots = all(&game, Some(&official), None);
    assert_eq!(roots.len(), 2, "{roots:?}");
    assert_eq!(roots[1].source(), RootSource::Official);
    std::fs::remove_dir_all(&base).ok();
}

/// 发现全程只读：调用前后目录树不变（不建目录、不写一个字节）。
#[test]
fn discovery_writes_nothing() {
    let base = temp_root("ull-roots-readonly");
    let configured = base.join("game").join(".minecraft");
    std::fs::create_dir_all(&configured).expect("建配置根");
    let before = tree(&base);
    let _ = all(
        &GameLayout::new(&configured),
        Some(&base.join("official").join(".minecraft")),
        Some(&base.join("exe")),
    );
    assert_eq!(before, tree(&base));
    std::fs::remove_dir_all(&base).ok();
}

fn tree(root: &Path) -> Vec<(PathBuf, bool, u64)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            out.push((path.clone(), meta.is_dir(), meta.len()));
            if meta.is_dir() {
                stack.push(path);
            }
        }
    }
    out.sort();
    out
}

/// **用户额外根**（M737）：`game.extra_roots` 里的目录进根表，来源是 `Extra`。
///
/// 抓得住：额外根完全没接（`all_from_with_extra` 把 `extra` 丢掉）、来源被冒充成 `Sibling`
/// （界面上会画成「自动发现的其它启动器目录」）、额外根排到了配置根前面。
#[test]
fn extra_roots_are_listed_after_the_built_in_sources() {
    let base = temp_root("ull-roots-extra");
    let configured = base.join("game").join(".minecraft");
    let extra = base.join("fourth-launcher").join(".minecraft");
    std::fs::create_dir_all(configured.join("versions")).expect("建配置根");
    std::fs::create_dir_all(extra.join("versions")).expect("建额外根");
    let game = GameLayout::new(&configured);

    let roots = all_from_with_extra(&game, None, &[], std::slice::from_ref(&extra));
    assert_eq!(roots.len(), 2, "{roots:?}");
    assert_eq!(roots[0].source(), RootSource::Configured);
    assert_eq!(roots[1].source(), RootSource::Extra);
    assert_eq!(roots[1].path(), extra.as_path());
    std::fs::remove_dir_all(&base).ok();
}

/// 额外根逐条校验：不存在 / 是文件 / 与已列出的根同键（写法不同也算）都不重复列。
///
/// 抓得住：把 `is_dir()` 检查删掉（不存在的路径会让实例页报错或列一个空根）、忘了按 [`key_of`]
/// 去重（同一批实例列两遍）、把额外根的来源覆盖掉先出现的分类。
#[test]
fn invalid_and_duplicate_extra_roots_are_skipped() {
    let base = temp_root("ull-roots-extra-invalid");
    let configured = base.join("game").join(".minecraft");
    std::fs::create_dir_all(configured.join("versions")).expect("建配置根");
    let file = base.join("a-file");
    std::fs::write(&file, b"x").expect("写文件");
    let game = GameLayout::new(&configured);

    let duplicate = PathBuf::from(format!("{}/", configured.display()));
    let extra = vec![base.join("missing"), file, duplicate, configured.clone()];
    let roots = all_from_with_extra(&game, None, &[], &extra);
    assert_eq!(roots.len(), 1, "坏路径与重复根都必须跳过：{roots:?}");
    assert_eq!(roots[0].source(), RootSource::Configured, "先到先得");
    std::fs::remove_dir_all(&base).ok();
}

/// 额外根发现全程只读：调用前后目录树一致（递归快照含文件大小）。
///
/// 抓得住：任何一处「为了确认是根就先建个 versions/」的写入。
#[test]
fn extra_root_discovery_writes_nothing() {
    let base = temp_root("ull-roots-extra-readonly");
    let configured = base.join("game").join(".minecraft");
    let extra = base.join("other").join(".minecraft");
    std::fs::create_dir_all(extra.join("versions").join("A")).expect("建额外根");
    std::fs::write(extra.join("versions").join("A").join("A.json"), b"{}").expect("写版本");
    std::fs::create_dir_all(&configured).expect("建配置根");
    let before = tree(&base);

    let _ = all_from_with_extra(
        &GameLayout::new(&configured),
        None,
        &[],
        std::slice::from_ref(&extra),
    );

    assert_eq!(before, tree(&base), "发现额外根不许写入一个字节");
    std::fs::remove_dir_all(&base).ok();
}
