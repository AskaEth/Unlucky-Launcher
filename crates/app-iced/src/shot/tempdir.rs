//! 截图用例专用的临时目录：**每次创建都唯一**，用完（`Drop`）整个删掉。
//!
//! ## 为什么不再用固定名（M524）
//!
//! 原先这里是 `%TEMP%/ull-app-iced-shot-tests`：名字里连 pid 都没有，于是①两条并行用例共用同一
//! 目录（`roundtrip.png` 是谁写的说不清），②两次并发 `cargo test` 互相踩，③跑完留一地垃圾。
//! 现在路径里带 pid + 进程内计数 + 纳秒 + 用例名，`Drop` 时 `remove_dir_all`——用例不论走完还是
//! panic，都不留残骸（`Drop` 在 unwind 时照样跑）。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// 进程内调用序号：纳秒可能撞（时钟粒度），这一位同一进程里保证不撞。
static SEQ: AtomicU64 = AtomicU64::new(0);

/// 一个只有本用例知道的临时目录（`Drop` 时递归删掉，含用例写出的 PNG）。
pub struct TempDir(PathBuf);

impl TempDir {
    /// 建一个唯一目录（父目录 = `std::env::temp_dir()`），`case` 只用于肉眼辨认是谁建的。
    pub fn new(case: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "ull-app-iced-shot-{case}-{}-{}-{nanos}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        Self(dir)
    }

    /// 目录本身（用例拿它 `join("x.png")`）。
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // 删不掉也不 panic：`Drop` 里 panic 会把真正的失败断言（含发生在 unwind 里的那条）盖掉。
        // 「用完必须不存在」由下面 `a_temp_dir_is_gone_...` 正面断言，不靠这里报错。
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::TempDir;

    /// 判据①：两次创建拿到的路径不相等（并发运行/并行用例不许互撞）。
    #[test]
    fn two_temp_dirs_never_share_a_path() {
        let first = TempDir::new("unique");
        let second = TempDir::new("unique");
        assert_ne!(
            first.path(),
            second.path(),
            "两次创建必须拿到不同目录（固定名会让并发运行共用同一目录）"
        );
        assert!(
            first.path().is_dir(),
            "{} 应真的建出来了",
            first.path().display()
        );
        assert!(
            second.path().is_dir(),
            "{} 应真的建出来了",
            second.path().display()
        );
    }

    /// 判据②：用例结束（`Drop`）后目录不存在——连里面写出的产物一起没了。
    #[test]
    fn a_temp_dir_is_gone_once_the_case_is_done() {
        let path = {
            let dir = TempDir::new("cleanup");
            let path = dir.path().to_path_buf();
            std::fs::write(path.join("probe.png"), b"not-a-real-png").expect("写个真产物进去");
            assert!(path.join("probe.png").is_file(), "前提：目录里确实有东西");
            eprintln!("[probe] std::env::temp_dir() = {:?}", std::env::temp_dir());
            path
        };
        assert!(
            !path.exists(),
            "用例结束后临时目录必须已经被删掉：{}",
            path.display()
        );
    }
}
