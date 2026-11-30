//! 状态层的用例（M488）：三条纪律各一条能红的断言 + `Default` 的两条硬限制。
//!
//! 全部打在 [`State`] 这个**纯结构**上（`with_snapshot` 不碰磁盘）；只有最后两条分别守
//! 「`default()` 只读」与「读不到就降级」。

use std::path::PathBuf;

use unlucky_core::platform::data_dir::DataMode;

use super::*;
use crate::pages::settings::general::data::receipt;
use crate::pages::settings::general::data_store::fixture::Fixture;
use crate::pages::settings::general::data_store::Stored;

/// 「文件里存着便携、生效值在 `home`」的起步状态。
fn seeded(home: &str) -> State {
    let root = PathBuf::from(home);
    State::with_snapshot(Snapshot {
        stored: Stored {
            mode: DataMode::Portable,
            root: String::new(),
        },
        effective: Effective {
            mode: DataMode::Portable,
            launcher_home: Some(root.join(".ULL")),
            game_home: Some(root.join(".minecraft")),
        },
        root: Some(unlucky_core::platform::data_dir::ResolvedData {
            mode: DataMode::Portable,
            launcher_home: root.join(".ULL"),
            game_home: root.join(".minecraft"),
            redirected_from: None,
        }),
        pin: None,
    })
}

/// **纪律 1：保存成功清草稿**——之后画出来的必须是**文件里那份**，不是用户刚才敲的那份。
///
/// 变异证明：删掉 [`State::commit_ok`] 里的 `self.draft_mode = None` / `self.draft_root = None`
/// ⇒ 后半段红（外部（AI / CLI）之后改了文件，界面还挂着旧草稿）。
#[test]
fn a_successful_save_clears_the_draft() {
    let mut state = seeded("C:/ull-a");
    state.set_mode(DataMode::Custom);
    state.set_root("C:/ull-b".to_string());
    state.commit_ok(
        Stored {
            mode: DataMode::Custom,
            root: "C:/ull-b".to_string(),
        },
        false,
    );

    let after_save = state.view();
    assert_eq!(after_save.mode, DataMode::Custom);
    assert_eq!(state.root_text(), "C:/ull-b");
    assert!(!after_save.dirty, "刚保存完不该还显示「有未保存的改动」");
    assert!(after_save.saved, "回执要给（那句「下次启动生效」）");

    // 外部改过文件之后：只要草稿真的清了，界面就该跟着文件走。
    state.snapshot.as_mut().expect("已 seed").stored = Stored {
        mode: DataMode::Standard,
        root: String::new(),
    };
    assert_eq!(
        state.mode(),
        DataMode::Standard,
        "草稿没清干净：界面还挂着上一次保存的旧值"
    );
    assert_eq!(state.root_text(), "");
}

/// **纪律 2：下一次编辑清掉旧拒绝原因。**
///
/// 变异证明：删掉 [`State::set_root`]（或 `set_mode`）里的 `self.refusal = None` ⇒ 第二条断言红。
#[test]
fn the_next_edit_clears_the_old_refusal() {
    let mut state = seeded("C:/ull-a");
    state.set_mode(DataMode::Custom);
    state.commit_err(Refusal::RootMissing);
    assert_eq!(state.view().refusal, Some(Refusal::RootMissing));

    state.set_root("C:/ull-b".to_string());
    assert_eq!(
        state.view().refusal,
        None,
        "他已经在改那个值了，红字说的还是上一个值——必须清掉"
    );
}

/// **纪律 3：保存不改「生效值」**——这个窗口里用的还是旧目录，三行只读不许跟着跳。
///
/// 变异证明：让 [`State::commit_ok`] 顺手重算 `effective`（或让 `view` 现算一次）⇒ 本用例红。
#[test]
fn a_save_does_not_pretend_the_folder_switched() {
    let mut state = seeded("C:/ull-a");
    let before = state.view().effective;
    state.set_mode(DataMode::Standard);
    state.commit_ok(
        Stored {
            mode: DataMode::Standard,
            root: String::new(),
        },
        true,
    );
    assert_eq!(
        state.view().effective,
        before,
        "保存只是写文件：本进程的生效目录不变（下次启动才切）"
    );
}

/// 「有未保存的改动」只在**真的会进文件**时亮：`custom` 之外的档位不写根键，敲字不算改动。
///
/// 变异证明：把 `view()` 的 `dirty` 判据退回 `root_text() != stored.root`（不看模式）⇒ 第一段红
/// （便携档敲了半截路径就显示有改动，而保存什么都不会变）。
#[test]
fn the_dirty_flag_only_counts_what_reaches_the_file() {
    let mut state = seeded("C:/ull-a");
    assert!(!state.view().dirty, "刚取完数不该有改动");

    state.set_root("C:/half-typed".to_string());
    assert!(
        !state.view().dirty,
        "便携档不写根键：这一格敲字不该亮「有未保存的改动」"
    );

    state.set_mode(DataMode::Custom);
    assert!(state.view().dirty, "换成 custom 就该能保存了");

    state.commit_ok(
        Stored {
            mode: DataMode::Custom,
            root: "C:/half-typed".to_string(),
        },
        true,
    );
    state.snapshot.as_mut().expect("已 seed").stored = Stored {
        mode: DataMode::Custom,
        root: "C:/other".to_string(),
    };
    assert!(
        !state.view().dirty,
        "草稿清了以后，文件里的另一个值不该被算成「我的改动」"
    );
}

/// 没有真值（连 exe 目录都拿不到）时是「没有设置文件」这一态，**不画半个面板**、也不许落盘。
#[test]
fn a_state_without_a_snapshot_refuses_to_save() {
    let mut state = State {
        snapshot: None,
        draft_mode: None,
        draft_root: None,
        refusal: None,
        saved: false,
        moved: false,
        migrate: Default::default(),
    };
    let view = state.view();
    assert!(!view.storage);
    assert_eq!(view.effective.launcher_home, None);
    assert_eq!(state.mode(), DataMode::Portable, "画出来的档位仍要有个值");
    assert_eq!(state.root_text(), "", "输入框不许显示假路径");
    assert_eq!(state.commit(), Err(Refusal::NoStorage));
    assert_eq!(state.view().refusal, Some(Refusal::NoStorage));
}

/// **`default()` 只读**：它跑在 `Groups::default()` 与 `demo_groups()` 的 `LazyLock` 里，
/// 一次写盘就会在每个测试进程的 `target/…/.ULL` 下留垃圾，一次 panic 会把演示通道带崩。
///
/// 变异证明：在 [`State::fresh`] 里加任何 `set` / `save`（哪怕只写一个键）⇒ 文件出现 / 原文变化 ⇒ 红。
#[test]
fn the_default_only_reads() {
    let exe = crate::pages::settings::general::data_store::exe_dir().expect("测试进程有 exe 目录");
    let config = crate::pages::settings::general::data_store::portable_config(&exe);
    let before = std::fs::read_to_string(&config).ok();

    let state = State::default();

    assert_eq!(
        std::fs::read_to_string(&config).ok(),
        before,
        "State::default() 不许写便携配置：{}",
        config.display()
    );
    // 降级口径：读到了就 storage 为真；读不到也必须是「合法的空态」，不许 panic、不许编路径。
    let view = state.view();
    if view.storage {
        assert!(matches!(
            state.mode(),
            DataMode::Portable | DataMode::Standard | DataMode::Custom
        ));
    } else {
        assert_eq!(view.effective.launcher_home, None);
    }
}

/// **r2 复审 P2-1：`moved` 的判定要真的被走到——原地保存不说谎，真换根才警告。**
///
/// ## 为什么这条必须存在（r2 实测的两次全绿）
///
/// 判定那一行（`moved = old_home.is_some() && next_home != old_home`）原来藏在
/// **不可注入**的 `State::commit()` 里（它自己调 `current_exe()`），于是任何用例都只能写到测试
/// 二进制自己的 `.ULL/config/launcher.json` ⇒ 没人走得到成功臂：
///
/// | 变异 | 后果 | r1 用例 |
/// |---|---|---|
/// | `let moved = true;` | 原地保存也警告「旧目录还在这儿」 | 全绿（谎话） |
/// | `let moved = false;` | 真换根不警告 = r1 的 P2-1 原样复发 | 全绿（漏话） |
///
/// 现在 `State::fresh_at` / `State::commit_at` 收 `(config, exe_dir)`，这条用例在**临时树**上把
/// 成功臂走两遍：
///
/// 1. **同档位再保存** ⇒ `moved == false`、`receipt()` **恰好 1 句**；
/// 2. **真换档**（portable → standard）⇒ `moved == true`、`view().old_home` 仍是保存前的解析结果、
///    `receipt()` **恰好 2 句**且第二句含那条路径。
///
/// 变异证明：把判定改成恒 `true` ⇒ 第 1 段红（1 句变 2 句）；改成恒 `false` ⇒ 第 2 段红（2 句变 1 句）。
#[test]
fn a_real_switch_warns_and_saving_in_place_does_not() {
    let fixture = Fixture::new("moved");
    let config = fixture.config();
    let exe = fixture.exe();
    let catalog = unlucky_i18n::Catalog::of(unlucky_i18n::Lang::En);

    // 起点：便携（文件都不存在），旧根 = exe 旁边那两个目录。
    let mut state = State::fresh_at(&config, &exe);
    let before = state.view().effective.launcher_home.clone();
    assert_eq!(
        before,
        Some(exe.join(".ULL")),
        "起点应当是便携解析出来的那个根"
    );

    // ① 同档位再保存：**什么都没挪**，回执只许说一句「下次启动生效」。
    state
        .commit_at(&config, &exe)
        .expect("便携 → 便携 不该被拒");
    let view = state.view();
    assert!(view.saved, "保存过就要有回执");
    assert!(!view.moved, "原地保存不许说「旧目录还在这儿」——那是谎话");
    let lines = receipt(&catalog, &view);
    assert_eq!(lines.len(), 1, "原地保存只说一句：{lines:?}");
    assert!(lines[0].contains("next launch"), "{lines:?}");

    // ② 真换档：portable → standard，下次启动落到另一个根。
    state.set_mode(DataMode::Standard);
    assert_eq!(
        state.view().effective.launcher_home,
        before,
        "改草稿期间，生效值仍必须是旧根（纪律 3）"
    );
    state
        .commit_at(&config, &exe)
        .expect("便携 → 标准 不该被拒");
    let view = state.view();
    assert!(view.saved);
    assert!(
        view.moved,
        "真换了根就必须警告：下次启动是一个空数据根，实例与配置都还在旧处"
    );
    assert_eq!(
        view.old_home, before,
        "警告里那个路径必须是**旧**根（从保存前的解析结果取），不是新根"
    );
    let lines = receipt(&catalog, &view);
    assert_eq!(lines.len(), 2, "换根要说两句：{lines:?}");
    let old = before.expect("旧根").display().to_string();
    assert!(
        lines[1].contains(&old),
        "第二句要带旧根路径：期望含 {old}，实际 {lines:?}"
    );

    // ③ 反向再确认：standard → portable **不**该警告——本进程一直在用便携根，下次启动仍落在这里，
    //    「旧目录」就是新目录。这一条把「档位变了」与「根真的挪了」分开：
    //    判据写成 `mode != stored.mode` 的人会在这里红（那是最容易犯的偷懒实现）。
    state.set_mode(DataMode::Portable);
    state
        .commit_at(&config, &exe)
        .expect("标准 → 便携 不该被拒");
    let view = state.view();
    assert!(view.saved);
    assert!(
        !view.moved,
        "换成「本进程正在用的那个根」不是挪动：不该警告旧目录还在"
    );
    assert_eq!(receipt(&catalog, &view).len(), 1, "只有一句");
}

/// M490：迁移计划的两个方向。**「从哪」= 构造时冻结的根（本进程在用的那份），「到哪」= 文件里现在
/// 存的那份（下次启动会用的那份）**。
///
/// 这条用例存在的理由：两个方向弄反就是「拿空的新根去盖有数据的旧根」——core 那层护栏
/// （目标非空则拒绝）在「新根是空的、旧根有数据」时根本不会触发（反过来才会）。所以方向必须由用例钉死，
/// 而不是靠读代码。
#[test]
fn the_plan_goes_from_the_running_root_to_the_saved_one() {
    let fx = Fixture::new("migrate-direction");
    let config = fx.config();
    let exe = fx.exe();
    // 本进程在用的根（便携 = `<exe>/.ULL`）：放一份真数据。
    let old_home = exe.join(".ULL");
    let old_layout = unlucky_core::platform::layout::LauncherLayout::new(old_home.clone());
    old_layout.ensure().expect("建四分区");
    std::fs::write(old_layout.launcher_config(), b"{\"a\":1}").expect("写配置");
    std::fs::write(&config, br#"{"core":{"data_mode":"portable"}}"#.as_slice())
        .expect("写便携配置");

    let mut state = State::fresh_at(&config, &exe);
    assert_eq!(
        state.view().effective.launcher_home.as_deref(),
        Some(old_home.as_path()),
        "起步：本进程用便携根"
    );

    // 用户改到自定义根并保存（M488 那条路），于是「下次启动会落到另一个根」。
    state.set_mode(DataMode::Custom);
    state.set_root(fx.custom().display().to_string());
    state.commit_at(&config, &exe).expect("保存自定义根");
    assert!(state.view().moved, "换了根 ⇒ 可以搬");

    state.plan_migration_at(&config, &exe);
    let planned = state.migrate().planned().expect("应当出计划");
    assert_eq!(planned.summary.from, old_home, "「从哪」必须是旧根");
    assert_eq!(
        planned.summary.to,
        fx.custom().join(".ULL"),
        "「到哪」必须是文件里存的那份（下次启动会用的根）"
    );
    assert!(planned.summary.files > 0, "旧根里那两个文件要被数到");
    assert!(!fx.custom().join(".ULL").exists(), "计划阶段不许建目标");
    assert_eq!(
        state.view().effective.launcher_home.as_deref(),
        Some(old_home.as_path()),
        "出计划也不许改生效值（纪律 3）"
    );
}

/// M490：整条成功臂穿过状态层——复制完新根有数据、旧根仍在、收据带数字，且**生效值不动**。
#[test]
fn a_finished_migration_fills_the_new_root_and_keeps_the_old_one() {
    let fx = Fixture::new("migrate-done");
    let config = fx.config();
    let exe = fx.exe();
    let old_home = exe.join(".ULL");
    let old_layout = unlucky_core::platform::layout::LauncherLayout::new(old_home.clone());
    old_layout.ensure().expect("建四分区");
    std::fs::write(old_layout.launcher_config(), b"{\"a\":1}").expect("写配置");
    std::fs::create_dir_all(old_layout.auth_data()).expect("auth");
    std::fs::write(old_layout.auth_data().join("t.json"), b"{}").expect("写凭据");
    std::fs::write(&config, br#"{"core":{"data_mode":"portable"}}"#.as_slice()).expect("写配置");

    let mut state = State::fresh_at(&config, &exe);
    state.set_mode(DataMode::Custom);
    state.set_root(fx.custom().display().to_string());
    state.commit_at(&config, &exe).expect("保存自定义根");
    state.plan_migration_at(&config, &exe);
    state.run_migration();

    let Some(crate::pages::settings::general::data::migrate::state::Outcome::Done(copied)) =
        state.migrate().outcome()
    else {
        panic!("应当完成：{:?}", state.migrate().outcome());
    };
    let new_layout = unlucky_core::platform::layout::LauncherLayout::new(fx.custom().join(".ULL"));
    assert!(new_layout.launcher_config().is_file(), "新根要有配置");
    assert!(
        new_layout.auth_data().join("t.json").is_file(),
        "新根要有凭据"
    );
    assert!(
        old_layout.launcher_config().is_file() && old_layout.auth_data().join("t.json").is_file(),
        "旧根一个文件都不许少（绝不删旧数据）"
    );
    assert!(copied.receipt_path.is_file(), "收据要落盘");
    assert!(copied.pointer_path.is_file(), "redirect.json 要落盘");
    assert_eq!(copied.files, 2, "旧根里就这两个文件");

    // 重启语义：复制完生效值仍是旧根（新根下次启动才生效）。
    assert_eq!(
        state.view().effective.launcher_home.as_deref(),
        Some(old_home.as_path()),
        "复制完不许假装当场切了目录"
    );
}
