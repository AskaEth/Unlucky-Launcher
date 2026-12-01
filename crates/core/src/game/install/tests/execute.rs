//! 落盘执行：跳过判定（三级）、幂等重装、预取元数据落盘、失败分类聚合、取消语义。
//!
//! 全部用例都**已把文件放好**或**只做纯函数判定**，因此不发网络请求。
//!
//! # 新用例往哪放
//!
//! 按关注点分三个子模块（M504 拆分：本文件曾顶到 400 行红线）：
//!
//! - `skip` —— 跳过判定（`current_bytes` 的三级）与幂等重装；
//! - `write` —— 预取元数据落盘、失败分类聚合；
//! - `cancel` —— 取消语义（开工前取消 / 运行中取消）。
//!
//! 共用夹具住在本文件，子模块用 `super::` 取：临时根目录、引擎、写文件、
//! 清单 + 计划。临时根目录沿用「用前先清」的 `temp_root`，**不要**为此另立一个
//! RAII 的 `TempDir` 类型（同目录已有 6 份各写各的，再添一份只会更难对齐）。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::download::verify;
use crate::download::{
    ContentCache, DownloadEngine, EngineConfig, HashAlgo, HealthRegistry, MirrorTable,
    RegionProfile,
};
use crate::game::arguments::Environment;
use crate::game::install::assets::AssetIndex;
use crate::game::install::plan::{InstallPlan, PlanInput};
use crate::game::layout::GameLayout;
use crate::game::manifest::VersionJson;

mod cancel;
mod skip;
mod write;

fn temp_root(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "ull-install-exec-{}-{tag}-{unique}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root); // 计数器每进程从 0 起 ⇒ pid 回绕会撞上上次的残骸
    root
}

fn engine(root: &Path) -> DownloadEngine {
    DownloadEngine::new(
        EngineConfig::default(),
        Arc::new(MirrorTable::builtin()),
        Arc::new(RegionProfile::direct(0)),
        Arc::new(HealthRegistry::in_memory()),
        Arc::new(ContentCache::open(root.join("cache"))),
    )
}

fn sha1_of(bytes: &[u8]) -> String {
    verify::digest_bytes(HashAlgo::Sha1, bytes)
}

fn write_file(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("有父目录")).expect("建目录");
    std::fs::write(path, bytes).expect("写文件");
}

/// 一份"客户端 jar 可下载"的清单，`sha1`/`size` 要与盘上（或声明要下的）内容一致。
fn client_manifest(sha1: &str, size: u64) -> VersionJson {
    VersionJson::from_json_str(&format!(
        r#"{{"id": "1.20.1", "mainClass": "net.minecraft.client.main.Main",
            "downloads": {{"client": {{"sha1": "{sha1}", "size": {size}, "url": "https://piston-data.mojang.com/v1/objects/{sha1}/client.jar"}}}}}}"#
    ))
    .expect("清单应可解析")
}

/// 用固定版本号 `1.20.1` 与宿主环境组计划（本模块的用例都只装这一个版本）。
fn plan_for(
    layout: &GameLayout,
    resolved: &VersionJson,
    asset_index: Option<&AssetIndex>,
) -> InstallPlan {
    InstallPlan::build(PlanInput {
        layout,
        version_id: "1.20.1",
        resolved,
        asset_index,
        environment: &Environment::host(),
    })
    .expect("组计划应成功")
}

/// 一份"客户端 jar 已存在"的清单 + 计划，用于幂等与跳过用例。
fn plan_with_existing_jar(root: &Path) -> (InstallPlan, Vec<u8>) {
    let payload = b"already installed client jar".to_vec();
    let layout = GameLayout::new(root);
    let sha1 = sha1_of(&payload);
    write_file(&layout.version_jar("1.20.1"), &payload);
    let resolved = client_manifest(&sha1, payload.len() as u64);
    (plan_for(&layout, &resolved, None), payload)
}
