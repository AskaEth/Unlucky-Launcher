//! `host::launch` 的回归用例（M157 r3 复审 P2-1）：装配用的游戏版本必须是**继承链的 MC 根版本**。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use unlucky_core::launch::process::{
    DEFAULT_SHUTDOWN_GRACE, DEFAULT_STARTUP_TIMEOUT, SHUTDOWN_GRACE_ENV, STARTUP_TIMEOUT_ENV,
};

use super::*;

/// 一次性临时目录（同 `host::launch_args` 测试：不引第三方 tempfile）。
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ull-host-launch-{tag}-{}-{seq}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("建临时目录");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_version(env: &HostEnv, id: &str, json: &str) {
    let path = env.game.version_json(id);
    std::fs::create_dir_all(path.parent().expect("版本目录")).expect("版本目录");
    std::fs::write(&path, json).expect("写版本 JSON");
}

/// **周快照 + 加载器实例**的装配：`SnapshotInput.game_version` 要拿继承链根的 `26w14a`，
/// 不是带加载器后缀的 `26w14a-fabric-0.16.5`。
///
/// 抓得住：`build_request` 回退成 `game_version: None`（装配链用 `version_id` 判门限）——
/// 那时 `GameVersion::is_weekly_snapshot` 的 6 字符形态认不出这个 id，`--graphicsBackend`
/// 会在拼装链里被静默跳过，而详情页的门槛（`host::launch_args::backend_gate`，用根版本）
/// 显示「可用」——正是复审复现的「UI 说能开、命令行里没有」。
/// 抓不住：拼装本身（`crates/core/src/launch/overrides/tests.rs` 的
/// `modded_weekly_snapshot_needs_the_root_version_for_the_gate` 出完整 argv）。
#[test]
fn weekly_loader_instance_assembles_against_the_mc_root_version() {
    let dir = TempDir::new("weekly");
    let env = HostEnv::at_root(dir.path());
    std::fs::create_dir_all(env.layout.config()).expect("config 目录");

    // 周快照本体：库表带 lwjgl-vulkan（能力位），主类齐全。
    write_version(
        &env,
        "26w14a",
        r#"{"id":"26w14a","type":"snapshot","mainClass":"net.minecraft.client.main.Main",
            "libraries":[{"name":"org.lwjgl:lwjgl-vulkan:3.4.3"}]}"#,
    );
    // Fabric 层：只写自己的主类 + inheritsFrom（真实落盘形状）。
    write_version(
        &env,
        "26w14a-fabric-0.16.5",
        r#"{"id":"26w14a-fabric-0.16.5","inheritsFrom":"26w14a",
            "mainClass":"net.fabricmc.loader.impl.launch.knot.KnotClient"}"#,
    );

    let target = LaunchTarget {
        id: "inst-1".to_string(),
        name: "周快照 Fabric".to_string(),
        version_id: "26w14a-fabric-0.16.5".to_string(),
        account: None,
    };
    let (request, _warnings) = build_request(&env, &target).expect("装配应成功");

    assert_eq!(
        request.instance.version.raw(),
        "26w14a",
        "装配用的游戏版本必须是继承链的 MC 根版本（带加载器后缀的 id 会让周快照门限失效）"
    );
    assert!(
        request.instance.version.is_weekly_snapshot(),
        "根版本要能被识别成周快照形态"
    );
    assert!(
        request.manifest.has_vulkan_backend,
        "能力位来自继承链解析后的库表（lwjgl-vulkan 在父层）"
    );
    assert!(
        !request.instance.version.is_known(),
        "周快照刻意不可排序（is_known=false），门限只能靠库表兜底"
    );
}

/// M298：收尾失败出口的**会话归属单一来源**。
///
/// 抓得住：`publish_before_start` 的返回值与它登记的那份现场的 `session` 不是同一个值——
/// 那正是「报告空串 / 收尾事件非空 ⇒ 界面侧并发守卫判成别人的报告 ⇒ 静默不弹」的成因。
/// 抓不住：界面那一步真的弹了（那条在 `crates/app-iced/src/app/dialog/tests.rs`）。
#[test]
fn a_failure_with_a_session_registers_and_returns_the_same_session() {
    let dir = TempDir::new("attribution");
    let env = HostEnv::at_root(dir.path());
    let ctx = ReportContext::new(
        "inst-1",
        "生存",
        "1.20.4",
        env.layout.data().join("instances/inst-1"),
        env.layout.logs(),
        std::time::SystemTime::now(),
        "os=windows",
    );
    let log = env.sessions_root().join("9f2c.jsonl");
    let attribution = SessionAttribution {
        id: "9f2c",
        log: Some(log.as_path()),
    };
    let session = publish_before_start(
        &ctx,
        Some(&attribution),
        "spawn",
        "会话写入器不可用（锁中毒）",
    );
    assert_eq!(session, "9f2c", "发出去的会话必须是归属的那一条");
    let report = crash_report::failing_launch().expect("登记过现场");
    assert_eq!(report.session, session, "报告与收尾事件必须同源");
    assert_eq!(report.session_log.as_deref(), Some(log.as_path()));

    // 反向守卫：进程没起来的出口，空串是事实（不许为了"凑非空"编一个 id）。
    let none = publish_before_start(&ctx, None, "version_manifest", "缺清单");
    assert!(none.is_empty());
    assert!(crash_report::failing_launch()
        .expect("登记过")
        .session
        .is_empty());
    crash_report::clear();
}

/// P2：GUI 的启动器配置必须**吃**看门狗环境变量（与 CLI 的 `.with_watchdog_env()` 对齐）。
///
/// 抓得住：`launcher_config` 漏掉 `.with_watchdog_env()`——那样超时句里「设
/// `ULL_LAUNCH_STARTUP_TIMEOUT_SECS`」的建议在 GUI 上完全无效。
#[test]
fn watchdog_env_overrides_are_honored_by_the_gui_config() {
    static ENV_LOCK: Mutex<()> = Mutex::new(());
    let _lock = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());

    struct Restore {
        startup: Option<String>,
        shutdown: Option<String>,
    }
    impl Drop for Restore {
        fn drop(&mut self) {
            match self.startup.take() {
                Some(value) => std::env::set_var(STARTUP_TIMEOUT_ENV, value),
                None => std::env::remove_var(STARTUP_TIMEOUT_ENV),
            }
            match self.shutdown.take() {
                Some(value) => std::env::set_var(SHUTDOWN_GRACE_ENV, value),
                None => std::env::remove_var(SHUTDOWN_GRACE_ENV),
            }
        }
    }
    let _restore = Restore {
        startup: std::env::var(STARTUP_TIMEOUT_ENV).ok(),
        shutdown: std::env::var(SHUTDOWN_GRACE_ENV).ok(),
    };

    std::env::remove_var(STARTUP_TIMEOUT_ENV);
    std::env::remove_var(SHUTDOWN_GRACE_ENV);
    let dir = TempDir::new("watchdog-env");
    let env = HostEnv::at_root(dir.path());

    let defaults = launcher_config(&env);
    assert_eq!(
        defaults.process.startup_timeout, DEFAULT_STARTUP_TIMEOUT,
        "不设环境变量时必须用 core 的默认启动预算"
    );
    assert_eq!(
        defaults.process.shutdown_grace, DEFAULT_SHUTDOWN_GRACE,
        "不设环境变量时必须用 core 的默认关闭宽限"
    );

    std::env::set_var(STARTUP_TIMEOUT_ENV, "1");
    let overridden = launcher_config(&env);
    assert_eq!(
        overridden.process.startup_timeout,
        Duration::from_secs(1),
        "GUI 必须读到 ULL_LAUNCH_STARTUP_TIMEOUT_SECS=1（与 CLI 同一组变量）"
    );
    assert_eq!(
        overridden.process.shutdown_grace, DEFAULT_SHUTDOWN_GRACE,
        "只设启动预算时，关闭宽限仍是默认值"
    );
}
