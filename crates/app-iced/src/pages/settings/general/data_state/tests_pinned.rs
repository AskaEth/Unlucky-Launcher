//! M501：钉根（`--data-dir`）下「数据目录」一节的**状态层**守卫。
//!
//! 画出来的那一半（三枚 chip / 输入框 / 保存按钮的禁用、顶部那行说明、回执里不出现「下次启动
//! 生效」）在 `data/tests.rs`；这里守同一件事的底：**消息进来了也改不动**，以及**真保存过之后
//! 也不报那句假话**。
//!
//! 钉根的唯一判据是 `Snapshot.pin`（产品路径由 `App::new` 从 `--data-dir` 登记，见
//! `data_store::read_process`）。第二条用例因此走 `read_at(.., Some(pin))`（用例路径）而不是手造
//! 快照——手造会让「谁来当 pin」这一步离开用例，而那正是 M491 r1 复审 P1 的教训。
//!
//! 为什么单独一个文件：`data_state/tests.rs` 已经 380+ 行，加进这一节就贴到 400 行硬线
//! （文件名 `tests_pinned.rs` 命中 `tests_*.rs`，`pages/tests/scan.rs` 会把它当用例文件排除）。

use crate::pages::settings::general::data::receipt;
use crate::pages::settings::general::data_store::fixture::Fixture;
use crate::pages::settings::general::data_store::read_at;

use super::*;
use unlucky_i18n::Catalog;
use unlucky_i18n::Lang;

/// 「文件里存着便携、生效值在 `C:/ull-a`、**钉根 = `pin`**」的起步状态（不碰磁盘）。
fn pinned(pin: Option<&str>) -> State {
    let home = PathBuf::from("C:/ull-a");
    State::with_snapshot(Snapshot {
        stored: Stored {
            mode: DataMode::Portable,
            root: String::new(),
        },
        effective: Effective {
            mode: DataMode::Portable,
            launcher_home: Some(home.join(".ULL")),
            game_home: Some(home.join(".minecraft")),
        },
        root: None,
        pin: pin.map(PathBuf::from),
    })
}

/// **钉根下收不下草稿**：`set_mode` / `set_root` 都不许动状态 ⇒「保存」也就没有可点的理由。
///
/// 为什么这层判据必须存在（而不是只靠画成禁用）：`choice_chip` 只有「画成哪一态」一个形参
/// （在 `general/theme.rs`，不在这一条线的 scope 里），摘不掉 `on_press`——真话只能落在状态层。
///
/// 变异证明：
/// ① 删掉 [`State::set_mode`] 的早退 ⇒ 第一条断言红（钉根下 chip 的选中态真的换了档）；
/// ② 删掉 [`State::set_root`] 的早退 ⇒ 第二条红（输入框收下了字）；
/// ③ 早退写成无条件（`set_mode` 一律不收）⇒ 对照那两条红（不钉根时也换不了档，产品直接废掉）。
#[test]
fn a_pinned_launch_cannot_hold_a_draft() {
    let mut stuck = pinned(Some("C:/ull-pin"));
    assert!(stuck.view().pinned, "钉了根这一节就得是只读的");
    stuck.set_mode(DataMode::Custom);
    stuck.set_root("C:/ull-b".to_string());
    let view = stuck.view();
    assert_eq!(
        view.mode,
        DataMode::Portable,
        "钉根下 chip 换不动：状态层不许收下这次点击"
    );
    assert_eq!(stuck.root_text(), "", "钉根下输入框也收不下字");
    assert!(
        !view.dirty,
        "没有草稿 ⇒「保存」恒禁用（`dirty` 是它唯一的可点条件）"
    );

    // 对照组：同一份状态只把 pin 拿掉，两样都必须收下。
    let mut free = pinned(None);
    assert!(!free.view().pinned, "没钉根就不许画成只读");
    free.set_mode(DataMode::Custom);
    assert_eq!(free.view().mode, DataMode::Custom, "不钉根时换档要生效");
    assert!(free.view().dirty, "不钉根时换档要能变成「有未保存的改动」");
}

/// **钉根下真保存过一次，也一个字都不许说「下次启动生效」。**
///
/// 为什么这条不是重复第一条：`commit_at` 本身**没有**加第二道拒绝（没有被钉根拒绝这一档原因，
/// 编一个就是新的假话），所以「保存过」这个状态在钉根下仍可能出现——那时唯一的诚实出口就是
/// **不说话**。三行只读同时照旧显示钉根给的路径（它们本来就是事实）。
///
/// 变异证明：删掉 `text::receipt` 里 `&& !state.pinned` ⇒ 第一条断言红（`{lines:?}` 里出现
/// `Saved. The new data folder takes effect on the next launch …`）；把钉根判据改成读
/// `stored.mode`（而不是 `Snapshot.pin`）⇒ 这条用例仍是钉根快照 ⇒ 不红，但那属于另一条判据的
/// 射程（`data_store/tests.rs` 的 pin 用例）。
#[test]
fn a_pinned_launch_says_nothing_after_a_real_save() {
    let fx = Fixture::new("pinned-save");
    let config = fx.config();
    let exe = fx.exe();
    let pin = fx.custom();
    let mut state = State::with_snapshot(read_at(&config, &exe, Some(pin.as_path())));
    assert_eq!(
        state.pin().as_deref(),
        Some(pin.as_path()),
        "钉根要在快照里"
    );

    state
        .commit_at(&config, &exe)
        .expect("便携 → 便携 不该被拒");
    let view = state.view();
    assert!(view.saved, "这一次保存真的发生了（否则下一条是同义反复）");
    assert!(view.pinned);
    assert_eq!(
        view.effective.launcher_home.as_deref(),
        Some(pin.join(".ULL").as_path()),
        "三行只读照旧显示钉根给的路径（保存不改它，纪律 3）"
    );

    let catalog = Catalog::of(Lang::En);
    let lines = receipt(&catalog, &view);
    assert!(
        lines.is_empty(),
        "钉根下那次保存什么都没改变「下次启动用什么根」⇒ 回执一个字都不许说（尤其不许说 \
         `{}`）：{lines:?}",
        catalog.text(unlucky_i18n::catalog::Key::SettingsDataSavedRestart)
    );
}
