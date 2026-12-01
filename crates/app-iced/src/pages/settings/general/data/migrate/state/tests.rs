//! 迁移状态机的用例（M490）：四条任务书用例各一条 + 五条护栏。
//!
//! 全部在临时树里跑（不碰本机任何真实数据目录），且都用**真文件**判据（数盘上的字节，不看我们再
//! 解析一遍的结论）。

use std::path::PathBuf;

use unlucky_core::platform::layout::LauncherLayout;

use super::{Blocked, Migrate, Outcome};

#[path = "tests/fixture.rs"]
mod fixture;

use fixture::{real_counts, resolved, seed, snapshot, Temp};

/// **用例①：计划阶段不写任何字节**，并且摘要里的数字等于真实文件数。
#[test]
fn planning_writes_nothing() {
    let temp = Temp::new("plan");
    let old = temp.child("old/.ULL");
    let new = temp.child("new/.ULL");
    seed(&old);
    let before = snapshot(&old);

    let mut migrate = Migrate::default();
    migrate.plan_at(Some(resolved(&old)), Some(resolved(&new)));

    let planned = migrate.planned().expect("应当出计划");
    assert!(migrate.outcome().is_none(), "出计划不是结局");
    assert!(migrate.blocked().is_none());
    let (files, bytes) = real_counts(&old);
    assert_eq!(
        (planned.summary.files, planned.summary.bytes),
        (files, bytes),
        "摘要数字要等于盘上的真实文件数与字节数"
    );
    assert_eq!(planned.summary.from, old);
    assert_eq!(planned.summary.to, new);
    assert_eq!(
        before,
        snapshot(&old),
        "计划阶段不许改旧根（一个字节都不许写）"
    );
    assert!(!new.exists(), "计划阶段不许建目标目录");
}

/// **用例②：成功后新根有数据、旧根仍在**（原件一个不删）。
#[test]
fn confirming_copies_the_files_and_keeps_the_old_root() {
    let temp = Temp::new("done");
    let old = temp.child("old/.ULL");
    let new = temp.child("new/.ULL");
    seed(&old);
    let before = snapshot(&old);

    let mut migrate = Migrate::default();
    migrate.plan_at(Some(resolved(&old)), Some(resolved(&new)));
    migrate.run_now();

    let Some(Outcome::Done(copied)) = migrate.outcome() else {
        panic!("应当完成：{:?}", migrate.outcome());
    };
    // 新根有数据
    let moved = LauncherLayout::new(new.clone());
    assert!(moved.launcher_config().is_file());
    assert!(moved.auth_data().join("t.json").is_file());
    assert!(moved.logs().join("launcher.log").is_file());
    // 旧根仍在，且逐条字节相同
    for (path, content) in &before {
        assert_eq!(
            std::fs::read(path).ok().as_ref(),
            Some(content),
            "旧根里的 {} 被动了",
            path.display()
        );
    }
    // 两个记录文件都落了盘
    assert!(copied.receipt_path.is_file(), "收据要落盘");
    assert!(copied.pointer_path.is_file(), "redirect.json 要落盘");
    // 执行过的计划作废（不能重复点）
    assert!(migrate.planned().is_none(), "执行完计划要清掉");
}

/// r1 复审第二条（把复制挪下 UI 线程）：`begin` → 后台 → `finish` 三个阶段各自的状态。
///
/// 产品路径就是这么跑的（`MigrateRun` 把 `Planned` move 进 `Task::perform` 的闭包），所以这里
/// 断言的是「界面在复制期间画什么」：`busy()` 有值、`planned()` 空了（不能重复点）、按钮消失。
#[test]
fn the_running_stage_hides_the_buttons_until_the_result_comes_back() {
    let temp = Temp::new("running");
    let old = temp.child("old/.ULL");
    let new = temp.child("new/.ULL");
    seed(&old);

    let mut migrate = Migrate::default();
    migrate.plan_at(Some(resolved(&old)), Some(resolved(&new)));
    let planned = migrate.begin().expect("计划要能拿去后台");
    assert!(migrate.busy().is_some(), "复制期间要画「复制中…」");
    assert!(
        migrate.planned().is_none(),
        "计划已被取走 ⇒ 不会再摆一次按钮"
    );
    assert!(migrate.outcome().is_none(), "还没有结局");

    migrate.finish(Migrate::outcome_of(
        unlucky_core::platform::dir_migration::copy::execute(
            &planned.from,
            &planned.to,
            &unlucky_core::platform::dir_migration::DirMigrationOptions::default(),
            5,
        ),
        &planned,
    ));
    assert!(migrate.busy().is_none(), "结果回来就不再是「复制中」");
    assert!(matches!(migrate.outcome(), Some(Outcome::Done(_))));
}

/// r1 第三条 + r2 P2-1：收据里的游戏目录**两个都要有，而且各归各的侧**。
///
/// 判据是逐字相等（不是「contains 一下 `.minecraft`」）：`old_game_home` 必须**逐字等于**
/// `Planned.from.game_home`（= 旧根 `.minecraft`，存档真的在那），`new_game_home` 必须逐字等于
/// `Planned.to.game_home`。把 `from` 换成 `to`（r2 报的那一版）⇒ 本用例当场红。
#[test]
fn the_receipt_separates_the_old_and_new_game_folders() {
    let temp = Temp::new("game-home");
    let old = temp.child("old/.ULL");
    let new = temp.child("new/.ULL");
    seed(&old);
    let from = resolved(&old);
    let to = resolved(&new);
    assert_eq!(
        from.game_home,
        old.join(".minecraft"),
        "前提：Custom 模式下旧根的游戏目录是 `<旧根>/.minecraft`"
    );
    let mut migrate = Migrate::default();
    migrate.plan_at(Some(from.clone()), Some(to.clone()));
    let planned = migrate.begin().expect("计划");
    migrate.finish(Migrate::outcome_of(
        unlucky_core::platform::dir_migration::copy::execute(
            &planned.from,
            &planned.to,
            &unlucky_core::platform::dir_migration::DirMigrationOptions::default(),
            6,
        ),
        &planned,
    ));
    let Some(Outcome::Done(copied)) = migrate.outcome() else {
        panic!("应当完成：{:?}", migrate.outcome());
    };
    assert_eq!(
        copied.old_game_home, from.game_home,
        "存档仍在哪 = **旧**根的游戏目录（逐字）"
    );
    assert_eq!(
        copied.new_game_home, to.game_home,
        "新根那个游戏目录是另一格（逐字）"
    );
    assert_ne!(
        copied.old_game_home, copied.new_game_home,
        "默认（没人设 core.game_home）两侧本来就不同"
    );
    assert!(
        !copied.new_game_home.exists() && !copied.old_game_home.exists(),
        "这一轮两边都没建/没搬游戏目录"
    );
}

/// **用例④：收据里的数字与真实文件数对得上**（同一份旧根、三个独立口径）。
#[test]
fn the_receipt_numbers_match_the_real_files() {
    let temp = Temp::new("numbers");
    let old = temp.child("old/.ULL");
    let new = temp.child("new/.ULL");
    seed(&old);

    let mut migrate = Migrate::default();
    migrate.plan_at(Some(resolved(&old)), Some(resolved(&new)));
    let planned = migrate.planned().expect("计划").summary.clone();
    migrate.run_now();
    let Some(Outcome::Done(copied)) = migrate.outcome() else {
        panic!("应当完成");
    };

    let (old_files, old_bytes) = real_counts(&old);
    // 旧根 = 原件 + redirect.json 一个指针
    assert_eq!(copied.files, old_files - 1, "复制数 = 旧根文件数减去指针");
    assert_eq!(
        planned.files,
        old_files - 1,
        "计划数 = 计划那一刻旧根的文件数（那时还没有指针）"
    );
    assert_eq!(copied.bytes, planned.bytes, "计划与收据的字节数必须一致");
    let (new_files, _) = real_counts(&new);
    // 新根 = 复制过来的文件 + 收据一个文件
    assert_eq!(new_files, copied.files + 1, "新根文件数 = 复制数 + 收据");
    assert!(old_bytes > 0);
}

/// **用例③：失败（人为造不可写的目标）⇒ 回滚，新根不半残、旧根不动**。
///
/// 造法：目标根本身是一个普通文件（`plan` 的非空检查只判「目录且非空」，所以计划能出），
/// 到执行时第一个分区就建不出来 ⇒ 走回滚分支。
#[test]
fn a_failure_rolls_back_and_leaves_both_folders_alone() {
    let temp = Temp::new("rollback");
    let old = temp.child("old/.ULL");
    seed(&old);
    let before = snapshot(&old);
    let new = temp.child("new/.ULL");
    std::fs::create_dir_all(temp.child("new")).expect("建 new 父目录");
    std::fs::write(&new, b"not a directory").expect("目标根占成文件");

    let mut migrate = Migrate::default();
    migrate.plan_at(Some(resolved(&old)), Some(resolved(&new)));
    assert!(migrate.planned().is_some(), "计划能出（目标不是非空目录）");
    migrate.run_now();

    let Some(Outcome::RolledBack { to, files, bytes }) = migrate.outcome() else {
        panic!("应当回滚：{:?}", migrate.outcome());
    };
    assert_eq!(to, &new);
    assert_eq!((*files, *bytes), (0, 0), "第一个分区就没搬成");
    assert_eq!(before, snapshot(&old), "失败后旧根必须一字未动");
    assert_eq!(
        std::fs::read(&new).expect("目标文件还在"),
        b"not a directory",
        "回滚不许删用户的东西"
    );
    assert!(
        !LauncherLayout::new(old.clone()).redirect_path().exists(),
        "失败不该留指针"
    );
}

/// 计划过了、执行前目标被别人写脏 ⇒ 执行当场复核并拒绝（**一个字节都不搬**）。
///
/// 这一条守的是「执行前重新出一次计划」那个取舍：拿旧计划直接执行会绕过「目标非空则拒绝」。
#[test]
fn a_target_dirtied_after_planning_is_refused_at_confirm_time() {
    let temp = Temp::new("recheck");
    let old = temp.child("old/.ULL");
    let new = temp.child("new/.ULL");
    seed(&old);
    let before = snapshot(&old);

    let mut migrate = Migrate::default();
    migrate.plan_at(Some(resolved(&old)), Some(resolved(&new)));
    assert!(migrate.planned().is_some());
    std::fs::create_dir_all(&new).expect("建目标");
    std::fs::write(new.join("someone-else"), b"x").expect("别人放进去的文件");

    migrate.run_now();
    assert!(
        matches!(migrate.outcome(), Some(Outcome::Refused { .. })),
        "应当拒绝：{:?}",
        migrate.outcome()
    );
    assert_eq!(before, snapshot(&old), "被拒时旧根一字未动");
    assert!(!new.join("config").exists(), "一个分区都不许建");
    assert_eq!(
        std::fs::read(new.join("someone-else")).expect("别人的文件还在"),
        b"x"
    );
}

/// 旧根与新根是同一组目录 ⇒ 没东西可搬（四个字：还没改过）。
#[test]
fn the_same_root_is_blocked() {
    let temp = Temp::new("same");
    let old = temp.child("old/.ULL");
    seed(&old);
    let mut migrate = Migrate::default();
    migrate.plan_at(Some(resolved(&old)), Some(resolved(&old)));
    assert_eq!(migrate.blocked(), Some(Blocked::SameRoot));
    assert!(migrate.planned().is_none());
    assert!(migrate.outcome().is_none());
}

/// 任一数据根解析不出来 ⇒ 不给按钮空转的机会（说「解析不出来」而不是「路径非法」）。
#[test]
fn an_unresolved_root_is_blocked() {
    let temp = Temp::new("unresolved");
    let old = temp.child("old/.ULL");
    seed(&old);
    let mut migrate = Migrate::default();
    migrate.plan_at(None, Some(resolved(&old)));
    assert_eq!(migrate.blocked(), Some(Blocked::Unresolved));
    migrate.plan_at(Some(resolved(&old)), None);
    assert_eq!(migrate.blocked(), Some(Blocked::Unresolved));
}

/// 出计划被 core 拒（目标非空）⇒ [`Blocked::Refused`]，且旧根不动。
#[test]
fn a_dirty_target_blocks_the_plan() {
    let temp = Temp::new("dirty");
    let old = temp.child("old/.ULL");
    let new = temp.child("new/.ULL");
    seed(&old);
    std::fs::create_dir_all(&new).expect("建目标");
    std::fs::write(new.join("something"), b"x").expect("占位");

    let mut migrate = Migrate::default();
    migrate.plan_at(Some(resolved(&old)), Some(resolved(&new)));
    assert_eq!(migrate.blocked(), Some(Blocked::Refused));
    assert!(migrate.planned().is_none());
}

/// 改草稿 / 保存成功之后，计划与收据都要清掉（它们说的是上一次那份配置）。
#[test]
fn reset_clears_whatever_was_on_screen() {
    let temp = Temp::new("reset");
    let old = temp.child("old/.ULL");
    let new = temp.child("new/.ULL");
    seed(&old);
    let mut migrate = Migrate::default();
    migrate.plan_at(Some(resolved(&old)), Some(resolved(&new)));
    assert!(migrate.planned().is_some());
    migrate.reset();
    assert!(migrate.planned().is_none());
    assert!(migrate.outcome().is_none());

    // 被拒原因同样要清。
    migrate.plan_at(Some(resolved(&old)), Some(resolved(&old)));
    assert!(migrate.blocked().is_some());
    migrate.reset();
    assert!(migrate.blocked().is_none());
}

/// **出图种子绝不能变成一次真写**：种子态下点「复制」直接拒绝，也不去碰任何路径。
#[test]
fn a_seeded_state_never_copies() {
    let evidence = PathBuf::from("C:/ULL-evidence");
    let existed = evidence.exists();
    // `plan` 档：有计划可点，点了必须**拒绝执行**（种子里的路径与数字都不是真值）。
    let mut plan = Migrate::seed("plan").expect("计划态");
    plan.run_now();
    assert!(
        matches!(plan.outcome(), Some(Outcome::Refused { .. })),
        "计划档点了复制必须拒绝：{:?}",
        plan.outcome()
    );
    assert!(plan.planned().is_none(), "种子态也不许留下可点的计划");
    // `done` 档：压根没有计划可执行，确认是个空操作（结局仍是那份种子收据，也不可能写盘）。
    let mut done = Migrate::seed("done").expect("完成态");
    done.run_now();
    assert!(
        matches!(done.outcome(), Some(Outcome::Done(_))),
        "完成档没有计划可执行：{:?}",
        done.outcome()
    );
    if !existed {
        assert!(
            !evidence.exists(),
            "出图种子不许在盘上建任何东西（它连 core 都没调）"
        );
    }
}

/// 种子三档画的是三件事：`plan` 有计划没结局 / `running` 只剩「复制中」（按钮消失）/ `done` 有收据
/// 没计划；别的档一律不认。
#[test]
fn the_seed_only_knows_three_stages() {
    let plan = Migrate::seed("plan").expect("计划态");
    assert!(plan.planned().is_some() && plan.outcome().is_none() && plan.busy().is_none());
    let running = Migrate::seed("running").expect("复制中");
    assert!(
        running.planned().is_none() && running.busy().is_some(),
        "复制中不许再有可点的计划"
    );
    let done = Migrate::seed("done").expect("完成态");
    assert!(done.planned().is_none() && done.outcome().is_some());
    assert!(Migrate::seed("whatever").is_none(), "不认识的档不认");
}
