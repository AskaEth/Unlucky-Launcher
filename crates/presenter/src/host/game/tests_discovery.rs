//! M647：规则②（配置根**同级目录**里的 `.minecraft`）与只读/去重/归属的用例。
//!
//! 规则③（exe 便携根）与**生产接线**（`at_data_root`）的用例拆在
//! `tests_discovery_wiring.rs`，守 400 行硬线；两边共用本文件的 `temp` / `mkdir` 夹具。
//!
//! | 用例 | 抓得住什么 | 抓不住什么 |
//! |---|---|---|
//! | [`sibling_launcher_roots_are_found_with_their_own_paths`] | `<父>/.minecraft` + `<父>/HMCL/.minecraft` + `<父>/PCL/.minecraft` 三条都被发现，来源分别是配置根 / Extra | 真实机器上「官方根恰好也在父目录」的情形（那是规则①，另行覆盖） |
//! | [`one_physical_root_hit_by_two_rules_is_listed_once`] | 规则②与③用不同写法命中同一个物理目录（junction）⇒ 只列一条 | 8.3 短名（造不出来；判据仍是 `roots::key_of` 的 `canonicalize`） |
//! | [`discovery_never_writes_to_other_launchers`] | 发现 + 列表**一个字节都不写**别人的目录（内容 / 长度 / mtime / 目录项全比对；窗口从发现**之前**开始） | 只读文件系统（本机没有；改成内容级快照） |
//! | [`an_unreadable_directory_is_skipped_with_a_log_line`] | 读不出来的目录跳过而不 panic，且 `[multiroot]` 日志里有一行 | 真实 ACL 的极端组合（Windows 用 deny Everyone，Unix 用 chmod 000） |
//! | [`the_same_version_in_configured_and_discovered_roots_stays_two_tiles`] | 同一个 `versions/A` 在两个根下 ⇒ 两条磁贴、id 不同、`root_path` 各自指向自己的根 | 启动真的去读哪一个（走 `game_for` 的既有判据） |

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::dto::InstanceSource;

use super::*;

/// 临时根（每个用例一个目录；断言 panic 时也会删）。兄弟模块 `tests_discovery_wiring` 共用。
pub(super) mod temp {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    pub struct Root(pub PathBuf);

    impl Root {
        pub fn new(tag: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("{tag}-{}-{seq}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("建临时目录");
            Self(path)
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(Path::new(&self.0));
        }
    }
}

pub(super) fn mkdir(path: &Path) {
    std::fs::create_dir_all(path).expect("建目录");
}

fn write_version(game: &Path, id: &str) {
    let dir = game.join("versions").join(id);
    mkdir(&dir);
    std::fs::write(
        dir.join(format!("{id}.json")),
        format!(r#"{{"id":"{id}"}}"#),
    )
    .expect("写版本 JSON");
}

/// 用纯函数算出「钉根环境」的额外根，再交给 `roots::all`（生产里这一步在 `HostEnv::from_data`）。
fn discover_into(env: &mut HostEnv, exe_dir: Option<&Path>) {
    env.discovered_games = super::discovery::discover(env.game.root(), exe_dir);
}

// ------------------------------------------------- ① 父目录 + 两个启动器子目录

#[test]
fn sibling_launcher_roots_are_found_with_their_own_paths() {
    let root = temp::Root::new("ull-m647-siblings");
    let configured = root.0.join(".minecraft");
    let hmcl = root.0.join("HMCL").join(".minecraft");
    let pcl = root.0.join("PCL").join(".minecraft");
    for dir in [&configured, &hmcl, &pcl] {
        mkdir(dir);
    }
    let mut env = HostEnv::at_root(&root.0);
    discover_into(&mut env, None);

    let roots = roots::all(&env);
    assert_eq!(roots.len(), 3, "三条根都要在：{roots:?}");
    assert_eq!(roots[0].source(), InstanceSource::Configured);
    assert_eq!(roots[0].path(), configured.as_path());
    let extras: Vec<&Path> = roots[1..].iter().map(roots::GameRoot::path).collect();
    for expected in [&hmcl, &pcl] {
        assert!(
            extras
                .iter()
                .any(|path| roots::key_of(path) == roots::key_of(expected)),
            "缺了 `{}`：{extras:?}",
            expected.display()
        );
    }
    for extra in &roots[1..] {
        assert_eq!(
            extra.source(),
            InstanceSource::Extra,
            "同级启动器根是 Extra"
        );
        assert!(!extra.configured(), "只有配置根能写");
    }
}

// ------------------------------------------------- ② 同一物理目录被两条规则命中

#[test]
fn one_physical_root_hit_by_two_rules_is_listed_once() {
    let root = temp::Root::new("ull-m647-dedup");
    let configured = root.0.join(".minecraft");
    mkdir(&configured);
    // exe 目录是指向父目录的 junction：规则③的 `<exe>/.minecraft` 与规则②的
    // `<父>/.minecraft` 是同一个物理目录，但字面量不同——只有规范化比较才能去重。
    let link = root.0.join("portable-link");
    if !super::roots::make_dir_link(&link, &root.0) {
        eprintln!("跳过：这个环境造不出目录链接（{}）", link.display());
        return;
    }
    let mut env = HostEnv::at_root(&root.0);
    discover_into(&mut env, Some(&link));

    let roots = roots::all(&env);
    assert_eq!(
        roots.len(),
        1,
        "同一个物理目录被规则②③同时命中，只许列一次：{roots:?}"
    );
    assert_eq!(roots[0].source(), InstanceSource::Configured);
    std::fs::remove_dir(&link).ok();
}

// ------------------------------------------------- ③ 发现阶段对别人的目录零写入

type Snapshot = BTreeMap<PathBuf, (u64, Option<std::time::SystemTime>, Option<Vec<u8>>)>;

fn snapshot(root: &Path) -> Snapshot {
    let mut out = Snapshot::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("读目录") {
            let path = entry.expect("目录项").path();
            let metadata = std::fs::symlink_metadata(&path).expect("元数据");
            let content = metadata
                .is_file()
                .then(|| std::fs::read(&path).expect("读文件"));
            out.insert(
                path.clone(),
                (metadata.len(), metadata.modified().ok(), content),
            );
            if metadata.is_dir() {
                stack.push(path);
            }
        }
    }
    out
}

#[test]
fn discovery_never_writes_to_other_launchers() {
    let root = temp::Root::new("ull-m647-readonly");
    let configured = root.0.join(".minecraft");
    let hmcl = root.0.join("HMCL").join(".minecraft");
    let pcl = root.0.join("PCL").join(".minecraft");
    write_version(&configured, "A");
    write_version(&hmcl, "B");
    write_version(&pcl, "C");
    std::fs::write(hmcl.join("options.txt"), b"lang:zh_CN\n").expect("写选项");
    mkdir(&pcl.join("saves").join("world"));
    std::fs::write(pcl.join("saves").join("world").join("level.dat"), b"level").expect("写存档");

    // 窗口必须从**发现之前**开始：`at_root` 内部那次发现不算，本用例验的是下面这几次调用。
    let mut env = HostEnv::at_root(&root.0);
    let before = snapshot(&root.0);

    // 发现 + 列表（生产每拍都会跑的那两步）之后，别人的目录必须一个字节都没变。
    discover_into(&mut env, None);
    let _ = roots::all(&env);
    let _ = instances(&env);

    let after = snapshot(&root.0);
    assert_eq!(before, after, "发现 / 列表阶段写了别人的数据目录");
}

// ------------------------------------------------- ④ 读不出来的目录：跳过 + 日志

#[cfg(windows)]
fn deny_access(path: &Path) -> bool {
    unlucky_core::platform::child::quiet("icacls")
        .arg(path)
        .args(["/deny", "*S-1-1-0:(RX)"])
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(windows)]
fn restore_access(path: &Path) {
    let _ = unlucky_core::platform::child::quiet("icacls")
        .arg(path)
        .args(["/remove:d", "*S-1-1-0"])
        .status();
}

#[cfg(unix)]
fn deny_access(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).is_ok()
}

#[cfg(unix)]
fn restore_access(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
}

/// 在**我们自己的**日志目录里找那行 `[multiroot]`（重试绕开并行用例对全局日志目录的抢占）。
fn discover_log_line(game_home: &Path, needle: &str) -> Option<String> {
    let file = unlucky_core::launch::launcher_log::FILE_NAME;
    for attempt in 0..64 {
        let dir = std::env::temp_dir().join(format!(
            "ull-m647-log-{}-{attempt}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        unlucky_core::launch::launcher_log::set_dir(&dir);
        let _ = super::discovery::discover(game_home, None);
        let Ok(text) = std::fs::read_to_string(dir.join(file)) else {
            // 这一拍没抢到日志窗口：目录可能已被 `record` 建出来，必须一并清掉，别留残骸。
            std::fs::remove_dir_all(&dir).ok();
            continue;
        };
        let line = text
            .lines()
            .find(|line| line.contains("[multiroot]") && line.contains(needle))
            .map(str::to_string);
        std::fs::remove_dir_all(&dir).ok();
        if line.is_some() {
            return line;
        }
    }
    None
}

#[test]
fn an_unreadable_directory_is_skipped_with_a_log_line() {
    let root = temp::Root::new("ull-m647-denied");
    let configured = root.0.join(".minecraft");
    mkdir(&configured);
    let locked = root.0.join("locked-launcher");
    mkdir(&locked);
    if !deny_access(&locked) {
        eprintln!("跳过：这个环境造不出不可读目录（{}）", locked.display());
        return;
    }

    let finding = super::discovery::collect(&configured, None);
    let line = discover_log_line(&configured, "locked-launcher");
    restore_access(&locked);

    assert!(
        !finding.errors.is_empty(),
        "不可读目录必须记一条错误（跳过而不是假装它不存在）"
    );
    assert!(line.is_some(), "跳过不可读目录必须留下 [multiroot] 日志");
}

/// 平台无关的同一分支：父路径是普通文件（`read_dir` 报 ENOTDIR）⇒ 跳过 + 日志，不 panic。
#[test]
fn a_parent_that_cannot_be_read_is_skipped_with_a_log_line() {
    let root = temp::Root::new("ull-m647-enotdir");
    let file = root.0.join("not-a-directory");
    std::fs::write(&file, b"x").expect("写文件");
    // 父目录 = 这个普通文件（不是「不存在」，所以必须记日志）。
    let game_home = file.join(".minecraft");

    let finding = super::discovery::collect(&game_home, None);
    assert!(!finding.errors.is_empty(), "读不出来的父路径必须记错误");
    assert!(
        discover_log_line(&game_home, "not-a-directory").is_some(),
        "读不出来的父路径必须留下 [multiroot] 日志"
    );
}

// ------------------------------------------------- 归属：三类来源 + 同名版本两条

#[test]
fn configured_official_and_discovered_roots_get_three_sources() {
    let root = temp::Root::new("ull-m647-sources");
    let configured = root.0.join(".minecraft");
    let official = root.0.join("official").join(".minecraft");
    let hmcl = root.0.join("HMCL").join(".minecraft");
    for dir in [&configured, &official, &hmcl] {
        mkdir(dir);
    }
    let mut env = HostEnv::at_root(&root.0);
    env.standard_game = Some(official.clone());
    env.discovered_games = vec![hmcl.clone()];

    let roots = roots::all(&env);
    let source = |path: &Path| {
        roots
            .iter()
            .find(|root| roots::key_of(root.path()) == roots::key_of(path))
            .map(roots::GameRoot::source)
    };
    assert_eq!(source(&configured), Some(InstanceSource::Configured));
    assert_eq!(source(&official), Some(InstanceSource::Official));
    assert_eq!(source(&hmcl), Some(InstanceSource::Extra));
}

#[test]
fn the_same_version_in_configured_and_discovered_roots_stays_two_tiles() {
    let root = temp::Root::new("ull-m647-two-tiles");
    let configured = root.0.join(".minecraft");
    let hmcl = root.0.join("HMCL").join(".minecraft");
    write_version(&configured, "A");
    write_version(&hmcl, "A");
    let mut env = HostEnv::at_root(&root.0);
    discover_into(&mut env, None);

    let tiles = instances(&env);
    assert_eq!(tiles.len(), 2, "两个根里的同名版本必须是两条：{tiles:?}");
    assert!(tiles.iter().all(|tile| tile.version_id == "A"));
    let ids: std::collections::BTreeSet<&str> = tiles.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids.len(), 2, "id 里必须带根：{tiles:?}");
    let root_paths: std::collections::BTreeSet<PathBuf> =
        tiles.iter().map(|tile| tile.root_path.clone()).collect();
    assert_eq!(
        root_paths,
        [configured, hmcl].into_iter().collect(),
        "两条磁贴必须各自带自己的 root_path（不合并）"
    );
    let sources: Vec<InstanceSource> = tiles.iter().map(|tile| tile.source).collect();
    assert_eq!(sources.len(), 2);
    assert!(sources.contains(&InstanceSource::Configured));
    assert!(sources.contains(&InstanceSource::Extra));
}
