//! **M507：一次运行只有一份设置文件（桥那一侧的落点表）。**
//!
//! M498 修掉了「写进没人读的那份」（`set` 的落点），但**谁去哪一份读**没统一：钉根
//! （`--data-dir X`）且 `X/.ULL/config/launcher.json` 里有绝对路径 `core.launcher_home = Y` 时，
//! 桥仍对着 X 开（`App::new` 的 `with_path(config_path(root))`），而 `HostEnv::launcher_config()`
//! 是 `Y/config/launcher.json`（覆盖键在钉根下照样生效）⇒ 一次运行两份「本进程的设置文件」。
//!
//! | 用例 | 在哪 | 走哪条线 | 抓得住 |
//! |---|---|---|---|
//! | [`the_bridge_names_the_same_settings_file_as_the_host`] | 本文件 | 纯路径（五种情形逐行、每行三格） | `settings_file` / `rehomed_pinned` 这两跳把哪一格答错 |
//! | `host::settings::settings_file_tests::a_pinned_launch_with_a_launcher_home_override_has_one_settings_file` | `host/settings_file_tests.rs` | **生产线**：`record_pin` + `with_path(config_path)` + `at_data_root` + 真写盘 | 上面那张表的产品落点（桥写的那一格到底在哪个文件里） |
//!
//! 为什么必须两条（`DevDocs/00-踩坑记录-p8.md` 的教训）：「测注入的孪生兄弟」不是覆盖——本文件这张表
//! 把 `pin` 自己递进去，`with_path` 那一跳（谁把钉根交给回代）改坏了它照样绿，只有另一条会红。
//! 反过来，那一条走的是产品入口、看不见这张表的五种情形（②标准档要真去问 `%APPDATA%`，④⑤ 要分别看
//! 「无覆盖」与「有覆盖」），所以两条都不能删。
//!
//! **进程级状态**：`record_pin` 是「一个进程一个数据根」（`static PINNED`），所以本文件的用例也取
//! [`PIN_TEST_LOCK`]（与 `host::settings::pinned_tests` / `host::env::tests` 同一把闸），并靠
//! [`PinReset`] 在 panic 路径上也把钉根擦掉。

use super::*;
use crate::host::env::{forget_pin, portable_config_path, record_pin, PIN_TEST_LOCK};

/// 无论怎么退出（含 panic）都把进程级钉根擦掉：留着它后面的用例会继承一条临时路径。
struct PinReset;

impl Drop for PinReset {
    fn drop(&mut self) {
        forget_pin();
    }
}

/// 临时树里的一棵根（`<dir>/.ULL/config` 建好）。
fn root(label: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("ull-m507-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".ULL/config")).expect("建目录");
    root
}

/// 路径写成 JSON 里的样子（Windows 的反斜杠是转义符：`\U` 会让整份文档解析失败）。
fn as_json(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

/// 写进某个根的那份**引导配置**（`<root>/.ULL/config/launcher.json`：`core.*` 四键的落点）。
fn write_bootstrap(root: &Path, json: &str) {
    std::fs::write(portable_config_path(root), json).expect("写引导配置");
}

/// 一行情形的**三个**落点，三者必须逐字相同：
///
/// | 那一格 | 产品里是谁算的 |
/// |---|---|
/// | `host` | `build_backend` → `HostEnv::at_data_root` / `HostEnv::resolve` → `launcher_config()` |
/// | `with_path` | `App::new` 的 `SettingsBridge::with_path(config_path(root))`（钉根）/ `open()`（不钉根） |
/// | `settings_file` | `open()` 的内部那一跳：`settings_file(exe_dir, pin)`（钉根时 `pin` 那一格真的承重） |
///
/// `(None, ..)` = 这一档在这台机器上解析不出来（标准模式缺 `APPDATA`）⇒ 该行跳过。
fn pair(
    label: &str,
    exe: &Path,
    pin: Option<&Path>,
) -> (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>) {
    let portable = portable_config_path(exe);
    let host = crate::host::env::resolve_for(exe, &portable, pin)
        .map(|data| data.layout().launcher_config());
    if host.is_none() {
        return (None, None, None);
    }
    let bridge = match pin {
        // 钉根那一拍：`App::new` 的 `with_path(config_path(root))`（回代看得见 `process_pin()`）。
        Some(root) => {
            forget_pin();
            assert!(record_pin(root), "{label}：第一次登记必须成功");
            let path = rehomed_pinned(crate::backend::config_path(root));
            forget_pin();
            path
        }
        // 不钉根那一拍：`open()` 本身就是这一跳（`settings_file(exe, None)`）。
        None => settings_file(exe, None),
    };
    // `open()` 的内部那一跳，`pin` 直接递给它（不需要真 `current_exe()`）。钉根带覆盖时它必须
    // 自己答出 `Y/config/launcher.json`——M507 修的就是这一格，它也是 `settings_file` 的 `pin`
    // 参数**唯一的承重处**（只把这一格丢掉，⑤ 行就得红）。
    let by_settings_file = settings_file(exe, pin);
    (host, Some(bridge), Some(by_settings_file))
}

/// **M507 一张表**：五种情形下三处落点（`launcher_config()` / 桥的构造 / `open()` 内部那一跳）
/// 必须**逐字同一份**。
///
/// | 情形 | 生效启动器目录 | 设置文件（三处都该答这一个） |
/// |---|---|---|
/// | ① 无钉根 + 便携（默认） | `<exe>/.ULL` | `<exe>/.ULL/config/launcher.json` |
/// | ② 无钉根 + 标准 | `%APPDATA%/ULL` | `%APPDATA%/ULL/config/launcher.json` |
/// | ③ 无钉根 + 自定义 | `<R>/.ULL` | `<R>/.ULL/config/launcher.json` |
/// | ④ 钉根 + 无覆盖 | `<pin>/.ULL` | `<pin>/.ULL/config/launcher.json` |
/// | ⑤ 钉根 + `core.launcher_home=Y` | `Y` | `Y/config/launcher.json` |
///
/// ⑤ 就是 M507：修之前桥那一侧答的是 `<pin>/.ULL/config/launcher.json`（引导配置），
/// 与 ①~④ 的「桥 = 生效根」逐格不同。
///
/// 变异证明（三条各红一处，互不覆盖）：
/// - 把 [`rehomed_pinned`] 改成原样返回 ⇒ **⑤ 行**的「桥的构造」那一格红；
/// - 把 [`settings_file`] 的 `pin` 参数丢掉（`resolve_for(.., None)`）⇒ **④ 行**的「`open()` 内部那一跳」
///   那一格红（`left: <exe>/.ULL/…`）——两条钉根行都会这样落，④ 只是先被遍历到的那一条。这一格就是
///   那个参数**唯一的承重处**（产品那条用例走 `with_path`，不经过它）；
/// - 把 `<pin>/.ULL` 与「解析后」两份混成一份（`rehomed_pinned` 直接返回 `config_path(root)`）⇒ ⑤ 行红。
///
/// **抓不住** `open()` 里真实 `current_exe()` 的取值（那一跳由 `App::new` 的产品顺序保证，用例只能
/// 注入 `exe`）。
#[test]
fn the_bridge_names_the_same_settings_file_as_the_host() {
    let _lock = PIN_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _reset = PinReset;
    forget_pin();

    let base = root("table");

    // ① 便携：文件都不存在（缺键 = 便携）。
    let exe = base.join("exe");
    std::fs::create_dir_all(exe.join(".ULL/config")).expect("建 exe");
    let portable = pair("① 无钉根 + 便携", &exe, None);

    // ③ 自定义：根从**便携配置**来（钉根下 `core.*` 不参与解析）。
    let custom_root = base.join("custom");
    std::fs::create_dir_all(&custom_root).expect("建 custom");
    let exe_custom = base.join("exe-custom");
    std::fs::create_dir_all(exe_custom.join(".ULL/config")).expect("建 exe");
    write_bootstrap(
        &exe_custom,
        &format!(
            r#"{{"core":{{"data_mode":"custom","data_custom_root":"{}"}}}}"#,
            as_json(&custom_root)
        ),
    );
    let custom = pair("③ 无钉根 + 自定义", &exe_custom, None);

    // ④ 钉根 + 无覆盖：`--data-dir X`，X 那份引导配置里没写覆盖键。
    let plain_root = base.join("pin-plain");
    std::fs::create_dir_all(plain_root.join(".ULL/config")).expect("建 pin");
    let plain = pair("④ 钉根 + 无覆盖", &exe, Some(&plain_root));

    // ⑤ 钉根 + `core.launcher_home = Y`：M507 就活在这一格。
    let pinned = base.join("pin-moved");
    let home = base.join("moved-home");
    std::fs::create_dir_all(pinned.join(".ULL/config")).expect("建 pin");
    std::fs::create_dir_all(&home).expect("建 moved-home");
    write_bootstrap(
        &pinned,
        &format!(r#"{{"core":{{"launcher_home":"{}"}}}}"#, as_json(&home)),
    );
    let moved = pair("⑤ 钉根 + launcher_home 覆盖", &exe, Some(&pinned));
    // 前提：覆盖键真的把根挪走了（否则这一行与 ④ 同形，什么也没测到）。
    assert_eq!(
        crate::host::env::resolve_for(&exe, &portable_config_path(&exe), Some(&pinned))
            .expect("钉根一定解析得出")
            .launcher_home,
        home,
        "前提：⑤ 的生效启动器目录必须真的在 Y"
    );

    // ② 标准：要真去问 `%APPDATA%`（拿不到就整行跳过，不许假绿）。
    let exe_standard = base.join("exe-standard");
    std::fs::create_dir_all(exe_standard.join(".ULL/config")).expect("建 exe");
    write_bootstrap(&exe_standard, r#"{"core":{"data_mode":"standard"}}"#);
    let standard = pair("② 无钉根 + 标准", &exe_standard, None);

    let mut checked = 0_usize;
    for (label, (host, bridge, by_settings_file)) in [
        ("① 无钉根 + 便携", portable),
        ("② 无钉根 + 标准", standard),
        ("③ 无钉根 + 自定义", custom),
        ("④ 钉根 + 无覆盖", plain),
        ("⑤ 钉根 + launcher_home 覆盖", moved),
    ] {
        let (Some(host), Some(bridge), Some(by_settings_file)) = (host, bridge, by_settings_file)
        else {
            assert_eq!(label, "② 无钉根 + 标准", "只有标准档允许跳过");
            continue;
        };
        assert_eq!(bridge, host, "{label}：桥与 `launcher_config()` 必须同一份");
        assert_eq!(
            by_settings_file, host,
            "{label}：`open()` 那一跳（`settings_file`，`pin` 是入参）也必须答同一份"
        );
        checked += 1;
    }
    assert!(
        checked >= 4,
        "被跳过的情形太多（只真跑了 {checked} 行），这张表不可信"
    );

    std::fs::remove_dir_all(&base).ok();
}
