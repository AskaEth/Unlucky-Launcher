//! `commands::local` 三组用例共用的夹具（真临时目录 + 真入口 [`crate::run`]）。
//!
//! 不做 mock：每个用例都在磁盘上铺一份最小实例（`profiles.json` + 实例设置），把 `--data-dir`
//! 钉在临时目录，然后断言 `--json` 信封与人读行。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

/// `profiles.json` 里那条实例的稳定 id。
pub(super) const INSTANCE_ID: &str = "11111111-2222-4333-8444-000000000001";

/// 一次性临时目录（`Drop` 时清理；cli 没有 dev-dependency 的 tempfile）。
pub(super) struct TempDir(PathBuf);

impl TempDir {
    pub(super) fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ull-local-{tag}-{}-{seq}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("建临时目录");
        Self(path)
    }

    pub(super) fn path(&self) -> &Path {
        &self.0
    }

    pub(super) fn arg(&self) -> String {
        self.0.display().to_string()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 跑一次 CLI，返回（退出码, stdout, stderr）。
pub(super) fn run_cli(args: &[&str]) -> (i32, String, String) {
    let owned: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let code = crate::run(&owned, &mut out, &mut err);
    (
        code,
        String::from_utf8_lossy(&out).into_owned(),
        String::from_utf8_lossy(&err).into_owned(),
    )
}

pub(super) fn parse_json(stdout: &str) -> Value {
    serde_json::from_str(stdout).unwrap_or_else(|error| panic!("输出不是 JSON：{error}\n{stdout}"))
}

/// 写 `.ULL/config/profiles.json`（一条实例）。
pub(super) fn write_profile(root: &Path, name: &str, version_id: &str) {
    let dir = root.join(".ULL").join("config");
    std::fs::create_dir_all(&dir).expect("建配置目录");
    let document = serde_json::json!({
        "schema_version": 1,
        "profiles": [{
            "id": INSTANCE_ID,
            "name": name,
            "version_id": version_id,
        }],
    });
    std::fs::write(
        dir.join("profiles.json"),
        serde_json::to_vec_pretty(&document).expect("序列化 profiles.json"),
    )
    .expect("写 profiles.json");
}

/// 写实例设置（`isolation = custom` + `gameDir`）。
pub(super) fn write_custom_instance(root: &Path, game_dir: &Path) {
    let dir = root.join(".ULL").join("config").join("instances");
    std::fs::create_dir_all(&dir).expect("建实例配置目录");
    let document = serde_json::json!({
        "id": INSTANCE_ID,
        "versionId": "1.20.1",
        "isolation": "custom",
        "gameDir": game_dir,
    });
    std::fs::write(
        dir.join(format!("{INSTANCE_ID}.json")),
        serde_json::to_vec_pretty(&document).expect("序列化实例设置"),
    )
    .expect("写实例设置");
}

/// 写 `.ULL/config/launcher.json`（这里只用于全局隔离档）。
pub(super) fn write_launcher_config(root: &Path, body: Value) {
    let dir = root.join(".ULL").join("config");
    std::fs::create_dir_all(&dir).expect("建配置目录");
    std::fs::write(
        dir.join("launcher.json"),
        serde_json::to_vec_pretty(&body).expect("序列化 launcher.json"),
    )
    .expect("写 launcher.json");
}

/// 目录树快照：`相对路径 -> (是否目录, 字节数)`，键排序。
///
/// 「不碰其它文件」的判据：命令前后各拍一次，逐键比对。符号链接按「不是目录、0 字节」记录
/// （这些命令都不该新增/删除链接）。
pub(super) fn tree(root: &Path) -> BTreeMap<String, (bool, u64)> {
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, (bool, u64)>) {
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in read.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            let relative = path
                .strip_prefix(base)
                .unwrap_or(&path)
                .display()
                .to_string()
                .replace('\\', "/");
            let is_dir = meta.is_dir();
            out.insert(relative, (is_dir, if is_dir { 0 } else { meta.len() }));
            if is_dir {
                walk(base, &path, out);
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}
