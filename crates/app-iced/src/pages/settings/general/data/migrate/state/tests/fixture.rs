//! 状态机用例的临时树夹具（M490 r1）：从 `state/tests.rs` 拆出来的。
//!
//! 那个文件加完「复制中」与「游戏目录进收据」两条用例后越过 400 行硬线，而这里每个函数都是纯夹具。

use std::path::{Path, PathBuf};

use unlucky_core::platform::data_dir::{DataMode, ResolvedData};
use unlucky_core::platform::layout::LauncherLayout;

/// 一棵临时树（进程号 + 名字：用例并行跑，同名树会互相踩）。
pub(crate) struct Temp {
    root: PathBuf,
}

impl Temp {
    pub(crate) fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ull-m490-gui-{tag}-{}", std::process::id()));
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

/// 旧根里放一份真内容（配置 9 B / 凭据 2 B / 日志 3 B / 缓存 7 B）。
pub(crate) fn seed(home: &Path) {
    let layout = LauncherLayout::new(home.to_path_buf());
    layout.ensure().expect("建四分区");
    std::fs::create_dir_all(layout.auth_data()).expect("auth 目录");
    std::fs::create_dir_all(layout.sha1_cache("ab")).expect("缓存分片");
    std::fs::write(layout.launcher_config(), b"{\"a\":1}\n").expect("写配置");
    std::fs::write(layout.auth_data().join("t.json"), b"{}").expect("写凭据");
    std::fs::write(layout.logs().join("launcher.log"), b"log").expect("写日志");
    std::fs::write(layout.sha1_cache("ab").join("hash"), b"payload").expect("写缓存");
}

/// 独立口径的（文件数, 字节数）：自己走一遍 `read_dir`，与 core 的统计对不上就是实现漂了。
pub(crate) fn real_counts(dir: &Path) -> (u64, u64) {
    pub(crate) fn walk(dir: &Path, files: &mut u64, bytes: &mut u64) {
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

/// 整棵树的内容（路径 + 字节）：用来证明「这一步什么都没写」。
pub(crate) fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    pub(crate) fn walk(dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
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
