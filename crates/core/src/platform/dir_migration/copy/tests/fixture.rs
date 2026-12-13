//! 临时树与「真实统计」夹具（M490 core `copy` 用例共用）。
//!
//! 从 `copy/tests.rs` 拆出来的（M490 r1）：那个文件加完 P1-1 的用例会越过 400 行硬线，
//! 而这里每个函数都是**纯夹具**（建树 / 数文件 / 快照），拆出去零行为变化。

use std::path::{Path, PathBuf};

use super::super::super::super::data_dir::{DataMode, ResolvedData};
use super::super::super::super::layout::LauncherLayout;

/// 一棵临时树（进程号 + 名字做区分：用例并行跑，两棵同名树会互相踩）。
pub(crate) struct Temp {
    root: PathBuf,
}

impl Temp {
    pub(crate) fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ull-m490-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("建临时根");
        Self { root }
    }

    pub(crate) fn child(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub(crate) fn resolved(home: &Path) -> ResolvedData {
    ResolvedData {
        mode: DataMode::Custom,
        launcher_home: home.to_path_buf(),
        game_home: home.join(".minecraft"),
        redirected_from: None,
    }
}

/// 旧根的一份真实内容：四个分区各一条（配置 12 B / 凭据 2 B / 日志 3 B / 缓存 7 B）。
pub(crate) fn seed(home: &Path) {
    let layout = LauncherLayout::new(home.to_path_buf());
    layout.ensure().expect("建四分区");
    std::fs::create_dir_all(layout.auth_data()).expect("auth 目录");
    std::fs::create_dir_all(layout.sha1_cache("ab")).expect("缓存分片");
    std::fs::write(layout.launcher_config(), b"{\"x\":1}\n").expect("写配置");
    std::fs::write(layout.auth_data().join("t.json"), b"{}").expect("写凭据");
    std::fs::write(layout.logs().join("launcher.log"), b"log").expect("写日志");
    std::fs::write(layout.sha1_cache("ab").join("hash"), b"payload").expect("写缓存");
}

/// 独立口径的数（不调本模块的 `count_tree`：自己走一遍 `read_dir`，两边对不上就是实现漂了）。
pub(crate) fn real_counts(dir: &Path) -> (u64, u64) {
    fn walk(dir: &Path, files: &mut u64, bytes: &mut u64) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, files, bytes);
            } else if path.is_file() {
                *files += 1;
                *bytes += entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            }
        }
    }
    let mut files = 0;
    let mut bytes = 0;
    walk(dir, &mut files, &mut bytes);
    (files, bytes)
}

/// 整棵树的内容指纹（路径 + 字节），用来证明「这一步什么都没写」。
pub(crate) fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.is_file() {
                out.push((path.clone(), std::fs::read(&path).unwrap_or_default()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, &mut out);
    out.sort();
    out
}
