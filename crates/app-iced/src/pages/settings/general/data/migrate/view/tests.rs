//! 迁移块的文案与数字格式（M490）：句子里的每个数字都要能从 `Outcome` 反查回来。
//!
//! 这一层不渲染 iced（`Blocked::*` 与 `Outcome::*` 都只是数据），所以它断言的是
//! 「**数字与路径真的进了句子**」——截图证明不了这件事（图里看不出那个数是不是抄错的）。

use std::path::PathBuf;

use unlucky_core::platform::data_dir::DataMode;
use unlucky_i18n::catalog::{Catalog, Key};
use unlucky_i18n::lang::Lang;

use super::super::state::{Copied, Outcome};
use super::{blocked_text, human_size, idle_text, outcome_text, thousands};
use crate::pages::settings::general::data::migrate::state::Blocked;
use crate::pages::settings::general::data_state::View;
use crate::pages::settings::general::data_store::Effective;

fn en() -> Catalog {
    Catalog::of(Lang::En)
}

fn zh() -> Catalog {
    Catalog::of(Lang::ZhCn)
}

/// 一份「刚复制完」的收据（数字与 `ULL_DATA_MIGRATE_STATE` 那个夹具同量级）。
fn receipt() -> Copied {
    Copied {
        from: PathBuf::from("C:/ULL-old/.ULL"),
        to: PathBuf::from("D:/ULL-data/.ULL"),
        files: 1_284,
        bytes: 1_934_522_368,
        skipped: 0,
        old_game_home: PathBuf::from("C:/ULL-old/.minecraft"),
        new_game_home: PathBuf::from("D:/ULL-data/.minecraft"),
        receipt_path: PathBuf::from("D:/ULL-data/.ULL/config/migration-receipt.json"),
        pointer_path: PathBuf::from("C:/ULL-old/.ULL/redirect.json"),
    }
}

/// 完成态**六行**：搬了多少（含体积与目标）/ **存档仍在哪里（旧根）** / **新根那个是空的** /
/// 失败多少 / 两个记录文件的落点 / 下次启动才生效。
///
/// r2 复审 P2-1 的判据：第二行必须是**旧根**的 `.minecraft`（存档真的在那），第三行才是新根的。
#[test]
fn a_finished_receipt_names_the_numbers_and_both_records() {
    let catalog = en();
    let lines = outcome_text(&catalog, &Outcome::Done(receipt()));
    assert_eq!(lines.len(), 6, "收据六行：{lines:?}");
    assert!(
        lines[0].contains("1,284"),
        "第一行要说搬了多少：{}",
        lines[0]
    );
    assert!(lines[0].contains("1.8 GB"), "体积也要说：{}", lines[0]);
    assert!(
        lines[0].contains("D:/ULL-data/.ULL"),
        "搬到哪要说：{}",
        lines[0]
    );
    // 存档在哪：**旧**根。写成新根的话用户去看是空的（r2 P2-1 的原样）。
    assert!(
        lines[1].contains("C:/ULL-old/.minecraft"),
        "第二行必须是旧根的游戏目录（存档还在那）：{}",
        lines[1]
    );
    assert!(
        !lines[1].contains("D:/ULL-data/.minecraft"),
        "第二行不许指到新根：{}",
        lines[1]
    );
    // 另一半：新根那个下次启动是空的。
    assert!(
        lines[2].contains("D:/ULL-data/.minecraft"),
        "第三行要说新根的游戏目录：{}",
        lines[2]
    );
    assert!(
        lines[2].to_lowercase().contains("empty"),
        "第三行要说清它是空的：{}",
        lines[2]
    );
    assert!(
        lines[3].contains('0'),
        "失败多少那一句必须在（全有全无 ⇒ 0）：{}",
        lines[3]
    );
    assert!(
        lines[4].contains("migration-receipt.json") && lines[4].contains("redirect.json"),
        "两个记录文件的落点都要在：{}",
        lines[4]
    );
    assert!(
        lines[5].to_lowercase().contains("next launch"),
        "重启语义那一句必须在：{}",
        lines[5]
    );
    // 中文侧同构（占位符替换在两套目录里都要成立）。
    let lines_zh = outcome_text(&zh(), &Outcome::Done(receipt()));
    assert_eq!(lines_zh.len(), 6);
    assert!(lines_zh[0].contains("1,284"), "{}", lines_zh[0]);
    assert!(
        lines_zh[1].contains("C:/ULL-old/.minecraft"),
        "{}",
        lines_zh[1]
    );
    assert!(
        lines_zh[2].contains("D:/ULL-data/.minecraft"),
        "{}",
        lines_zh[2]
    );
    assert!(lines_zh[5].contains("下次启动"), "{}", lines_zh[5]);
}

/// 两个根**共用一个游戏目录**（用户设了 `core.game_home`）时只剩五句：这时没有「新根那个是空的」
/// 这件事可讲——同一目录里就是用户的存档。写出来就是假话。
#[test]
fn a_shared_game_folder_gets_only_one_sentence() {
    let mut shared = receipt();
    shared.new_game_home = shared.old_game_home.clone();
    let lines = outcome_text(&en(), &Outcome::Done(shared));
    assert_eq!(lines.len(), 5, "共用游戏目录时不该有第五句：{lines:?}");
    assert!(lines[1].contains("C:/ULL-old/.minecraft"), "{}", lines[1]);
    assert!(
        lines
            .iter()
            .all(|line| !line.to_lowercase().contains("empty")),
        "共用同一目录时说「空的」就是假话：{lines:?}"
    );
}

/// 回滚那一句要说「撤掉了多少」+「两边都没变」：用户唯一关心的是旧数据还在不在。
#[test]
fn a_rollback_says_how_much_was_removed_and_that_nothing_changed() {
    let lines = outcome_text(
        &en(),
        &Outcome::RolledBack {
            to: PathBuf::from("D:/ULL-data/.ULL"),
            files: 812,
            bytes: 900_000,
        },
    );
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("812"), "撤掉多少要报出来：{}", lines[0]);
    assert!(
        lines[0].to_lowercase().contains("redirect.json"),
        "要说清没有留下指针：{}",
        lines[0]
    );
}

/// 回滚也失败：必须点名那个可能要手动清的目标目录（别让用户去猜哪里残留）。
#[test]
fn a_stuck_copy_names_the_folder_to_clean_up() {
    let lines = outcome_text(
        &en(),
        &Outcome::Stuck {
            to: PathBuf::from("D:/ULL-data/.ULL"),
            files: 812,
            bytes: 900_000,
        },
    );
    assert_eq!(lines.len(), 1);
    assert!(
        lines[0].contains("D:/ULL-data/.ULL"),
        "要点名残留位置：{}",
        lines[0]
    );
    assert!(
        lines[0].to_lowercase().contains("old folder"),
        "要说清旧根是完整的：{}",
        lines[0]
    );
}

/// 被拒一句：说清「什么都没搬」以及下一步。
#[test]
fn a_refused_copy_says_nothing_was_copied() {
    let lines = outcome_text(
        &en(),
        &Outcome::Refused {
            to: PathBuf::from("D:/ULL-data/.ULL"),
        },
    );
    assert_eq!(lines.len(), 1);
    assert!(
        lines[0].to_lowercase().contains("nothing was copied"),
        "{}",
        lines[0]
    );
}

/// 计划被拒的三句在两套目录里都有词，且都不为空（漏翻会在这里红，不必等截图）。
#[test]
fn every_blocked_reason_has_a_sentence_in_both_languages() {
    for blocked in [Blocked::Unresolved, Blocked::SameRoot, Blocked::Refused] {
        for catalog in [en(), zh()] {
            let text = blocked_text(&catalog, blocked);
            assert!(!text.trim().is_empty(), "{blocked:?} 没有句子");
        }
    }
}

/// 体积的四档（界面上的数字必须能被人复核，四舍五入的档位不许错位）。
#[test]
fn sizes_read_at_the_right_scale() {
    assert_eq!(human_size(0), "0 B");
    assert_eq!(human_size(1023), "1023 B");
    assert_eq!(human_size(1024), "1.0 KB");
    assert_eq!(human_size(1_934_522_368), "1.8 GB");
    assert_eq!(human_size(5 * 1024 * 1024), "5.0 MB");
}

/// 千位分隔：三位一档，边界（第 4 位 / 第 7 位）不许错。
#[test]
fn thousands_group_by_three() {
    assert_eq!(thousands(0), "0");
    assert_eq!(thousands(999), "999");
    assert_eq!(thousands(1_000), "1,000");
    assert_eq!(thousands(1_284), "1,284");
    assert_eq!(thousands(1_234_567), "1,234,567");
}

/// 一份「迁移块没有动作可做」的面板现值（只看 `pinned` 那一格，其余给最小可用值）。
fn idle_view(pinned: bool) -> View {
    View {
        mode: DataMode::Portable,
        effective: Effective {
            mode: DataMode::Portable,
            launcher_home: None,
            game_home: None,
        },
        refusal: None,
        saved: false,
        dirty: false,
        storage: true,
        old_home: None,
        moved: false,
        pinned,
    }
}

/// **M501 r1 P2-1：钉根下不许给一条做不到的指令。**
///
/// 钉根时 Save 恒禁用（`data_state::State::set_mode` / `set_root` 收不下改动）⇒「先把上面的数据目录
/// 改到别处并保存」在钉根下**做不到**，而同一张卡片的上半句刚说那三样是只读的。r1 复审据此把这一条
/// 从 `improve/low` 升到 **p2**：本 diff 把「没用的指令」升级成了「做不到的指令」。
///
/// 变异证明：把 [`idle_text`] 里的 `values.pinned` 分支删掉（恒说 NeedsSave）⇒ 第二条红；
/// 把它写成恒说 Pinned ⇒ 第三条红（非钉根那张图上会冒出钉根专用的话）。
#[test]
fn a_pinned_launch_is_not_asked_to_change_what_it_cannot_change() {
    let catalog = en();
    let pinned = idle_view(true);
    assert_eq!(
        idle_text(&catalog, &pinned),
        catalog.text(Key::SettingsDataMigratePinned),
        "钉根下要说「没有另一个目录可搬」"
    );
    assert_ne!(
        idle_text(&catalog, &pinned),
        catalog.text(Key::SettingsDataMigrateNeedsSave),
        "钉根下不许出现「先把上面的数据目录改到别处并保存」——那句话钉根下做不到"
    );

    let free = idle_view(false);
    assert_eq!(
        idle_text(&catalog, &free),
        catalog.text(Key::SettingsDataMigrateNeedsSave),
        "非钉根照旧：那句在那里是可执行的指令"
    );
}
