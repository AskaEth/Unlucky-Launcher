//! **M498 的钉根用例族**（M498 r1 复审 P2-1 要求的那一条在这里）。
//!
//! 两条各守一半，缺一条就有一半可以静默坏掉：
//!
//! | 用例 | 走哪条线 | 抓得住 |
//! |---|---|---|
//! | [`a_pinned_run_saves_the_data_root_keys_into_the_file_it_reads`] | **注入式**（`set_at` 直接给 `pin`） | `setting_path` 的落点判据本身（钉根 → `<pin>/.ULL/…`） |
//! | [`the_registered_pin_decides_where_the_product_save_lands`] | **生产线**：`record_pin` + 产品入口 `set` | 「谁提供 pin」那一跳（`set` 里的 `process_pin()`）—— 改坏了它就红 |
//!
//! 为什么必须两条（复审原文的教训）：「测注入的孪生兄弟」是 M491 r1 已经栽过一次的同型失败。
//! 把 `host/settings.rs` 的 `set` 里 `crate::host::env::process_pin().as_deref()` 换成 `None`，
//! 只有第二条会红——第一条照样绿（它自己就把 `pin` 递进去了）。
//!
//! **进程级状态**：`record_pin` 是「一个进程一个数据根」（`static PINNED`），所以第二条用例与
//! `host::env::tests::the_process_port_answers_the_recorded_pin` 共用一个 `PIN_TEST_LOCK`，
//! 并靠一个 `Drop` 守卫在 panic 路径上也把钉根擦掉（否则一条红会把整份 suite 的后续用例带偏）。

use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::store::SettingStore;

use super::*;
use crate::settings_bridge::SettingsBridge;

/// 临时树里的一棵根（`<dir>/.ULL/config` 建好）。
fn root_in(label: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("ull-m498-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".ULL/config")).expect("建目录");
    root
}

/// 读一份 `launcher.json` 里的字符串键（**新开 store**，走磁盘 = 重启语义）。
fn saved(path: &std::path::Path, key: &str) -> Option<String> {
    let store = SettingStore::load(path, launcher_schema());
    store.doc().effective_str(key).map(str::to_owned)
}

/// **M498**：钉根运行（`--data-dir X`）下，设置页保存的数据根键必须落进**这一次运行读的那份**
/// （`X/.ULL/config/launcher.json`），不是 exe 旁边那份。
///
/// 产品那两拍都在这里复现（`crates/app-iced` 的 `App::new`）：
///
/// 1. 命令行给了 `--data-dir X` ⇒ `host::env::record_pin(X)`（唯一来源，`App::new` 里那一行）；
/// 2. 桥对着**同一个** X 打开：`SettingsBridge::with_path(config_path(X))`。
///
/// **修之前必红**：`setting_path` 把四键一律写向 `<exe>/.ULL/config/launcher.json`，而钉根运行
/// **只读** X 那份 ⇒ 用户点完保存得到「已保存」，下次启动（同样的 `--data-dir X`）照旧。
///
/// 变异证明（只改实现侧）：把 `setting_path` 的 `pin.or(exe_dir)` 换回 `exe_dir`（= 老实现）
/// ⇒ 第一条断言红。**这条用例抓不住**「`set` 忘了把 `process_pin()` 递进来」——那一跳由下一条守。
#[test]
fn a_pinned_run_saves_the_data_root_keys_into_the_file_it_reads() {
    let root = root_in("pin");
    let exe = root.join("exe");
    let pinned = root.join("pinned");
    let home = root.join("moved-home");
    for dir in [&exe, &pinned, &home] {
        std::fs::create_dir_all(dir.join(".ULL/config")).expect("建目录");
    }
    // 这一次运行：`HostEnv::at_data_root(X)`（`build_backend` 对 `--data-dir` 的落点）。
    let env = HostEnv::at_data_root(&pinned);
    // 桥：`App::new` 里对着**同一个** X 建（`config_path(root)`）。
    let bridge_path = crate::backend::config_path(&pinned);
    let portable = crate::host::env::portable_config_path(&exe);
    // 两个候选落点，写进用例输出：读的那份（= 桥打开的那份）与修之前实际写的那份。
    println!(
        "[m498] read  = {}\n[m498] pinned= {}\n[m498] exe   = {}",
        bridge_path.display(),
        crate::host::env::portable_config_path(&pinned).display(),
        portable.display()
    );
    assert_eq!(
        env.launcher_config(),
        bridge_path,
        "这一次运行读的就是 X 那份（钉根没有 launcher_home 覆盖时，桥与 host 指向同一个文件）"
    );

    // 页面保存：`set` 的注入版（`pin` 那格 = `process_pin()` 会给的值），另加一个普通键做对照。
    set_at(
        &env,
        Some(&exe),
        Some(&pinned),
        "core.data_mode",
        "standard",
    )
    .expect("写模式");
    let home_text = home.display().to_string();
    set_at(
        &env,
        Some(&exe),
        Some(&pinned),
        "core.launcher_home",
        &home_text,
    )
    .expect("写启动器目录");
    set_at(
        &env,
        Some(&exe),
        Some(&pinned),
        "java.default_memory_mb",
        "4096",
    )
    .expect("写普通键");

    // ①「重启」= 换一个新建的桥读**同一份**文件。
    let reopened = SettingsBridge::with_path(&bridge_path);
    let reopened_path = reopened.path().expect("桥有路径").to_path_buf();
    assert_eq!(
        saved(&reopened_path, "core.data_mode").as_deref(),
        Some("standard"),
        "钉根下保存的模式必须落进这一次运行读的那份（否则「已保存」是假话）"
    );
    assert_eq!(
        saved(&reopened_path, "core.launcher_home").as_deref(),
        Some(home_text.as_str()),
        "启动器目录同理：钉根运行只从这一份取覆盖键"
    );

    // ②下一次钉根启动真的吃到它：`portable_data` 从 `<pin>/.ULL/config/launcher.json` 取覆盖键。
    let next = crate::host::env::resolve_for(&exe, &portable, Some(&pinned)).expect("解析得出来");
    assert_eq!(next.launcher_home, home, "下次启动的根 = 刚保存的那一个");

    // ③exe 旁边那份一个字节都不该有：钉根运行没有人读它，写进去就是「保存了但没用」。
    assert!(
        !portable.is_file(),
        "钉根运行把设置写进了 exe 那份（{}）——本次运行没有任何人读它",
        portable.display()
    );

    std::fs::remove_dir_all(&root).ok();
}

/// **「谁提供 pin」那一跳**（M498 r1 复审 P2-1）：`record_pin` 登记 → 产品入口 `set` 取
/// `process_pin()` → 键落 `<pin>/.ULL/config/launcher.json`。
///
/// 形状照 `App::new`（`crates/app-iced/src/app/state/construct.rs:44-51`）：登记 + 同一条根建桥，
/// 然后**只调产品入口** [`set`]（不是 `set_at`）——它内部自己拿 `process_pin()` 与 `current_exe()`。
///
/// 变异证明（复审实测过的那一处）：把 `set` 里 `crate::host::env::process_pin().as_deref()`
/// 换成 `None` ⇒ 键落到 test binary 旁边那份 ⇒ 第一条断言红（`left: None`），第二条也红。
///
/// 为什么要一条**真走 `set`** 的用例：注入式那条把 `pin` 自己递进去，`set` 那一行改坏了它照样绿
/// ——那正是 M491 r1 栽过的「测注入的孪生兄弟」。
#[test]
fn the_registered_pin_decides_where_the_product_save_lands() {
    /// 无论怎么退出（含 panic）都把进程级钉根擦掉：留着它后面的用例会继承一条临时路径。
    struct PinReset;
    impl Drop for PinReset {
        fn drop(&mut self) {
            crate::host::env::forget_pin();
        }
    }

    let _lock = crate::host::env::PIN_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _reset = PinReset;
    crate::host::env::forget_pin();
    let pinned = root_in("registered");
    assert!(crate::host::env::record_pin(&pinned), "第一次登记必须成功");

    let env = HostEnv::at_data_root(&pinned);
    // 桥：`App::new` 那一拍打开的正是这份（与 `portable_config_path(pinned)` 逐字相同）。
    let bridge_path = crate::backend::config_path(&pinned);
    assert_eq!(bridge_path, crate::host::env::portable_config_path(&pinned));

    // `set` 内部用的 exe 目录（= test binary 旁边那份）。修坏时键会落到那里 ⇒ 前后内容必须一致。
    let exe_config = crate::host::env::exe_dir()
        .as_deref()
        .map(crate::host::env::portable_config_path);
    let exe_before = exe_config
        .as_deref()
        .and_then(|path| std::fs::read_to_string(path).ok());

    set(&env, "core.data_mode", "standard").expect("钉根下保存数据根键");

    let reopened = SettingsBridge::with_path(&bridge_path);
    assert_eq!(
        saved(reopened.path().expect("桥有路径"), "core.data_mode").as_deref(),
        Some("standard"),
        "登记过的钉根必须决定落点：键要进 <pin>/.ULL/config/launcher.json（`set` 忘了把 \
         `process_pin()` 递进来时，这里读到 None）"
    );
    if let Some(path) = &exe_config {
        assert_eq!(
            std::fs::read_to_string(path).ok(),
            exe_before,
            "钉根运行不许动 exe 旁边那份（{}）",
            path.display()
        );
    }

    std::fs::remove_dir_all(&pinned).ok();
}
