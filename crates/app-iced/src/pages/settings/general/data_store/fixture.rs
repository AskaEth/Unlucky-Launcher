//! 临时树夹具（M488）：一条真 `SettingStore` 链 + 一个假 exe 目录。
//!
//! 三个文件共用它（`data_store/tests.rs`、`data_store/tests_guard.rs`、`data_state/tests.rs`）——
//! 最后一处是 r2 复审 P2-1 的要求：`moved` 的判定必须能在**可注入的两个路径**上跑完整条成功臂，
//! 而那个用例住在 `data_state/tests.rs`。
//!
//! 名字带 `tag` 与进程号：用例并行跑，两棵同名树会互相把对方的文件改掉（假红 / 假绿）。

use std::path::PathBuf;

/// 一棵临时树：`<root>/exe`（exe 目录）+ `<root>/cfg/config/launcher.json`（便携那份）+ `<root>/custom`。
///
/// 名字带 `tag` 与进程号：用例并行跑，两棵同名树会互相把对方的文件改掉（假红/假绿）。
pub(crate) struct Fixture {
    pub(crate) root: PathBuf,
}

impl Fixture {
    pub(crate) fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ull-m488-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("exe")).expect("建 exe 目录");
        std::fs::create_dir_all(root.join("cfg").join("config")).expect("建 config 目录");
        std::fs::create_dir_all(root.join("custom")).expect("建 custom 目录");
        Self { root }
    }

    pub(crate) fn exe(&self) -> PathBuf {
        self.root.join("exe")
    }

    pub(crate) fn config(&self) -> PathBuf {
        self.root.join("cfg").join("config").join("launcher.json")
    }

    pub(crate) fn custom(&self) -> PathBuf {
        self.root.join("custom")
    }

    /// 文件原文（**真文件**判据用：读的是字节，不是我们再解析一遍的结论）。
    pub(crate) fn text(&self) -> String {
        std::fs::read_to_string(self.config()).unwrap_or_default()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
