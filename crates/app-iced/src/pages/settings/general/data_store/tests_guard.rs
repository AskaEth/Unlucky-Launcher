//! 文件层面 / 环境层面的守卫（M488 复审 P2-2 / P2-5 / P2-6）。
//!
//! 与 `tests.rs`（任务书 ①②③④ 那四条真文件用例）分开，是因为那个文件加完这三条就 436 行
//! （400 行硬线）。这三条守的不是「功能对不对」，而是**两条门禁级的事实**：
//!
//! | 用例 | 守什么 |
//! |---|---|
//! | [`the_request_carries_the_two_override_keys`] | 两行只读不许撒谎（覆盖键也是解析输入） |
//! | [`a_broken_config_degrades_instead_of_panicking`] | `State::default()` 那条 I/O 不许 panic、不许写 |
//! | [`a_read_only_file_is_refused_with_a_catalogue_sentence`] | 真实写盘失败走**目录句子**，英文界面零 CJK |
//!
//! 「为什么这些是门禁级」按顺序：第一条是 M488 复审 P2-2（页面价值就是不撒谎）；第二条是塔台的
//! `Default` 裁决（它在 `LazyLock` 里跑，一次 panic 带崩演示与出图通道）；第三条是 M484~M486 三连
//! 在清的那类回归（core 的 `Display` 是中文）。

use super::fixture::Fixture;
use super::*;

/// **P2 复审 2：解析请求必须带四个键**，否则用户设了覆盖值时两行只读会说错话。
///
/// `Resolver` 里 `launcher_home` / `game_home` 是**真覆盖键**（`data_dir.rs:196-200`），所以
/// 「模式根下的 `.ULL`」只是没设覆盖时的默认。这条用例把两个覆盖键写进文件，断言两行用的是它们。
///
/// 变异证明：把 [`read_at`] 里传给 `resolve_for` 的 pin/config 换成「exe 拼 `.ULL`」⇒ 第二、三条红。
#[test]
fn the_request_carries_the_two_override_keys() {
    let fixture = Fixture::new("override-keys");
    let config = fixture.config();
    let exe = fixture.exe();
    let launcher_home = fixture.root.join("elsewhere").join("ULL");
    let game_home = fixture.root.join("elsewhere").join("mc");

    let mut store = SettingStore::load(&config, launcher_schema());
    // 两个覆盖键的键名写死在这里：页面层不再持有它们（M491 把四键的读法收进 presenter），
    // 而 schema 认不认这三个键正是这条用例要证的事实之一。
    store
        .set(MODE_KEY, "standard".to_string().into())
        .and_then(|()| {
            store.set(
                "core.launcher_home",
                launcher_home.display().to_string().into(),
            )
        })
        .and_then(|()| store.set("core.game_home", game_home.display().to_string().into()))
        .expect("schema 认识这三个键");
    assert!(store.save().expect("写夹具").wrote());

    // 请求本身由 presenter 拼（`request_from_config`），这里只验**结果**里的两个覆盖键：
    // 它们从文件来、且进了解析（页面那行的全部价值就是不撒谎）。
    let port =
        unlucky_presenter::host::env::resolve_for(&exe, &config, None).expect("标准模式解析得出");
    assert_eq!(port.launcher_home, launcher_home, "覆盖键要进解析结果");
    assert_eq!(port.game_home, game_home, "游戏目录同理");

    let snapshot = read_at(&config, &exe, None);
    assert_eq!(snapshot.effective.mode, DataMode::Standard);
    assert_eq!(
        snapshot.effective.launcher_home.as_deref(),
        Some(launcher_home.as_path()),
        "启动器数据目录必须用覆盖值（页面那行的全部价值就是不撒谎）"
    );
    assert_eq!(
        snapshot.effective.game_home.as_deref(),
        Some(game_home.as_path()),
        "游戏目录同理"
    );
}

/// **P2 复审 5：解析失败要降级、不许 panic，也不许写盘。**
///
/// 两种「解析失败」一起测：
/// 1. **文件坏了**（不是 JSON）：`SettingStore` 记一条 problem、读不到值 ⇒ 退回出厂默认（便携）；
/// 2. **文件说得通但解析不出来**（custom 档 + 相对根）：presenter 的 `resolve_for` 返回 `None` ⇒
///    [`read_at`] 的两个路径给 `None`，页面显示「数据根没解析出来」。
///
/// 这条用例存在的原因：`State::default()` 跑在 `Groups::default()` 与 `demo_groups()` 的
/// `LazyLock` 里，一次 panic 会把整个演示 / 出图通道带崩。
///
/// 变异证明：把 presenter `resolve_for` 的 `Err(..)` 改成 `.unwrap()` ⇒ 第 2 段 panic ⇒ 红
/// （降级那一格的落点在 presenter，页面侧只管 `None` → 两个 `None`）。
#[test]
fn a_broken_config_degrades_instead_of_panicking() {
    let fixture = Fixture::new("degrade");
    let config = fixture.config();
    let exe = fixture.exe();

    // 1) 坏 JSON：不 panic，退回便携默认，文件一个字节都没被改。
    std::fs::write(&config, b"{ this is not json").expect("写坏文件");
    let broken = std::fs::read(&config).expect("读回");
    let snapshot = read_at(&config, &exe, None);
    assert_eq!(
        snapshot.stored.mode,
        DataMode::Portable,
        "坏文件 ⇒ 出厂默认"
    );
    assert_eq!(snapshot.effective.mode, DataMode::Portable);
    assert_eq!(
        std::fs::read(&config).expect("再读一次"),
        broken,
        "读一份坏配置**不许**顺手写回去"
    );

    // 2) custom + 相对根：Resolver 拒，两行给 None（页面显示「没解析出来」），仍旧不 panic。
    // 直接写文件而不是走 `save_at`：那条路会先过 `check_root` 把相对路径拦住，这里要造的是
    // **文件里已经是坏值**的现场（AI / 手改留下的）。
    std::fs::write(
        &config,
        br#"{"core":{"data_mode":"custom","data_custom_root":"relative/folder"}}"#,
    )
    .expect("写自定义根");

    let degraded = read_at(&config, &exe, None);
    assert_eq!(
        degraded.stored.mode,
        DataMode::Custom,
        "文件里那一档仍要读出来"
    );
    assert_eq!(
        degraded.stored.root, "relative/folder",
        "存着的原文照读（页面要能把它画回输入框）"
    );
    assert_eq!(
        degraded.effective.launcher_home, None,
        "解析不出来就给 None，界面照实说「数据根没解析出来」"
    );
    assert_eq!(degraded.effective.game_home, None);
}

/// **P2 复审 6：真实的「文件只读 / 不可写」必须走共用句子，英文界面不许冒中文。**
///
/// 两档都测，因为它们是两条不同的路：
///
/// | 现场 | 谁先拒 | 期望 |
/// |---|---|---|
/// | `$schema` 是**更新版本**（只读判档） | `store.access()` | `Refusal::Skip(ReadOnly)` ⇒ `SettingsJavaSkipReadOnly` |
/// | 可读文件 + 保存前的**备份目标被目录占住**（真实 `rename` 失败） | `store.save()` | `Refusal::Setting(码)` ⇒ 目录按语言现求 |
///
/// 关键判据是**英文侧零 CJK**：M488 第一版把 `SettingError` 的 `Display`（中文）直接塞进
/// `Refusal::Schema`，英文界面上会冒出 `未保存：文件只读，拒绝保存: …`——正是 M484~M486 清的那种回归。
///
/// ## 为什么第二档不再给文件加只读位（M596：Linux / root 下造不出失败）
///
/// 「`attrib +R` 之后 `rename` 覆盖不了」是 **Windows 语义**。Unix 上文件只读位**挡不住 `rename`**
/// （原子写是同目录 tmp → rename，挡不挡看的是**目录**写位），而 root 连目录写位也绕过——WSL 实测：
/// 上一版这条用例在 root 下**写入成功**（`Stored { mode: Standard, .. }`），于是 `expect_err` 红。
///
/// 平台无关、且 root 也绕不过的造法与本仓库既有的一条（`crates/core/src/setting/store.rs` 的
/// `tests_denied_write`）同源：**让 `rename` 的目标是一个目录**。这条路径要走到 `store.save()`，
/// 需要文件先读得进来，所以借「保存前备份」这一步：
///
/// 1. 配置写成**坏 JSON** ⇒ `reload_inner` 保持可写档、置 `backup_on_next_save`；
/// 2. `save()` 先 `backup_existing()`：`next_backup_path` 从 `path.1` 扫到 `path.999`，把这一段
///    **全占成目录**，它就回落到 `path.1`（目录）；
/// 3. `rename(文件 → 目录)` 必败：Unix 落 `IsADirectory`、Windows 落 `PermissionDenied`。这**不是
///    权限检查**，root 也绕不过。
///
/// 断言**不**放宽：拒绝仍必须是带稳定码的 `Refusal::Setting`，且码落在 `Io` 一族「写不进去」的
/// 两支之一（kind → 码的逐档对应由 core 的 `IO_CODES` 表钉着）。
///
/// 变异证明：把 [`save_at`] 里的访问检查删掉 ⇒ 第 1 段变成 `Refusal::Setting(ReadOnly)` ⇒ 第一条红；
/// 把 `Refusal::Setting` 的分支换回 `format!("{error}")` ⇒ 第 2 段的中文断言红。
#[test]
fn a_read_only_file_is_refused_with_a_catalogue_sentence() {
    let fixture = Fixture::new("read-only");
    let config = fixture.config();

    // ① 更新版本的 `$schema`：core 判成只读（`ReadOnlyPreserveSchema`）。
    std::fs::write(
        &config,
        // M737 把当前版本推到 1.12.0：这里要的是**比当前更新**的一份，所以写 1.13.0。
        br#"{"$schema":"https://schemas.unlucky-launcher.dev/ull/launcher/1.13.0"}"#,
    )
    .expect("写只读夹具");
    assert_eq!(
        save_at(&config, DataMode::Standard, ""),
        Err(Refusal::Skip(
            unlucky_core::setting::store::SkipReason::ReadOnly
        )),
        "更新版本写的文件：写之前就该按「只读」拒，别等 set 报 core 的中文错误"
    );

    // ② 真实写盘失败：坏 JSON ⇒ `save()` 先备份；`.1`..`.999` 全占成目录 ⇒ 回落到 `.1`（目录），
    //    `rename(文件 → 目录)` 必败（Unix `IsADirectory` / Windows `PermissionDenied`；root 也绕不过）。
    let write_target = fixture
        .root
        .join("plain")
        .join("config")
        .join("launcher.json");
    let parent = write_target.parent().expect("有父目录");
    std::fs::create_dir_all(parent).expect("建目录");
    std::fs::write(&write_target, b"{ this is not json").expect("写坏文件");
    let name = write_target
        .file_name()
        .expect("有文件名")
        .to_string_lossy()
        .into_owned();
    for index in 1..=999 {
        std::fs::create_dir(parent.join(format!("{name}.{index}"))).expect("占位备份名");
    }

    let refused = save_at(&write_target, DataMode::Standard, "").expect_err("真实写盘失败必须被拒");

    match &refused {
        Refusal::Setting(failure) => {
            let code = failure_code(failure);
            assert!(
                code.contains("permission_denied") || code.contains("is_a_directory"),
                "真实写盘失败的码应当是 `Io` 一族「rename 目标是个目录」那一支，实际 {code}"
            );
        }
        other => panic!("这条路的拒绝原因应当是 `Setting`（带码），实际 {other:?}"),
    }

    // 回执走目录句子，英文侧零 CJK（中文那句只会出现在中文界面上）。
    let catalog = unlucky_i18n::Catalog::of(unlucky_i18n::Lang::En);
    let state = crate::pages::settings::general::data_state::State::with_snapshot(read_at(
        &fixture.config(),
        &fixture.exe(),
        None,
    ));
    let mut view = state.view();
    view.refusal = Some(refused);
    let lines = crate::pages::settings::general::data::receipt(&catalog, &view);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        !lines[0].chars().any(is_cjk),
        "英文界面上出现了中文：{}",
        lines[0]
    );
}

/// `SettingFailure` 的稳定码（用例只需要「是哪一支」，不需要原文）。
fn failure_code(failure: &crate::pages::settings::ai::keys::SettingFailure) -> String {
    format!("{failure:?}")
}

/// **M491 用例③（守门）：页面层不许再自己拼一份数据根解析。**
///
/// ## r2 复审 P2-1 补掉的两处洞（都写成了下面那两条「已知绕过」样例）
///
/// | 旧写法 | 后果（复审实测） |
/// |---|---|
/// | `source.split("#[cfg(test)]").next()` | 第一个 `#[cfg(test)]` 之后**整份文件**进盲区——`check_root`/`save_at`/`commit_at` 全在里面 |
/// | needle 只有 `.join(".ULL")` | `format!(".{}", "ULL")` 一个都不命中 ⇒ EXIT=0，绿 |
///
/// 现在的口径：**逐行只跳过属性行 `#[…]`**（测试模块声明就在那几行里），其余全文扫；needle 换成
/// 「拼 `.ULL` / `.minecraft` 必然要写到的那些字面」——两个字符串字面本身，加 core 的目录常量与
/// 两个解析类型名。
///
/// **抓得住**：任何形式的第二份解析（字面拼接、`Resolver`、`DataDirRequest`、core 的目录常量）——
/// `KNOWN_BYPASSES` 把 r1 复审实测能绕过旧判据的两种写法当样例跑一遍，样例要是抓不住这条自己就红。
/// **抓不住**（诚实登记）：①把路径拆成字符运算（`['.','U','L','L']`）；②从别处 `use` 一个现成的
/// 解析函数进来；③presenter 内部又长出一份解析（那是 `crates/presenter/src/host/env/tests.rs` 的活）。
#[test]
fn the_page_layer_does_not_parse_the_data_root_again() {
    for (name, source) in SUBJECTS {
        if let Some(needle) = forbidden_needle(source) {
            panic!("{name} 里又出现第二份数据根解析了（数据根只许问 presenter）：{needle}");
        }
        assert!(
            source.contains("data_store::") || source.contains("unlucky_presenter"),
            "{name} 该从 presenter 的公共口拿根（经 `data_store` 转发），一个字都没提到它"
        );
    }
    for sample in KNOWN_BYPASSES {
        assert!(
            forbidden_needle(sample).is_some(),
            "这条判据抓不住一种已知的绕过写法了（复审 r1 实测过它）：{sample}"
        );
    }
}

/// 被扫的三份文件（页面层碰数据根的全部代码）。
const SUBJECTS: [(&str, &str); 3] = [
    ("data_store.rs", include_str!("../data_store.rs")),
    ("data_state.rs", include_str!("../data_state.rs")),
    (
        "data_state/migrate.rs",
        include_str!("../data_state/migrate.rs"),
    ),
];

/// 「自己拼数据根」必然要出现的字面（含**字符串字面本身**，所以 `format!` 拼也躲不过）。
///
/// 两个目录名用「结尾引号」那一半当 needle（`ULL"` / `minecraft"`）：这样 `"ULL"`、`".ULL"`、
/// `"minecraft"`、`".minecraft"` 四种写法全命中（r2 复审 P2-1 实测：只写 `.join(".ULL")` 时
/// `format!(".{}", "ULL")` 一个都不命中）。
const FORBIDDEN: [&str; 7] = [
    "Resolver",
    "DataDirRequest",
    "request_from_portable",
    "LAUNCHER_HOME_DIR",
    "GAME_HOME_DIR",
    "ULL\"",
    "minecraft\"",
];

/// 复审 r1 实测**能绕过旧判据**的写法：新判据必须逐条抓住（抓不住就是这条用例自己红）。
const KNOWN_BYPASSES: [&str; 3] = [
    r#"let _m = format!(".{}", "ULL");"#,
    r#"let _m = config.parent().unwrap_or(config).join(".ULL");"#,
    r#"let _m = unlucky_core::platform::data_dir::Resolver::new(p, None);"#,
];

/// 扫一份源码，返回它命中的第一个禁用字面（`None` = 干净）。
fn forbidden_needle(source: &str) -> Option<&'static str> {
    let code = source
        .lines()
        // 注释不算代码：`//!` / `///` / `//` 之后一律切掉。
        .map(|line| line.split("//").next().unwrap_or_default())
        // 只跳过**属性行**（测试模块声明 `#[cfg(test)]` / `#[path = …]` 就在这几行）。
        // r2 复审 P2-1：早先是「从第一个 `#[cfg(test)]` 起整份不扫」，那是半个盲区。
        .filter(|line| !line.trim_start().starts_with("#["))
        .collect::<Vec<_>>()
        .join("\n");
    FORBIDDEN
        .iter()
        .find(|needle| code.contains(*needle))
        .copied()
}

/// CJK 判据（与 `crate::bridge::is_cjk` 同一口径的测试副本）。
fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}
