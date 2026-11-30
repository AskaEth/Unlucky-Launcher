//! `addon::loader::processors` 的单元测试：占位替换 / 计划形状 / 执行与失败分流 / 幂等跳过。
//!
//! 刻意**全部离线**：installer 用夹具 JSON 描述，依赖库的"在不在盘上"由测试自己摆，
//! 真正外调 java 的用例只走「起不来」这一条确定性分支（假 java 路径不存在），
//! 真机执行由验收（Forge 1.20.1 / NeoForge 21.1.80）覆盖。

mod exec;
mod plan;
mod vars;

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::addon::loader::forge::InstallProfile;

/// 实测 Forge 1.20.1-47.2.0 的形状（裁剪到 3 个 processor：2 个 client 侧 + 1 个仅 server）。
pub(crate) const FORGE_PROFILE: &str = r#"{
  "spec": 1,
  "profile": "forge",
  "version": "1.20.1-forge-47.2.0",
  "minecraft": "1.20.1",
  "json": "/version.json",
  "processors": [
    {
      "sides": ["client"],
      "jar": "net.minecraftforge:installertools:1.3.0",
      "classpath": ["net.minecraftforge:jarsplitter:1.1.4"],
      "args": ["--task", "MCP_DATA", "--input", "{MAPPINGS}", "--output", "{MC_SLIM}", "--side", "{SIDE}"],
      "outputs": {"{MC_SLIM}": "aa11bb22cc33dd44ee55ff660011223344556677"}
    },
    {
      "sides": ["server"],
      "jar": "net.minecraftforge:installertools:1.3.0",
      "classpath": [],
      "args": ["--task", "SERVER"],
      "outputs": {}
    },
    {
      "jar": "net.minecraftforge:jarsplitter:1.1.4",
      "classpath": ["net.minecraftforge:installertools:1.3.0"],
      "args": ["--input", "{MINECRAFT_JAR}", "--output", "{MC_EXTRA}", "--singleThreaded"],
      "outputs": {"{MC_EXTRA}": "'not-a-sha1'"}
    }
  ],
  "libraries": [
    {"name": "net.minecraftforge:installertools:1.3.0", "url": "https://maven.minecraftforge.net/"},
    {"name": "net.minecraftforge:jarsplitter:1.1.4", "url": "https://maven.minecraftforge.net/"}
  ],
  "data": {
    "MAPPINGS": {"client": "[de.oceanlabs.mcp:mcp_config:1.20.1-20230612.114412@zip]", "server": "[de.oceanlabs.mcp:mcp_config:1.20.1-20230612.114412@zip]"},
    "MC_SLIM": {"client": "[net.minecraft:client:1.20.1-20230612.114412:slim]", "server": "[net.minecraft:server:1.20.1-20230612.114412:slim]"},
    "MC_EXTRA": {"client": "[net.minecraft:client:1.20.1-20230612.114412:extra]", "server": "[net.minecraft:server:1.20.1-20230612.114412:extra]"},
    "BINPATCH": {"client": "/data/client.lzma", "server": "/data/server.lzma"},
    "SERVER_ONLY": {"server": "'server'"}
  }
}"#;

/// 夹具 profile。
pub(crate) fn profile() -> InstallProfile {
    serde_json::from_str(FORGE_PROFILE).expect("夹具 install profile 应可解析")
}

/// 一个临时数据根：**用例结束后目录必须不存在**（`Drop` 递归删，M526）。
///
/// 名字自带 pid + 进程内计数 + 用例名：`cargo test` 默认多线程跑，同 tag 的两次调用靠
/// 计数分开，跨进程靠 pid 分开。返回的是**守卫**而不是裸 `PathBuf`：裸路径没人负责删，
/// 改前每跑一遍就在系统 temp 下留 6 个目录（`ull-processors-*`，M526 实测）。
pub(crate) struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    /// 根路径。
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Deref for TempRoot {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

/// 让 `GameLayout::new(&root)` 这类 `impl Into<PathBuf>` 形参照旧收下守卫（不改调用点）。
impl From<&TempRoot> for PathBuf {
    fn from(root: &TempRoot) -> Self {
        root.path.clone()
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// 一个临时数据根（目录由用例自己按需建，同改前）。
pub(crate) fn temp_root(tag: &str) -> TempRoot {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
    TempRoot {
        path: std::env::temp_dir().join(format!(
            "ull-processors-{}-{tag}-{unique}",
            std::process::id()
        )),
    }
}

/// **M526 判据**：用例结束后目录不存在（不是「源码里写了 `remove_dir_all`」）。
///
/// 变异：删掉 `impl Drop for TempRoot` ⇒ 红在下面的 `!path.exists()`。
#[test]
fn a_temp_root_is_gone_when_the_case_ends() {
    let path = {
        let root = temp_root("guard-contract");
        std::fs::create_dir_all(root.path().join("scratch")).expect("建目录");
        std::fs::write(root.path().join("scratch/built.jar"), b"stub").expect("写文件");
        assert!(root.path().is_dir(), "用例体里目录应该在");
        root.path().to_path_buf()
    };
    assert!(
        !path.exists(),
        "用例结束后目录必须不存在：{}",
        path.display()
    );
}
