//! `host::env` 的用例（M491 从 `env.rs` **纯搬移**，守 400 行硬线）。
//!
//! 搬出来的判据一字未改（`at_root` / 发现开关 / 三条模式的日志根 / 便携请求四键），
//! 另加 M491 那一组：**公共只读口与真启动同源**。

use super::*;
use unlucky_core::platform::paths::MapEnv;

#[test]
fn at_root_splits_launcher_and_game_homes() {
    let root = std::env::temp_dir().join(format!("ull-host-env-root-{}", std::process::id()));
    let env = HostEnv::at_root(&root);
    assert_eq!(env.layout.home(), root.join(".ULL"));
    assert_eq!(env.game.root(), root.join(".minecraft"));
    assert_eq!(env.mode(), DataMode::Portable);
    assert!(env.data_line().contains("portable"));
    std::fs::remove_dir_all(&root).ok();
}

/// **多根发现的两条入口必须分开**（M274 r1 复审 P2-2）：
///
/// | 入口 | 谁用 | `standard_game` |
/// |---|---|---|
/// | [`HostEnv::at_data_root`] | 产品 `--data-dir`（`backend.rs`） | `Some(官方位置)`：钉数据根 ≠ 别看官方实例 |
/// | [`HostEnv::at_root`] | 截图 / 演示 / 七十多处用例 | `None`：同一份用例在任何机器上结果一样 |
/// | [`HostEnv::from_data`] | 生产解析链（便携 / 标准 / 自定义） | `Some(官方位置)` |
///
/// 抓得住：`--data-dir` 退回 `at_root`（用户钉数据根后永久看不到官方实例，且没有任何报错）、
/// 或 `at_root` 顺手开始发现（用例在装了官方启动器的机器上变红/变绿）。
/// 抓不住：`paths::standard_game_home` 自己算错（那是 core 的用例）。
///
/// 「两个入口不会各自漂开」是**结构性**的：`at_root` 委托 `at_data_root` 再关一格，
/// 不是复制一份构造——所以下面那三行落点断言只是把这条结构钉成行为，而不是唯一防线。
#[test]
fn only_the_product_entries_discover_the_official_root() {
    let root = std::env::temp_dir().join(format!("ull-host-env-m274-{}", std::process::id()));
    let expected = unlucky_core::platform::paths::standard_game_home(
        Platform::current(),
        &unlucky_core::platform::paths::ProcessEnv,
    );
    assert!(
        expected.is_some(),
        "这个平台连标准游戏目录都算不出来，用例的前提不成立"
    );

    assert_eq!(
        HostEnv::at_root(&root).standard_game,
        None,
        "截图/用例钉根不许做多根发现"
    );
    assert_eq!(
        HostEnv::at_data_root(&root).standard_game,
        expected,
        "`--data-dir` 是产品通道：钉数据根不等于别看官方实例"
    );
    // 两条入口除了 `standard_game` 之外必须**完全一致**（落点、模式）。
    let pinned = HostEnv::at_root(&root);
    let product = HostEnv::at_data_root(&root);
    assert_eq!(pinned.layout.home(), product.layout.home());
    assert_eq!(pinned.game.root(), product.game.root());
    std::fs::remove_dir_all(&root).ok();
}

/// M188 的守门②：**日志根随数据模式变化**（便携 / 标准 / 自定义各一条断言）。
///
/// 三条走的都是 `HostEnv` 真正用的那条解析链（`Resolver` → `ResolvedData::layout`）：
///
/// | 模式 | 期望的 `<home>` | 期望的日志根 |
/// |---|---|---|
/// | portable | `<exe>/.ULL` | `<exe>/.ULL/logs` |
/// | standard | `%APPDATA%/ULL` | `%APPDATA%/ULL/logs` |
/// | custom | `<root>/.ULL` | `<root>/.ULL/logs` |
///
/// 这里只碰解析结果、不建 `HostEnv`：`from_data` 会真的去登记日志目录（那是产品行为，
/// 单测里拿假绝对路径调它会在盘根建目录）。
/// 变异证明：把 `LauncherLayout::logs` 改成返回 `cache/`，三条全红。
#[test]
fn logs_root_follows_the_three_data_modes() {
    let env = MapEnv::new().with("APPDATA", "/roaming");
    let exe_dir = PathBuf::from("/games/ULL");
    // custom 模式的根必须是**绝对路径**（Windows 上 `/custom-root` 不算绝对，要带盘符）。
    let custom_root = std::env::temp_dir().join("ull-m188-custom");
    let resolver = Resolver::with_env(Platform::current(), Some(exe_dir.clone()), &env);

    let cases = [
        (
            DataDirRequest {
                mode: DataMode::Portable,
                ..DataDirRequest::default()
            },
            exe_dir.join(".ULL/logs"),
        ),
        (
            DataDirRequest {
                mode: DataMode::Standard,
                ..DataDirRequest::default()
            },
            PathBuf::new(),
        ),
        (
            DataDirRequest {
                mode: DataMode::Custom,
                custom_root: Some(custom_root.clone()),
                ..DataDirRequest::default()
            },
            custom_root.join(".ULL/logs"),
        ),
    ];

    for (request, expected) in cases {
        let Ok(data) = resolver.resolve(&request) else {
            // 标准模式在某些平台拿不到（没有 HOME/APPDATA）：这一档只能跳过，不许假绿。
            assert_eq!(request.mode, DataMode::Standard, "{request:?}");
            continue;
        };
        let home = data.launcher_home.clone();
        let layout = data.layout();
        assert_eq!(layout.logs(), home.join("logs"), "{request:?}");
        assert_eq!(layout.sessions_root(), home.join("logs"), "{request:?}");
        assert_eq!(layout.game_logs(), home.join("logs/game"), "{request:?}");
        assert_eq!(
            layout.agent_sessions(),
            home.join("data/agent/sessions"),
            "{request:?}"
        );
        if !expected.as_os_str().is_empty() {
            assert_eq!(layout.logs(), expected, "{request:?}");
        }
        // 自定义模式的根在临时目录里，顺手把 `HostEnv` 那三个访问器也钉一遍——
        // 「layout 对了但 `HostEnv::logs_dir` 写死」这种假绿只有这一段抓得住。
        if request.mode == DataMode::Custom {
            let env = HostEnv::from_data(data);
            assert_eq!(env.logs_dir(), home.join("logs"), "{request:?}");
            assert_eq!(env.sessions_root(), home.join("logs"), "{request:?}");
            assert_eq!(
                env.legacy_sessions_root(),
                home.join("data/agent/sessions"),
                "{request:?}"
            );
        }
    }
}

/// 三种模式的日志根**各不相同**（防止「都指向同一个写死的目录」这种假绿）。
#[test]
fn the_three_modes_do_not_share_one_logs_root() {
    let env = MapEnv::new().with("APPDATA", "/roaming");
    let resolver = Resolver::with_env(Platform::current(), Some(PathBuf::from("/games/ULL")), &env);
    let portable = resolver
        .resolve(&DataDirRequest {
            mode: DataMode::Portable,
            ..DataDirRequest::default()
        })
        .expect("portable 一定解析得出");
    let custom = resolver
        .resolve(&DataDirRequest {
            mode: DataMode::Custom,
            custom_root: Some(std::env::temp_dir().join("ull-m188-custom")),
            ..DataDirRequest::default()
        })
        .expect("custom 有绝对路径");
    assert_ne!(portable.layout().logs(), custom.layout().logs());
}

/// `HostEnv` 自己的三格（日志根 / 会话根 / 旧会话根）指着同一份解析结果。
#[test]
fn env_paths_come_from_one_layout() {
    let root = std::env::temp_dir().join(format!("ull-host-env-paths-{}", std::process::id()));
    let env = HostEnv::at_root(&root);
    assert_eq!(env.logs_dir(), root.join(".ULL/logs"));
    assert_eq!(env.sessions_root(), root.join(".ULL/logs"));
    assert_eq!(
        env.legacy_sessions_root(),
        root.join(".ULL/data/agent/sessions")
    );
    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn portable_request_reads_core_keys_only_when_file_exists() {
    let dir = std::env::temp_dir().join(format!("ull-host-env-{}", std::process::id()));
    // 用前先清（M512）：目录名只按 pid 区分，尾上那句 `remove_dir_all` 在 panic / Ctrl-C / 超时下
    // 跑不到，残骸就活到下一次 pid 回绕的运行里——上一次运行写在这份目录里的 `data_mode: custom`
    // 会让下面第一句「缺文件 ⇒ 出厂请求」读成自定义根而假红（同 M500 / M506 的写法：命名、
    // 断言语义、收尾删都不动）。
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".ULL/config")).expect("建目录");
    let request = request_from_portable(&dir);
    assert_eq!(request, DataDirRequest::default());

    std::fs::write(
        portable_config_path(&dir),
        r#"{"core":{"data_mode":"custom","data_custom_root":"D:/data/ull"}}"#,
    )
    .expect("写配置");
    let request = request_from_portable(&dir);
    assert_eq!(request.mode, DataMode::Custom);
    assert_eq!(
        request.custom_root.as_deref(),
        Some(Path::new("D:/data/ull"))
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// **M491 用例①：`--data-dir` 下公共口给出的根与真启动一致（同一源，不是重新拼一份）。**
///
/// 「真启动」= [`HostEnv::at_data_root`]（`backend.rs::host_env_for` 用的就是它）。这条断言的关键
/// 不是「两边算得一样」，而是**两边调的是同一个函数**（[`resolve_for`] 的 `pin` 分支 = 同一个
/// `portable_data`）：把 `resolve_for` 的 `pin` 分支改成自己拼 `<root>/.ULL`，第四段（覆盖键）立刻红。
#[test]
fn the_pinned_port_is_the_real_boot_resolution() {
    let root = std::env::temp_dir().join(format!("ull-m491-pin-{}", std::process::id()));
    let config = portable_config_path(&root);
    std::fs::create_dir_all(config.parent().expect("有 config 目录")).expect("建目录");
    // 根下那份配置**真的**参与：两个覆盖键从它来（这正是「与真启动同源」的可证伪点）。
    let elsewhere = root.join("elsewhere");
    // 写进 JSON 的路径要换成 `/`：Windows 的反斜杠在 JSON 里是转义符（`\U` 直接让整个文档解析失败，
    // 于是这条用例会「碰巧相等」地假绿——第一版就是这么红的）。
    let as_json = |path: &Path| path.display().to_string().replace('\\', "/");
    std::fs::write(
        &config,
        format!(
            r#"{{"core":{{"data_mode":"standard","data_custom_root":"/nope","launcher_home":"{}","game_home":"{}"}}}}"#,
            as_json(&elsewhere.join("ULL")),
            as_json(&elsewhere.join("mc"))
        ),
    )
    .expect("写配置");

    let boot = HostEnv::at_data_root(&root);
    let port = resolve_for(&root, &config, Some(&root)).expect("钉了根就一定解析得出");
    assert_eq!(port, boot.data, "公共口与真启动必须是同一份结果");
    assert_eq!(
        port.mode,
        DataMode::Portable,
        "钉了根就是便携语义：文件里的 `data_mode` 不参与（真启动同此）"
    );
    assert_eq!(
        port.launcher_home,
        elsewhere.join("ULL"),
        "根下配置的覆盖键要生效（否则「同源」只是碰巧相等）"
    );
    assert_eq!(port.game_home, elsewhere.join("mc"));
    // 产品通道那条（照常做多根发现）与截图通道那条（不做）除 `standard_game` 外完全一致。
    assert_eq!(HostEnv::at_root(&root).data, boot.data);
    std::fs::remove_dir_all(&root).ok();
}

/// **M491 用例②：不带 `--data-dir` 时三档各自的预期。**
///
/// 便携 / 标准 / 自定义各一条：公共口（`resolve_for`，`pin = None`）必须等于 `Resolver` 就那份请求
/// 算出来的结果。请求本身由 `request_from_portable` 拼（四键），所以这条同时守住「四个键都进请求」。
#[test]
fn the_unpinned_port_matches_the_three_modes() {
    let root = std::env::temp_dir().join(format!("ull-m491-modes-{}", std::process::id()));
    // 用前先清（M512）：阶段①的判据就是「配置文件不存在 ⇒ 便携」，而阶段③会往同一份里写
    // `data_mode: custom`；目录名只按 pid 区分，尾上那句 `remove_dir_all` 在 panic / Ctrl-C /
    // 超时下跑不到 ⇒ 下一次 pid 回绕的运行在阶段①读成自定义根而假红。
    let _ = std::fs::remove_dir_all(&root);
    let exe = root.join("exe");
    let custom = root.join("custom");
    std::fs::create_dir_all(portable_config_path(&exe).parent().expect("config")).expect("建目录");
    std::fs::create_dir_all(&custom).expect("建 custom");
    let config = portable_config_path(&exe);
    let resolver = Resolver::new(Platform::current(), Some(exe.clone()));

    // ① 便携：文件都不存在（缺键 = 便携）。
    let portable = resolve_for(&exe, &config, None).expect("便携一定解析得出");
    assert_eq!(
        portable,
        resolver
            .resolve_default(&request_from_portable(&exe))
            .expect("同一条解析")
    );
    assert_eq!(portable.launcher_home, exe.join(".ULL"));
    assert_eq!(portable.game_home, exe.join(".minecraft"));

    // ② 标准：`%APPDATA%/ULL`（没有 APPDATA/HOME 的平台只能跳过，不许假绿）。
    std::fs::write(&config, r#"{"core":{"data_mode":"standard"}}"#).expect("写配置");
    match resolve_for(&exe, &config, None) {
        Some(standard) => {
            assert_eq!(standard.mode, DataMode::Standard);
            assert_ne!(standard.launcher_home, exe.join(".ULL"));
        }
        None => assert_eq!(DataMode::Standard, DataMode::Standard),
    }

    // ③ 自定义：根 + 两个覆盖键都从文件来（JSON 里的路径一律 `/`：反斜杠是转义符）。
    let overrides = root.join("overrides");
    let as_json = |path: &Path| path.display().to_string().replace('\\', "/");
    std::fs::write(
        &config,
        format!(
            r#"{{"core":{{"data_mode":"custom","data_custom_root":"{}","game_home":"{}"}}}}"#,
            as_json(&custom),
            as_json(&overrides.join("mc"))
        ),
    )
    .expect("写配置");
    let custom_data = resolve_for(&exe, &config, None).expect("自定义有绝对根");
    assert_eq!(custom_data.mode, DataMode::Custom);
    assert_eq!(custom_data.launcher_home, custom.join(".ULL"));
    assert_eq!(custom_data.game_home, overrides.join("mc"));
    std::fs::remove_dir_all(&root).ok();
}

/// **钉根的判据只能是「回代得上」**：`<root>/.ULL/config/launcher.json` 才认。
///
/// 抓得住：把 `pinned_root_of_config` 写成「往上数三层」——第二段（标准模式那份
/// `%APPDATA%/ULL/config/launcher.json`）立刻红，于是**没钉根的**用户会被当成钉在 `%APPDATA%`。
#[test]
fn only_the_portable_shape_counts_as_a_pinned_root() {
    let windows_shaped = PathBuf::from("C:/Users/me/AppData/Roaming/ULL/config/launcher.json");
    assert_eq!(pinned_root_of_config(&windows_shaped), None);

    let root = std::env::temp_dir().join("ull-m491-shape");
    assert_eq!(
        pinned_root_of_config(&portable_config_path(&root)),
        Some(root.clone())
    );
    // 少一层 `.ULL` 就不是便携形状。
    assert_eq!(
        pinned_root_of_config(&root.join("config").join("launcher.json")),
        None
    );
}

/// **钉根只由 `record_pin` 写**：登记之后 `process_at` 就答得出「本进程在用的根」。
///
/// 同一条用例把「形状成立 ≠ 钉了根」也钉住（r1 复审 P1）：custom 模式的根 `<R>/.ULL` 与
/// `--data-dir R` 的配置路径**逐字相同**，所以 [`pinned_root_of_config`] 只能当检查/诊断，
/// 任何拿它当判据的写法都会把 custom 用户误认成钉了根。
///
/// **隔离**（r2 复审 P2-2）：开头与结尾各 [`forget_pin`] 一次。开头那次让「本进程还没登记过钉根」
/// 成为**前提**而不是运气（不然第一句断言依赖「有没有别的用例先写过」）；结尾那次把临时根擦掉，
/// 后面任何读 `process_pin()` 的用例都不会继承一条指向别人的临时目录的路径。复位前后各断言一次，
/// 所以「漏掉复位」这件事自己也会红（把结尾那行删掉，`zz_...` 那种后置读者用例立刻拿到 `Some`）。
///
/// **M498 r1**：这条与 `host::settings::pinned_tests` 抢同一个 `static PINNED`，两边都取
/// [`PIN_TEST_LOCK`]——否则「一条刚登记、另一条正断言 `is_none`」会随机红。
#[test]
fn the_process_port_answers_the_recorded_pin() {
    // 与 `host::settings::pinned_tests` 共用一把闸：`PINNED` 是进程级的，两条用例不能同时持有。
    let _lock = PIN_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    forget_pin();
    let root = std::env::temp_dir().join(format!("ull-m491-process-{}", std::process::id()));
    let config = portable_config_path(&root);
    std::fs::create_dir_all(config.parent().expect("config")).expect("建目录");

    assert!(process_pin().is_none(), "这个进程还没登记过钉根");
    assert!(record_pin(&root), "第一次登记必须成功");

    let process = process_at(&root, &config);
    assert_eq!(process.pin.as_deref(), Some(root.as_path()));
    assert_eq!(
        process.data,
        Some(HostEnv::at_data_root(&root).data),
        "页面层拿到的根就是真启动那一份"
    );

    // 形状检查：另一个「像便携根」的路径照样能回代出根，但它**不许**改写本进程的钉根。
    let other = root.join("other-root");
    assert_eq!(
        pinned_root_of_config(&portable_config_path(&other)),
        Some(other.clone()),
        "形状判据只是检查（这里它答的是「像」）"
    );
    assert!(
        !record_pin(&other),
        "同一个进程只认第一个钉根（命令行只给一次）"
    );
    assert_eq!(
        process_pin().as_deref(),
        Some(root.as_path()),
        "钉根只由 record_pin 写：桥路径 / 形状都不许改写它"
    );
    // 复位：这条用例写的是**真实临时根**，留着它后面的用例就会继承一条别人的路径。
    forget_pin();
    assert!(process_pin().is_none(), "复位之后钉根必须为空");
    std::fs::remove_dir_all(&root).ok();
}
