//! 存储层的用例（M488 任务书那四条 + 两条默认值边界）。
//!
//! 全部在**临时树**上跑完整条链（真 `SettingStore` → 真文件 → 真 `Resolver`），不碰本机配置。

use std::path::Path;

use unlucky_core::platform::data_dir::DataMode;
use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::store::SettingStore;

use super::fixture::Fixture;
use super::*;

/// ① 三档切换**真的写进了文件**：每一档写完之后，磁盘上那份 `launcher.json` 的内容变了，
/// 而且从磁盘读回来就是刚写的那一档。
///
/// 变异证明：把 [`save_at`] 里的 `store.save()` 换成 `Ok(())`（不落盘）⇒ 第一条「文件原文没变」红；
/// 把 `MODE_KEY` 写成 `"core.data_modes"` ⇒ schema 拒绝 ⇒ 红（不是静默通过）。
#[test]
fn the_three_modes_end_up_in_the_real_file() {
    let fixture = Fixture::new("three-modes");
    assert!(!fixture.config().exists(), "夹具开局不该已经有设置文件");

    let after_standard =
        save_at(&fixture.config(), DataMode::Standard, "").expect("portable → standard");
    let text_standard = fixture.text();
    assert!(
        text_standard.contains("\"standard\""),
        "文件里应当有刚写的档：{text_standard}"
    );
    assert_eq!(after_standard.mode, DataMode::Standard);
    assert_eq!(stored_at(&fixture.config()).mode, DataMode::Standard);

    let after_portable =
        save_at(&fixture.config(), DataMode::Portable, "").expect("standard → portable");
    let text_portable = fixture.text();
    assert_ne!(
        text_standard, text_portable,
        "换一档之后文件原文必须变（否则就是没写盘）"
    );
    assert!(
        text_portable.contains("\"portable\""),
        "文件里应当有刚写的档：{text_portable}"
    );
    assert_eq!(after_portable.mode, DataMode::Portable);

    let root = fixture.custom().display().to_string();
    let after_custom =
        save_at(&fixture.config(), DataMode::Custom, &root).expect("portable → custom");
    assert_eq!(after_custom.mode, DataMode::Custom);
    assert_eq!(
        after_custom.root, root,
        "custom 档要把根目录一起写进去（写回的是绝对路径的规范形态）"
    );
    assert!(
        fixture.text().contains("\"custom\""),
        "文件原文里应当有 custom：{}",
        fixture.text()
    );
}

/// ② `custom` 模式没填根目录 ⇒ **拒绝并且一个字节都不写**。
///
/// 变异证明：把 [`save_at`] 里 `DataMode::Custom => Some(check_root(root)?)` 的校验删掉 ⇒ 本用例红
/// （会走 schema 默认值把空根写进去，或者报 schema 拒绝——两种都不该是「静默成功」）。
#[test]
fn custom_mode_without_a_root_writes_nothing() {
    let fixture = Fixture::new("custom-empty");
    save_at(&fixture.config(), DataMode::Standard, "").expect("先写一档作为基线");
    let before = fixture.text();

    for empty in ["", "   ", "\t"] {
        let error = save_at(&fixture.config(), DataMode::Custom, empty).expect_err("空根必须被拒");
        assert_eq!(error, Refusal::RootEmpty, "空根的原因要说清是「没填」");
    }
    assert_eq!(fixture.text(), before, "被拒之后文件必须**逐字节**不变");
    assert_eq!(
        stored_at(&fixture.config()).mode,
        DataMode::Standard,
        "模式也不许被改（拒绝是整体不落盘，不是「模式写了、根没写」）"
    );
}

/// ③ 非法根（不存在 / 是个文件 / 相对路径）都有**各自**的可见拒绝，且都不落盘。
///
/// 三条**分别**断言：合成一条 `is_err()` 的话，把 `RootNotDir` 也报成 `RootMissing` 不会被抓到，
/// 而界面上的两句话正是照着这两个原因说的（「什么都没有」vs「是个文件」）。
#[test]
fn an_illegal_root_is_refused_with_its_own_reason() {
    let fixture = Fixture::new("illegal-root");
    save_at(&fixture.config(), DataMode::Standard, "").expect("先写一档作为基线");
    let before = fixture.text();

    let missing = fixture.root.join("no-such-folder");
    assert_eq!(
        save_at(
            &fixture.config(),
            DataMode::Custom,
            &missing.display().to_string()
        ),
        Err(Refusal::RootMissing)
    );

    let file = fixture.root.join("a-file.txt");
    std::fs::write(&file, b"x").expect("写夹具文件");
    assert_eq!(
        save_at(
            &fixture.config(),
            DataMode::Custom,
            &file.display().to_string()
        ),
        Err(Refusal::RootNotDir)
    );

    assert_eq!(
        save_at(&fixture.config(), DataMode::Custom, "relative/folder"),
        Err(Refusal::RootRelative)
    );

    assert_eq!(fixture.text(), before, "三次被拒之后文件必须逐字节不变");
}

/// ④ 三行只读是**从文件现读 + 解析链现算**的：把文件里的值换掉，同一份代码算出来的三行就跟着变。
///
/// 变异证明：把 [`read_at`] 里的 `pin`/config 换成「exe 拼 `.ULL`」——第一段（custom）立刻红；
/// 把 [`stored_at`] 的 `MODE_KEY` 读成常量 `Portable`——两段的模式断言都红。
#[test]
fn the_read_only_rows_follow_the_file() {
    let fixture = Fixture::new("read-only-follows");
    let config = fixture.config();
    let exe = fixture.exe();

    // 便携（缺键）：解析链给的是 exe 旁边那两个目录。
    let portable = read_at(&config, &exe, None);
    assert_eq!(portable.stored.mode, DataMode::Portable);
    assert_eq!(portable.effective.mode, DataMode::Portable);
    assert_eq!(
        portable.effective.launcher_home,
        Some(exe.join(unlucky_core::platform::layout::LAUNCHER_HOME_DIR))
    );
    assert_eq!(
        portable.effective.game_home,
        Some(exe.join(unlucky_core::platform::layout::GAME_HOME_DIR))
    );

    // 外部（AI / `ull config set`）把文件改成 custom ⇒ 三行跟着走，本文件的代码一个字没动。
    let root = fixture.custom();
    let mut store = SettingStore::load(&config, launcher_schema());
    store
        .set(MODE_KEY, "custom".to_string().into())
        .and_then(|()| store.set(ROOT_KEY, root.display().to_string().into()))
        .expect("schema 认识这两个键");
    let saved = store.save().expect("外部写盘");
    assert!(saved.wrote(), "外部写盘必须真的落到文件上");

    let custom = read_at(&config, &exe, None);
    assert_eq!(custom.stored.mode, DataMode::Custom, "文件里的档位要读出来");
    assert_eq!(
        custom.effective.mode,
        DataMode::Custom,
        "生效模式要跟着文件走"
    );
    assert_eq!(
        custom.effective.launcher_home,
        Some(root.join(unlucky_core::platform::layout::LAUNCHER_HOME_DIR)),
        "启动器数据目录必须是解析出来的那个（不是拼出来的）"
    );
    assert_eq!(
        custom.effective.game_home,
        Some(root.join(unlucky_core::platform::layout::GAME_HOME_DIR)),
        "游戏目录同理"
    );
}

/// 起点的默认值：**没有**设置文件时按便携算（与 `DataDirRequest::default()` 同一条默认），
/// 不是「猜一个系统目录」。
#[test]
fn a_missing_file_means_portable() {
    let fixture = Fixture::new("default-portable");
    let snapshot = read_at(&fixture.config(), &fixture.exe(), None);
    assert_eq!(snapshot.stored.mode, DataMode::Portable);
    assert_eq!(snapshot.stored.root, "");
    assert_eq!(snapshot.effective.mode, DataMode::Portable);
}

/// 便携配置的落点只有一个出口：`<exe>/.ULL/config/launcher.json`。
///
/// 变异证明：把 [`portable_config`] 里 `config_path` 换成手拼 `exe/config/launcher.json` ⇒ 红。
#[test]
fn the_portable_config_is_the_one_under_the_exe_folder() {
    let exe = Path::new("/tmp/ull-exe");
    let config = portable_config(exe);
    assert!(
        config.ends_with(Path::new(".ULL").join("config").join("launcher.json")),
        "{}",
        config.display()
    );
}

/// **M491 用例①：钉了根（`--data-dir X`）时三行只读就是 X 那个根**——与真启动同一份。
///
/// 「真启动」= `HostEnv::at_data_root(X)`（`backend.rs::host_env_for` 用的就是它）。同一条还钉住
/// 「保存之后根不会挪走」：`next_root(.., Some(X))` 仍是同一个根 ⇒ `moved` 为假、迁移说「没东西可搬」。
///
/// 变异证明：把 [`read_at`] 的 `pin` 透传删掉（三行只读按便携配置算）⇒ 第一段红，报出来的正是用户
/// 投诉的那句话（页面说 `<exe>/.ULL`，真跑的是 X）。
#[test]
fn the_pinned_rows_are_the_real_boot_root() {
    let fixture = Fixture::new("pinned");
    let root = fixture.root.join("pinned-root");
    std::fs::create_dir_all(root.join(".ULL").join("config")).expect("建钉根");
    let boot = unlucky_presenter::host::env::HostEnv::at_data_root(&root);

    let snapshot = read_at(&fixture.config(), &fixture.exe(), Some(&root));
    assert_eq!(
        snapshot.effective.launcher_home.as_deref(),
        Some(boot.data.launcher_home.as_path()),
        "三行只读必须报钉根（这一行的全部价值就是不撒谎）"
    );
    assert_eq!(
        snapshot.effective.game_home.as_deref(),
        Some(boot.data.game_home.as_path())
    );
    assert_eq!(snapshot.effective.mode, DataMode::Portable);
    assert_eq!(snapshot.pin.as_deref(), Some(root.as_path()));
    assert_eq!(
        snapshot.root,
        Some(boot.data),
        "公共口给的就是真启动那一份（不是重新拼出来的）"
    );
    assert_eq!(
        next_root(&fixture.config(), &fixture.exe(), Some(&root)),
        snapshot.root,
        "钉了根 ⇒ 下次启动仍是同一个根（迁移那边据此说「没东西可搬」）"
    );
}

/// **M491 r2 · 复审 P1 的回归用例①：桥落在 custom 根上 ≠ 钉了根。**
///
/// 产品路径走的就是 [`read_process`]（`State::fresh` 调它），pin 由 presenter 的进程级登记给——
/// 没有 `--data-dir` 时它必须是 `None`。
///
/// 变异证明（只改一处）：把 `host::env::record_pin` 的调用搬回 `SettingsBridge::with_path`
/// （= r1 的写法，按「配置路径长得像 `<R>/.ULL/config/launcher.json`」反推）⇒ 第二句断言红：
/// `process_pin()` 变成 `Some(<custom 根>)`。第三、四句接着红（`effective.mode` 会被画成
/// `Portable`——r1 实测的用户可见回归）。
#[test]
fn a_bridge_on_a_custom_root_is_not_a_pin() {
    let fixture = Fixture::new("pin-custom-shape");
    let custom = fixture.root.join("custom-root");
    std::fs::create_dir_all(custom.join(".ULL").join("config")).expect("建 custom 根");
    // 产品里 custom 档的桥打开的正是这一份（`SettingsBridge::open()` 解析出来的落点）。
    let _bridge = unlucky_presenter::settings_bridge::SettingsBridge::with_path(
        unlucky_presenter::backend::config_path(&custom),
    );
    assert_eq!(
        unlucky_presenter::host::env::process_pin(),
        None,
        "没有 --data-dir 就没有钉根：桥的配置路径形状不是判据（r1 复审 P1）"
    );

    let mut store = SettingStore::load(fixture.config(), launcher_schema());
    store
        .set(MODE_KEY, "custom".to_string().into())
        .and_then(|()| store.set(ROOT_KEY, custom.display().to_string().into()))
        .expect("schema 认识这两个键");
    assert!(store.save().expect("写夹具").wrote());

    let snapshot = read_process(&fixture.config(), &fixture.exe());
    assert_eq!(snapshot.pin, None, "快照里的钉根同样必须是空的");
    assert_eq!(
        snapshot.effective.mode,
        DataMode::Custom,
        "chip 是 Custom，生效模式也必须是 Custom（r1 在这一档画的是 Portable）"
    );
    assert_eq!(
        snapshot.effective.launcher_home,
        Some(custom.join(".ULL")),
        "三行只读必须是 custom 根解析出来的那个 `.ULL`"
    );
}

/// **复审 P1 回归用例②：桥落在便携根上（`<exe>/.ULL/config/launcher.json`）同样不是钉根。**
///
/// 这条挡的是「出厂默认（便携）用户被误登记」——r1 实测里它也中招（值恰好相等，所以看不出来，
/// 但 `moved` 已经恒假）。
///
/// 变异证明：同 ①（`record_pin` 搬回 `with_path`）⇒ 第一句红。
#[test]
fn a_bridge_on_the_portable_root_is_not_a_pin_either() {
    let fixture = Fixture::new("pin-portable-shape");
    std::fs::create_dir_all(fixture.exe().join(".ULL").join("config")).expect("建便携配置目录");
    let _bridge = unlucky_presenter::settings_bridge::SettingsBridge::with_path(
        unlucky_presenter::backend::config_path(&fixture.exe()),
    );
    assert_eq!(
        unlucky_presenter::host::env::process_pin(),
        None,
        "便携档的桥不是钉根"
    );

    let snapshot = read_process(&fixture.config(), &fixture.exe());
    assert_eq!(snapshot.pin, None);
    assert_eq!(snapshot.effective.mode, DataMode::Portable);
    assert_eq!(
        snapshot.effective.launcher_home,
        Some(fixture.exe().join(".ULL"))
    );
}

/// **复审 P1 回归用例③：桥 = custom 根、保存到新根 ⇒ `moved` 必须为真。**
///
/// 这条是用户可见后果那一半：r1 里 `snapshot.pin` 被误填成 custom 根 ⇒ `next_root` 恒等于旧根 ⇒
/// `moved` 恒假 ⇒ M490 的「旧目录不会跟过去」那句警告永不出现、迁移计划恒 `SameRoot`。**M490 的迁移
/// 在默认路径上死掉**，这一条就是它的守门。
///
/// 变异证明：把 `record_pin` 搬回 `with_path` ⇒ `State::fresh_at` 拿到的 `pin` 变成 custom 根 ⇒
/// `commit_at` 里 `next_root(.., Some(旧根))` 恒等于旧根 ⇒ 第一句（`moved`）红、第二句（回执两句）
/// 也跟着红。
#[test]
fn saving_a_new_root_after_a_custom_bridge_reports_the_move() {
    let fixture = Fixture::new("moved-product");
    let first = fixture.root.join("first-root");
    let second = fixture.root.join("second-root");
    for root in [&first, &second] {
        std::fs::create_dir_all(root.join(".ULL").join("config")).expect("建根");
    }
    let _bridge = unlucky_presenter::settings_bridge::SettingsBridge::with_path(
        unlucky_presenter::backend::config_path(&first),
    );

    // 起点：文件里是 custom + 第一个根（= 本进程在用的根）。
    let mut store = SettingStore::load(fixture.config(), launcher_schema());
    store
        .set(MODE_KEY, "custom".to_string().into())
        .and_then(|()| store.set(ROOT_KEY, first.display().to_string().into()))
        .expect("schema 认识这两个键");
    assert!(store.save().expect("写夹具").wrote());

    let mut state = crate::pages::settings::general::data_state::State::fresh_at(
        &fixture.config(),
        &fixture.exe(),
    );
    assert_eq!(
        state.view().effective.launcher_home,
        Some(first.join(".ULL")),
        "起点是第一个根"
    );

    // 用户把根改成第二个并保存。
    state.set_root(second.display().to_string());
    state
        .commit_at(&fixture.config(), &fixture.exe())
        .expect("保存不该被拒");
    let view = state.view();
    assert!(view.saved, "保存过就要有回执");
    assert!(
        view.moved,
        "换了数据根之后 moved 必须为真（M490 的「旧目录不会跟过去」那句靠它）"
    );
    let catalog = unlucky_i18n::Catalog::of(unlucky_i18n::Lang::En);
    assert_eq!(
        crate::pages::settings::general::data::receipt(&catalog, &view).len(),
        2,
        "换根之后回执是两句（生效 + 旧目录留在哪）"
    );
}

/// **M491 用例②**：不带 `--data-dir` 时三行 = 文件里那一档的解析结果（标准档这一支；
/// 便携与自定义由 [`the_read_only_rows_follow_the_file`] 守着）。走**产品路径** [`read_process`]。
#[test]
fn the_unpinned_rows_follow_the_file_mode() {
    let fixture = Fixture::new("unpinned-standard");
    std::fs::write(fixture.config(), r#"{"core":{"data_mode":"standard"}}"#).expect("写配置");
    let exe_portable_home = fixture.exe().join(".ULL");
    let snapshot = read_process(&fixture.config(), &fixture.exe());
    match snapshot.root.clone() {
        Some(port) => {
            assert_eq!(
                port,
                unlucky_presenter::host::env::resolve_for(&fixture.exe(), &fixture.config(), None)
                    .expect("同一条解析"),
                "产品路径与 presenter 的解析是同一份"
            );
            assert_eq!(snapshot.effective.mode, DataMode::Standard);
            assert_ne!(
                snapshot.effective.launcher_home.as_deref(),
                Some(exe_portable_home.as_path()),
                "标准档不是 exe 旁边那个 `.ULL`"
            );
        }
        // 没有 APPDATA/HOME 的平台解析不出标准档：照实给 `None`，不猜、不假绿。
        None => assert_eq!(snapshot.effective.launcher_home, None),
    }
}
