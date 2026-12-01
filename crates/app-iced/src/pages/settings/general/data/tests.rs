//! 这一节的用例（M488）：三行只读跟着真值走、回执只说一句、文案全在目录里。
//!
//! 真正落盘那半边在 `data_store/tests.rs`（真文件），草稿纪律在 `data_state/tests.rs`。
//! 这里守的是**画出来的东西**：三行取值、回执的三态、chip 的顺序与档位名。

use std::path::PathBuf;

use unlucky_core::platform::data_dir::DataMode;
use unlucky_core::setting::store::SkipReason;
use unlucky_i18n::catalog::Catalog;
use unlucky_i18n::Lang;

use super::super::data_state::View;
use super::super::data_store::Refusal;
use super::text::reason_text;
use super::*;

fn en() -> Catalog {
    Catalog::of(Lang::En)
}

fn zh() -> Catalog {
    Catalog::of(Lang::ZhCn)
}

/// 一份面板现值（三行只读就是照它画的）。`root` 只在需要「有改动」那一态时给。
fn view_with(mode: DataMode, effective: Effective) -> View {
    let old_home = effective.launcher_home.clone();
    View {
        mode,
        effective,
        refusal: None,
        saved: false,
        dirty: false,
        storage: true,
        old_home,
        moved: false,
        pinned: false,
    }
}

fn effective(home: &str) -> Effective {
    let home = PathBuf::from(home);
    Effective {
        mode: DataMode::Portable,
        launcher_home: Some(home.join(".ULL")),
        game_home: Some(home.join(".minecraft")),
    }
}

/// **三行只读跟着真值走**（任务书用例 ④ 的显示侧）：同一份代码，换一个 [`Effective`] 就换三行。
///
/// 与 `data_store/tests.rs::the_read_only_rows_follow_the_file` 合起来才完整：那条证明
/// 「文件 → `Effective`」，这条证明「`Effective` → 画出来的三句」。
///
/// 变异证明：把 [`rows`] 里 `launcher_home` 改成 `catalog.text(Key::SettingsLogsUnknown)`（写死一句话）
/// ⇒ 第一条断言红；把生效模式那行改成写死 `{mode}` 不渲染 ⇒ 第三条红。
#[test]
fn the_three_rows_are_read_from_the_snapshot() {
    let catalog = en();
    let first = rows(&catalog, &effective("C:/old"));
    // 期望值**同样从路径算**（`Path::join` 的分隔符在 Windows 是 `\`、在 Linux 是 `/`）：写死字面量
    // 会让这条用例在另一套平台上假红。
    assert_eq!(
        first.launcher_home,
        PathBuf::from("C:/old").join(".ULL").display().to_string()
    );
    assert_eq!(
        first.game_home,
        PathBuf::from("C:/old")
            .join(".minecraft")
            .display()
            .to_string()
    );
    assert_eq!(
        first.effective_mode,
        "Portable (changing the data root needs a launcher restart)"
    );

    let second = rows(&catalog, &effective("D:/new"));
    assert_ne!(
        first.launcher_home, second.launcher_home,
        "换了真值三行必须跟着变（写死了就会相等）"
    );
    assert_eq!(
        second.launcher_home,
        PathBuf::from("D:/new").join(".ULL").display().to_string()
    );
    assert!(
        second.effective_mode.starts_with("Portable"),
        "{}",
        second.effective_mode
    );
}

/// 解析不出目录时三行说的是「数据根没解析出来」，**不显示一个假路径**。
#[test]
fn an_unresolved_root_says_so_instead_of_a_fake_path() {
    let catalog = zh();
    let unresolved = Effective {
        mode: DataMode::Standard,
        launcher_home: None,
        game_home: None,
    };
    let values = rows(&catalog, &unresolved);
    let expected = catalog.text(Key::SettingsLogsUnknown);
    assert_eq!(values.launcher_home, expected);
    assert_eq!(values.game_home, expected);
    assert!(
        values.effective_mode.contains("标准"),
        "生效模式仍旧要给（模式本身是解析出来的）：{}",
        values.effective_mode
    );
}

/// 档位名的顺序与取词：便携 → 标准 → 自定义，且中英两侧都从目录取。
#[test]
fn the_three_choices_are_named_from_the_catalog() {
    assert_eq!(
        MODE_ORDER,
        [DataMode::Portable, DataMode::Standard, DataMode::Custom]
    );
    let en = en();
    let zh = zh();
    let english: Vec<&str> = MODE_ORDER
        .iter()
        .map(|mode| mode_label(&en, *mode))
        .collect();
    assert_eq!(english, ["Portable", "Standard", "Custom"]);
    let chinese: Vec<&str> = MODE_ORDER
        .iter()
        .map(|mode| mode_label(&zh, *mode))
        .collect();
    assert_eq!(chinese, ["便携", "标准", "自定义"]);
}

/// 回执三态互斥：被拒（带原因）> 已保存（说重启才生效）> 有未保存的改动；都没有就**不说话**。
///
/// 变异证明：把 [`receipt`] 里 `state.saved` 那一支的句子换成 `SettingsDataUnsaved` ⇒ 第二条红；
/// 把被拒那一支的顺序挪到 `saved` 之后 ⇒ 第一条红（保存过一次失败后仍在说「已保存」）。
#[test]
fn the_receipt_says_exactly_one_thing() {
    let catalog = en();

    let mut refused = view_with(DataMode::Custom, effective("C:/old"));
    refused.refusal = Some(Refusal::RootEmpty);
    let lines = receipt(&catalog, &refused);
    assert_eq!(lines.len(), 1, "被拒只说一句：{lines:?}");
    assert!(
        lines[0].starts_with("Not saved:") && lines[0].contains("custom mode needs a root folder"),
        "{lines:?}"
    );

    let mut saved = view_with(DataMode::Custom, effective("C:/old"));
    saved.saved = true;
    let lines = receipt(&catalog, &saved);
    assert_eq!(lines.len(), 1, "同一根下保存只说一句：{lines:?}");
    assert!(
        lines[0].contains("next launch"),
        "回执必须说清「下次启动生效」：{lines:?}"
    );

    let mut dirty = view_with(DataMode::Custom, effective("C:/old"));
    dirty.dirty = true;
    assert_eq!(
        receipt(&catalog, &dirty),
        vec!["There are unsaved changes."]
    );

    let quiet = view_with(DataMode::Portable, effective("C:/old"));
    assert!(
        receipt(&catalog, &quiet).is_empty(),
        "什么都不发生时就别说话"
    );
}

/// **M501：钉根（`--data-dir`）下那句「下次启动生效」不许出现；不钉时必须原样出现。**
///
/// 为什么这一条必须是**两条**断言：钉根时启动解析走 `portable_data(X)`（模式硬写 `Portable`、
/// 根只认 `X`），文件里的 `core.data_mode` / `core.data_custom_root` **永远不生效** ⇒ 那句话对它
/// 恒假。反过来，判据写反（非钉根也不说）同样是一种假话：用户再也不知道「我改的这一档什么时候
/// 才算数」。
///
/// 变异证明：
/// ① 删掉 [`receipt`] 里 `!state.pinned` 那个条件 ⇒ 第一条断言红（钉根下画出了
///    `Saved. The new data folder takes effect on the next launch …`，`{lines:?}` 里是那句原文）；
/// ② 把条件写成恒假（`if false && state.saved`）⇒ 第二条断言红（非钉根下 `lines.first()` 是
///    `None`，不是那句话）。
#[test]
fn the_restart_receipt_is_only_for_unpinned_launches() {
    let catalog = en();
    let restart = catalog.text(Key::SettingsDataSavedRestart);

    // 钉根：哪怕状态上「保存过」，也不许说那句（那里它恒假）——而且整条回执是空的。
    let mut pinned = view_with(DataMode::Custom, effective("C:/pin"));
    pinned.saved = true;
    pinned.moved = true;
    pinned.pinned = true;
    let lines = receipt(&catalog, &pinned);
    assert!(
        lines.iter().all(|line| !line.contains(restart)),
        "钉根下不许出现「下次启动生效」（这句在钉根下恒假）：{lines:?}"
    );
    assert!(lines.is_empty(), "钉根下什么都没发生，就别说话：{lines:?}");

    // 非钉根：同一份状态必须原样说出那一句（换了根时还有「旧目录不会跟过去」）。
    let mut free = view_with(DataMode::Custom, effective("C:/pin"));
    free.saved = true;
    free.moved = true;
    let lines = receipt(&catalog, &free);
    assert_eq!(
        lines.first().map(String::as_str),
        Some(restart),
        "非钉根下这一句必须原样出现：{lines:?}"
    );
}

/// **P2 复审 1：换了数据根时，回执要说「旧目录里的实例不会跟过去」，并且带出旧根路径。**
///
/// 为什么这句必须存在：换档之后下次启动是一个**全新的空数据根**，实例索引
/// （`<launcher home>/config/instances/*.json`）、账户、其余配置全都还留在旧根里；
/// `dir_migration` 今天没有产品调用点（接上它是独立 mission）。少这一句，用户会以为数据丢了。
///
/// 变异证明：把 [`receipt`] 里 `state.moved` 那一支删掉 ⇒ 第二条断言红（只剩一句）。
/// 把 `{old}` 换成手拼字符串（例如 `catalog.text(Key::SettingsLogsUnknown)`）⇒ 第三条红。
#[test]
fn a_moved_data_root_warns_that_the_old_folder_stays_behind() {
    let catalog = en();
    let mut saved = view_with(DataMode::Custom, effective("C:/old"));
    saved.saved = true;
    saved.moved = true;

    let lines = receipt(&catalog, &saved);
    assert_eq!(lines.len(), 2, "换根要说两句：{lines:?}");
    assert!(lines[0].contains("next launch"), "{lines:?}");
    assert!(
        lines[1].contains("are not moved"),
        "第二句要说清「旧目录里的东西不会跟过去」：{lines:?}"
    );
    let old = PathBuf::from("C:/old").join(".ULL").display().to_string();
    assert!(
        lines[1].contains(&old),
        "第二句要带旧根路径（从解析结果取，不是手拼）：期望含 {old}，实际 {lines:?}"
    );

    // 中文侧同一件事（避免「只有英文说了」这种半句）。
    let zh = zh();
    let zh_lines = receipt(&zh, &saved);
    assert_eq!(zh_lines.len(), 2);
    assert!(zh_lines[1].contains("不会自动搬过去"), "{}", zh_lines[1]);
}

/// 三条文件层面的拒绝原因走的是**共用**的那套句子（M479 的口径：同一个事实一份文案）。
#[test]
fn the_file_level_refusals_reuse_the_shared_sentences() {
    let catalog = en();
    for (reason, key) in [
        (SkipReason::NotDirty, Key::SettingsJavaSkipNotDirty),
        (SkipReason::ReadOnly, Key::SettingsJavaSkipReadOnly),
        (SkipReason::Unreadable, Key::SettingsJavaSkipUnreadable),
    ] {
        assert_eq!(
            reason_text(&catalog, &Refusal::Skip(reason)),
            catalog.text(key)
        );
    }
    // 设置层交出来的失败（码 + args）：句子按语言现求，**不是** core 的中文原文。
    // 这里用一个真码（只读），英文侧必须是那一句英文、且零 CJK。
    let failure = crate::pages::settings::ai::keys::SettingFailure::from(
        &unlucky_core::setting::error::SettingError::ReadOnly {
            path: PathBuf::from("C:/x/launcher.json"),
        },
    );
    let sentence = reason_text(&catalog, &Refusal::Setting(failure));
    // 模板 + `args` 现求（`{path}` 必须被填掉——这条也顺带证明 args 透传没断）。
    assert_eq!(
        sentence,
        catalog.render(
            Key::SettingsErrorReadOnly,
            &[("path", "C:/x/launcher.json")]
        )
    );
    assert!(!sentence.contains('{'), "占位符没被替换：{sentence}");
    assert!(
        !sentence.chars().any(is_cjk),
        "英文界面上出现了中文：{sentence}"
    );
}

/// CJK 判据（与 `crate::bridge::is_cjk` 同一口径的测试副本）。
fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}
