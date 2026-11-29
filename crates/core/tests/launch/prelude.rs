//! 测试共用设施。
//!
//! **crate 名只在本文件出现**（tower 定案 `unlucky_core`；若 M11 改包名，只改这里）。

use std::ffi::OsStr;
use std::fs::File;
use std::io::Write;
use std::ops::Deref;
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

pub use unlucky_core::launch::args_table::{assemble, AssembledCommand, AssemblyWarning};
pub use unlucky_core::launch::argument::{ArgumentEntry, Rule};
pub use unlucky_core::launch::command_builder::{self, CommandBuilder};
pub use unlucky_core::launch::error::{AssemblyError, LaunchError, MissingComponent};
pub use unlucky_core::launch::exit_analysis::{self, ExitType};
pub use unlucky_core::launch::game_version::GameVersion;
pub use unlucky_core::launch::log_level::{self, Level};
pub use unlucky_core::launch::platform::{OsFamily, PlatformCtx};
pub use unlucky_core::launch::pump::{LineSink, LogLine, RingBuffer, RingBufferConfig, Stream};
pub use unlucky_core::launch::redact::{Redactor, TOKEN_PLACEHOLDER};
pub use unlucky_core::launch::request::*;
pub use unlucky_core::launch::session::{EndReason, SessionMeta, SessionSink, SessionWriter};
pub use unlucky_core::launch::session_index;
pub use unlucky_core::launch::window_detect::WindowDetector;

pub use unlucky_core::launch::adapter::{
    build_request, AdapterOptions, AdapterWarning, LibraryInput, SnapshotInput,
};
pub use unlucky_core::launch::crash_scan::CrashSource;
pub use unlucky_core::launch::diagnosis_hook::{DiagnosisHook, DiagnosisRequest};
pub use unlucky_core::launch::launch_session::SessionHandle;
pub use unlucky_core::launch::launcher::{DryRun, Launcher, LauncherConfig};
pub use unlucky_core::launch::process::ProcessConfig;
pub use unlucky_core::launch::sink::{CompositeSink, CountingSink, FnSink};

/// 断言 argv 逐项相等，失败时打印全部实际值。
pub fn assert_argv(command: &AssembledCommand, expected: &[&str]) {
    let actual = command.argv();
    if actual.len() != expected.len() {
        panic!(
            "argv 长度 {} != 期望 {}\n实际:\n{:#?}",
            actual.len(),
            expected.len(),
            actual
        );
    }
    for (index, (actual, expected)) in actual.iter().zip(expected.iter()).enumerate() {
        assert_eq!(actual, expected, "第 {index} 个参数不同");
    }
}

/// 一个“1.12.2 + Forge”的基准请求（Windows/x86_64）。
pub fn legacy_forge_request() -> (LaunchRequest, PlatformCtx) {
    let ctx = PlatformCtx::new(OsFamily::Windows, "x86_64");
    let request = LaunchRequest {
        instance: InstanceInfo {
            id: "inst-1".to_string(),
            name: "1.12.2-Forge".to_string(),
            version: GameVersion::parse("1.12.2"),
            version_type: "release".to_string(),
        },
        launcher: LauncherInfo {
            name: "UnluckyLauncher".to_string(),
            version: "0.1.0".to_string(),
        },
        java: JavaSelection::new("C:/java/bin/java.exe", 17, 64),
        memory: MemoryOptions {
            min_mb: Some(1024),
            max_mb: Some(4096),
        },
        manifest: ManifestArgs {
            main_class: Some("net.minecraft.launchwrapper.Launch".to_string()),
            ..ManifestArgs::default()
        },
        dirs: LaunchDirs {
            game_dir: PathBuf::from("C:/mc"),
            assets_root: PathBuf::from("C:/mc/assets"),
            game_assets: PathBuf::from("C:/mc/assets/virtual/legacy"),
            assets_index: "1.12".to_string(),
            natives_dir: PathBuf::from("C:/mc/versions/1.12.2/natives-windows-x86_64"),
            library_dir: PathBuf::from("C:/mc/libraries"),
            primary_jar: PathBuf::from("C:/mc/versions/1.12.2/1.12.2.jar"),
        },
        classpath: vec![
            PathBuf::from("C:/mc/libraries/a.jar"),
            PathBuf::from("C:/mc/libraries/b.jar"),
        ],
        auth: AuthPlaceholders {
            player_name: "Steve".to_string(),
            uuid: "0123456789abcdef0123456789abcdef".to_string(),
            access_token: "SECRET-TOKEN-123456".to_string(),
            user_type: "msa".to_string(),
            user_properties: "{}".to_string(),
        },
        log4j: Log4jOptions {
            enabled: true,
            config_file: Some(PathBuf::from("C:/mc/log4j2.xml")),
            debug: false,
        },
        // 大部分断言只关心“命令骨架”，优化参数会淹没差异；需要时单独打开。
        optimization: OptimizationOptions {
            enabled: false,
            physical_memory_mb: None,
        },
        language: "zh-CN".to_string(),
        features: FeatureSet {
            has_custom_resolution: true,
            ..FeatureSet::default()
        },
        resolution: Some(Resolution {
            width: 854,
            height: 480,
        }),
        ..LaunchRequest::default()
    };
    (request, ctx)
}

/// 保留测试临时目录的开关：**设成 `1`** 才保留，其余（含不设）一律自动删。
pub const KEEP_TEMP_ENV: &str = "ULL_KEEP_TEST_TEMP";

/// 一条测试临时目录的**租约**：活着的时候目录在，`drop` 时递归删掉。
///
/// # 为什么默认删
///
/// M526 复审数出这两个助手（[`temp_dir`] / [`temp_sessions_root`]）在 launch 一棵测试树里就有 **51
/// 个调用点、8 个文件**（`adapter_cases` 4 / `graphics_backend_cases` 1 / `natives_cases` 7 /
/// `natives_dry_run_cases` 9 / `pipeline_cases` 14 / `process_smoke` 1 / `session_events` 5 /
/// `watchdog_cases` 10；M528 复审核过的数，别按目录数记），每跑一轮 core 全量测试就在系统 temp 下多
/// ~41 个 `ull-launch-*` 目录；本机因此攒出过一次 24G 的 `%TEMP%` 垃圾（`Temp\2`）。**「留着看现场」
/// 这层意图是真的**（M526 就靠现场目录排过「`cmd` 还开着 `.bat` 句柄」），所以不是改成只保留，而是
/// **默认自清、需要时保留**：
///
/// ```text
/// cargo test -p unlucky-core --test launch                       # 默认：每个用例结束就删
/// ULL_KEEP_TEST_TEMP=1 cargo test -p unlucky-core --test launch -- --nocapture  # 保留 + 打路径
/// ```
///
/// 保留时 stderr 会打一行 `[ull-test-temp] 保留 <绝对路径>`，否则人找不到现场。`-- --nocapture`
/// 是必须的：libtest 默认把**通过**用例的 stderr 吞掉；不加也能靠 `ls "$TEMP"/ull-launch-*` 找
/// （目录名里有用例名 + pid）。
///
/// # 清理口径
///
/// 删不掉就**放手**：测试进程可能被 kill、刚被结束的子进程可能还占着目录里的文件。失败前重试
/// **40 × 50ms = 2s**（与 M526 给 `RunDir` 的窗口同量级，见 `Drop` 里的注释），最终仍失败也不
/// panic —— 清理不该把一条通过的用例拖红，宁可留一个目录。
///
/// 用法上它是 `Path` 的替身（[`Deref`] + [`AsRef`]），所以 `lease.join("x")`、`&lease` 传给要
/// `&Path` 的函数、`LauncherConfig::new(&lease)`（`impl Into<PathBuf>`）都照旧；只要别让它提前
/// drop（别把它移进只活一瞬间的临时值里）。
///
/// 它**没有** `Clone`（克隆一条租约 = 两个 `Drop` 抢着删同一棵树，语义上就是双删），所以原先
/// `dir.clone()` 那三处（`adapter_cases.rs` 里给 `SnapshotInput::game_dir` 的）改成
/// `dir.to_path_buf()`；其余调用点只跟着「`RunDir` 那层包装撤掉」改了持有方式，语义一字未动。
pub struct TempLease {
    path: PathBuf,
    keep: bool,
}

impl TempLease {
    /// 建租约，是否保留由 [`KEEP_TEMP_ENV`] 在**创建时**定。
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            keep: keep_requested(),
        }
    }

    /// 强制保留（只给下面那条契约自检用）：探针不去改进程环境变量 —— `set_var` 是进程级全局状态，
    /// 测试并行跑，改了会污染别人的判据。
    fn forced_keep(mut self) -> Self {
        self.keep = true;
        self
    }

    /// 目录路径。
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Deref for TempLease {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for TempLease {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<OsStr> for TempLease {
    fn as_ref(&self) -> &OsStr {
        self.path.as_os_str()
    }
}

impl Drop for TempLease {
    fn drop(&mut self) {
        if self.keep {
            if self.path.exists() {
                eprintln!(
                    "[ull-test-temp] 保留 {}（{KEEP_TEMP_ENV}=1，用完自己删）",
                    self.path.display()
                );
            }
            return;
        }
        // 窗口是 **40 × 50ms = 2s**，与 M526 为 `RunDir` 写的那份逐字一致（撤掉 `RunDir` 后，这份
        // 窗口由这里独扛）。理由没变：`tree_kill::force_kill` **送达即返回**、不等进程真的走，刚被
        // 结束的 `cmd` 可能还开着脚本 `.bat` 的句柄（M526 的现场就是这个）；而吃这个风险的正是
        // watchdog / pipeline 那批「真 spawn + force_kill + `.bat`」的用例 —— 最需要窗口的恰是它们。
        // 代价只在清理失败路径上多最多 2s 收尾，正常路径第一次就删掉、零开销。
        // 旁证（不是结论）：M528 r1 复议实测 6 轮 watchdog 无残留。
        for _ in 0..40 {
            if !self.path.exists() || std::fs::remove_dir_all(&self.path).is_ok() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
}

fn keep_requested() -> bool {
    std::env::var(KEEP_TEMP_ENV).is_ok_and(|value| value.trim() == "1")
}

/// 一个唯一的临时目录，**用例结束即删**（[`TempLease`]）；需要现场时设 [`KEEP_TEMP_ENV`]。
pub fn temp_dir(name: &str) -> TempLease {
    let dir = unique_path("ull-launch-", name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("创建临时目录");
    TempLease::new(dir)
}

/// 一个唯一的临时会话根目录，**用例结束即删**（[`TempLease`]）；需要现场时设 [`KEEP_TEMP_ENV`]。
///
/// 与 [`temp_dir`] 的唯一差别：这里**不建目录**（谁写盘谁建），所以没写盘的用例结束后删是无操作。
pub fn temp_sessions_root(name: &str) -> TempLease {
    let root = unique_path("ull-launch-test-", name);
    let _ = std::fs::remove_dir_all(&root);
    TempLease::new(root)
}

/// `%TEMP%/<前缀><用例名>-<pid>-<纳秒>`：同一用例并跑也不会撞（纳秒 + pid）。
fn unique_path(prefix: &str, name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!("{prefix}{name}-{}-{nanos}", std::process::id()))
}

/// **M528 判据**：默认（不设 [`KEEP_TEMP_ENV`]）—— 用例结束后目录不存在。
///
/// 变异：删掉 `impl Drop for TempLease` 里那次 `remove_dir_all` ⇒ 红在下面的 `!path.exists()`。
#[test]
fn a_temp_dir_is_gone_when_the_case_ends() {
    if keep_requested() {
        // `ULL_KEEP_TEST_TEMP=1` 是人工看现场用的：那时目录本来就该留着，这条判据不成立也不该红。
        eprintln!("[ull-test-temp] {KEEP_TEMP_ENV}=1：跳过「结束即删」判据（保留模式下本就不删）");
        return;
    }
    let path = {
        let dir = temp_dir("lease-guard-default");
        std::fs::write(dir.join("evidence.txt"), b"evidence").expect("在租约里写文件");
        assert!(dir.is_dir(), "用例体里目录应该在：{}", dir.display());
        dir.path().to_path_buf()
    };
    assert!(
        !path.exists(),
        "用例结束后目录必须不存在（默认自清）：{}",
        path.display()
    );
}

/// **M528 判据**：保留模式 —— 租约 drop 之后目录**仍在**（stderr 那行路径由门禁实跑另验，测试进程内
/// 抓不到自己的 stderr）。
///
/// 这里用 [`TempLease::forced_keep`] 而不是给进程设环境变量：`set_var` 是进程级全局状态，测试并行
/// 跑，改了会污染别人的判据。开关名 → 行为的接线由门禁**实跑**覆盖（`ULL_KEEP_TEST_TEMP=1` 跑子集，
/// 目录数必须增加、stderr 必须有路径）；这条只钉「保留时不删 + 保留时不 panic」。
///
/// 变异：把 `Drop` 里 `if self.keep` 那段删掉 ⇒ 红在 `path.is_dir()`。
#[test]
fn a_kept_lease_survives_the_case_end() {
    let path = {
        let dir = temp_dir("lease-guard-kept").forced_keep();
        std::fs::write(dir.join("evidence.txt"), b"evidence").expect("在租约里写文件");
        assert!(dir.is_dir(), "用例体里目录应该在：{}", dir.display());
        dir.path().to_path_buf()
    };
    assert!(
        path.is_dir(),
        "保留模式下目录必须留下（现场）：{}",
        path.display()
    );
    std::fs::remove_dir_all(&path).expect("探针自己收拾干净");
}

/// 读回 jsonl 的每一行并解析成 JSON。
pub fn read_events(path: &std::path::Path) -> Vec<serde_json::Value> {
    let text = std::fs::read_to_string(path).expect("读取会话文件");
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("解析事件行"))
        .collect()
}

/// 造一个假 jar（`zip` Stored 模式，不依赖真下载）：`entries` 是（条目名, 内容）。
///
/// natives 用例共用（真解压与 `--dry-run` 预览两边都要现造 jar）。
pub fn make_jar(path: &Path, entries: &[(&str, &[u8])]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("建 jar 目录");
    }
    let file = File::create(path).expect("建 jar");
    let mut writer = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, bytes) in entries {
        writer.start_file(*name, options).expect("写条目");
        writer.write_all(bytes).expect("写条目内容");
    }
    writer.finish().expect("收尾 jar");
}

/// 一份 1.16.5 风格的 natives jar 的条目集（2 个原生库 + 4 条该被排除的噪音）。
pub fn lwjgl_jar_entries() -> Vec<(&'static str, &'static [u8])> {
    vec![
        ("lwjgl.dll", b"DLL-BYTES".as_slice()),
        ("OpenAL.dll", b"OPENAL-BYTES".as_slice()),
        ("META-INF/MANIFEST.MF", b"manifest".as_slice()),
        ("META-INF/LWJGL.SF", b"signature".as_slice()),
        ("lwjgl.dll.sha1", b"deadbeef".as_slice()),
        ("README.txt", b"noise".as_slice()),
    ]
}
