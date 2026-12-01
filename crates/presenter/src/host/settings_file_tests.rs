//! **M507 的产品落点：钉根 + `core.launcher_home` 覆盖下，一次运行只有一份设置文件。**
//!
//! 为什么这条不在 `settings_bridge/pinned_tests.rs`：它要用 `set_at`（本模块私有）与产品入口
//! `set` 的那套实参，放在 `host::settings` 里才不必为了用例放宽可见性。桥那一侧（`settings_file` /
//! `rehomed_pinned` 两个纯函数与五种情形的那张表）在 `settings_bridge::pinned_tests`。
//!
//! **进程级状态**：`record_pin` 是「一个进程一个数据根」（`static PINNED`），所以这里与
//! `host::settings::pinned_tests` / `host::env::tests` 抢同一个 `PIN_TEST_LOCK`，并靠 `Drop` 守卫在
//! panic 路径上也把钉根擦掉。

use super::*;
use crate::host::env::{forget_pin, portable_config_path, record_pin, PIN_TEST_LOCK};
use crate::settings_bridge::SettingsBridge;

/// 无论怎么退出（含 panic）都把进程级钉根擦掉：留着它后面的用例会继承一条临时路径。
struct PinReset;

impl Drop for PinReset {
    fn drop(&mut self) {
        forget_pin();
    }
}

/// 文件的原文（判「这个键**写进去了没有**」——`doc().effective_str` 会补 schema 默认值，
/// 拿它判有无会把「缺键 = 出厂 portable」当成「文件里有」）。
fn text_of(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// **M507**：钉根 + `core.launcher_home = Y` 时，桥写的那一格与页面读的那一格是同一份文件。
///
/// 三拍照 `App::new` / `build_backend` 逐字复现：
///
/// 1. `record_pin(X)`（唯一来源：命令行 `--data-dir`）；
/// 2. `SettingsBridge::with_path(config_path(X))` —— 桥的构造那一行；
/// 3. `HostEnv::at_data_root(X)` —— 后端那一行。
///
/// 修之前：桥落在 `X/.ULL/config/launcher.json`（引导配置），而 `HostEnv::launcher_config()` 与
/// `set` 的普通键都在 `Y/config/launcher.json` ⇒ 桥写的 `ui.*` / `appearance.*` 与页面读的那一份
/// 不是同一个文件（一次运行两份设置文件）。
///
/// 变异证明（只改实现侧那一行）：让 `settings_bridge::rehomed_pinned` 原样返回 ⇒ 第一句
/// `assert_eq!` 红（`left: <pin>/.ULL/config/launcher.json`），「引导配置不许再装 UI 偏好」也红。
#[test]
fn a_pinned_launch_with_a_launcher_home_override_has_one_settings_file() {
    let _lock = PIN_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _reset = PinReset;
    forget_pin();

    let base = std::env::temp_dir().join(format!("ull-m507-product-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let exe = base.join("exe");
    let pinned = base.join("usb");
    let home = base.join("local");
    for dir in [&exe, &pinned, &home] {
        std::fs::create_dir_all(dir).expect("建目录");
    }
    std::fs::create_dir_all(pinned.join(".ULL/config")).expect("建引导配置目录");
    // 引导配置说：启动器目录在别处（M491：钉根下覆盖键照样生效）。反斜杠在 JSON 里是转义符 ⇒ 换成 `/`。
    std::fs::write(
        portable_config_path(&pinned),
        format!(
            r#"{{"core":{{"launcher_home":"{}"}}}}"#,
            home.display().to_string().replace('\\', "/")
        ),
    )
    .expect("写引导配置");

    // 产品三拍。
    assert!(record_pin(&pinned), "登记钉根");
    let mut bridge = SettingsBridge::with_path(crate::backend::config_path(&pinned));
    let env = HostEnv::at_data_root(&pinned);

    let settings_file = env.launcher_config();
    let boot_file = crate::backend::config_path(&pinned);
    assert_ne!(boot_file, settings_file, "前提：覆盖键真的把根挪走了");

    // ① 桥与「本进程的设置文件」逐字同一份。
    assert_eq!(
        bridge.path(),
        Some(settings_file.as_path()),
        "桥开的那份必须就是 `launcher_config()`（M507：修之前是引导配置那一份）"
    );

    // ② 桥写一格（UI 偏好）⇒ 落进那份；`set_at` 写一格（`appearance.*`，桥读的正是它）⇒ 也落进那份。
    assert!(bridge.persist_nav_collapsed(true), "写盘");
    set_at(
        &env,
        Some(&exe),
        Some(&pinned),
        "appearance.window_opacity",
        "0.8",
    )
    .expect("写整窗透明度");
    // ③ 数据根四键仍落引导配置（M498 的契约）——那是 X 这一运行唯一该装的东西。
    set_at(
        &env,
        Some(&exe),
        Some(&pinned),
        "core.data_mode",
        "portable",
    )
    .expect("写模式");

    // 「重启」= 换一份新建的桥读同一份文件。
    let reopened = SettingsBridge::with_path(&settings_file);
    assert!(reopened.load_nav_collapsed(), "UI 偏好必须与桥写的是同一份");
    assert!(
        (reopened.load_base().window_opacity - 0.8).abs() < 1e-6,
        "`set_at` 写的 `appearance.*` 桥必须读到（同一份文件才可能读到）；实际 {}",
        reopened.load_base().window_opacity
    );

    // 两个文件的**角色**：引导配置只装 `core.*` 四键，生效配置不装它们（与不钉根的标准档同形：
    // 便携那份是引导配置、解析后那份才是设置文件）。
    let boot = text_of(&boot_file);
    let live = text_of(&settings_file);
    assert!(
        boot.contains("data_mode"),
        "引导配置仍装数据根四键（M498）：{boot}"
    );
    assert!(
        !boot.contains("nav_collapsed"),
        "引导配置不许再装 UI 偏好（M507：修之前就装在这里）：{boot}"
    );
    assert!(
        !live.contains("data_mode"),
        "生效配置不装数据根四键：{live}"
    );

    std::fs::remove_dir_all(&base).ok();
}
