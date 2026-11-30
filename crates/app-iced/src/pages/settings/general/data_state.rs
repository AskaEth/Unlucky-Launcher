//! 「数据目录」一节的状态（M488）：`Groups.general` 里那一格。
//!
//! ## 为什么它住在 `Groups`（`pages/settings/state.rs`）而不是一个进程级单元
//!
//! 受控文本框要的值是 `&'a str`，`'a` 是**返回的 `Element<'a>` 的生命周期**：
//!
//! ```text
//! pub fn text_field<'a, M>(ui: &'a Ui, field: Field<'a, M>, on_input: impl Fn(String) -> M + 'a) -> Element<'a, M>
//! pub struct Field<'a, M> { value: &'a str, … }
//! ```
//!
//! 进程级单元（`Mutex<Panel>`）只能给出**临时值**（guard 里的 `String`），拿不出活到 `'a` 的
//! `&str`。本仓库每一处文本输入都是同一个形状：值从 `App` 的字段借出来，经 `States<'a>` 递到渲染器
//! （`pages/agent/conversation.rs` 的 `draft`、`java/prefs_view.rs` 的 `Field::new(&prefs.install_root)`）。
//! 于是这一节的状态也只能走这条路：`App.settings: Groups` → `States.groups.general` → 本结构。
//!
//! ## ⚠️ 本文件唯一的 I/O-in-`Default`
//!
//! [`State::default`] 会**读一次**便携那份 `launcher.json`（不写）。它是全仓库唯一一处「构造函数碰
//! 磁盘」，理由只有上面那一条：三行只读与输入框的初值必须在**构造时**就位，而渲染器只拿得到
//! `&State`（view 期改不了状态，也不该在 view 期读盘）。它落在 `Groups::default()` 与
//! `demo_groups()` 的 `LazyLock` 里，所以：
//!
//! 1. **绝不 panic**：拿不到 exe 目录 / 文件损坏 / 权限不够 ⇒ 退回出厂值（便携 + 空根 + 三行未解析），
//!    页面照实说「数据根没解析出来」而不是编一个路径（`data_store::read_at` 自己就把这三档降级了）；
//! 2. **绝不写**：`default()` 里没有任何 `set` / `save`（用例 `the_default_only_reads` 守着）；
//! 3. **一次**：`Default` 只被构造一次（`App` 一个、`demo_groups` 的静态一个），之后只有 `set_*` /
//!    `commit*` 会动它。
//!
//! ## 注入点：这一节**所有**碰磁盘的动作都收在这几个函数里
//!
//! | 口 | 产品路径 | 用例 |
//! |---|---|---|
//! | [`State::fresh`] | `exe_dir()` → `portable_config()` → `data_store::read_process`（三行只读问 presenter 的进程口，含 `--data-dir`） | [`State::fresh_at`]（直接给临时树的两个路径） |
//! | [`State::commit_at`] | [`State::commit`]（同上两个路径 → 转发） | 同上 |
//! | [`State::plan_migration_at`] | [`State::plan_migration`]（同上 → 转发） | 同上 |
//!
//! `current_exe()` 只出现在 `data_store::exe_dir()` 一处，`State` 里只有 `fresh()` / `commit()` /
//! `plan_migration()` 三支调它，且都只做「解析两个路径 → 转发」。**这是 r2 复审 P2-1 的直接教训**：
//! `moved` 的判定曾被藏在不可注入的 `commit()` 里，于是它恒 `true` / 恒 `false` 都测不出来——
//! 「界面说一句不实的话」这类回归只有用例走得到成功臂才守得住。
//!
//! ## 三条纪律（逐条有能红的用例）
//!
//! 1. **保存成功清草稿**（[`State::commit_ok`]）：否则下次进来看到的是上次敲的字，而文件里是另一份；
//! 2. **下一次编辑清掉旧拒绝原因**（[`State::set_mode`] / [`State::set_root`]）：红字说的是**上一次**
//!    那个被拒的值；
//! 3. **生效值在构造时算一次、保存不重算**（[`State::commit_ok`] 只换「文件里的选择」）：这是
//!    「不要在本进程里假装切了目录」的落点——保存之后三行只读**必须**还是旧值。
//!
//! ## M490：「把旧目录的资料搬过来」
//!
//! 换数据根之后旧根里的实例与配置**不会自动过去**（M488 只留了一句警告）。M490 把 core 里那套
//! 计划 / 回滚 / 收据接成一条**显式动作**，状态在 [`State::migrate`] 那一格（实现在
//! `data/migrate/`）：
//!
//! - **出计划只读**：`core::platform::dir_migration::copy::summary` 只扫盘（几个文件 / 多大 / 从哪
//!   到哪），一个字节都不写；
//! - **执行才写**，且只 `copy`（core 那一版**绝不删旧根**），失败自动回滚；
//! - **复制完不重算生效值**（纪律 3 照旧）：新的数据目录**下次启动**才生效，收据里另给一句。
//!
//! 「从哪」= 构造时冻结的那份生效值（本进程在用的根），「到哪」= 文件里现在存的那份（下次启动会用
//! 的根）。两者都从**同一条**解析链来（presenter 的 `host::env::resolve_for`），不拼字符串。
//!
//! **带 `--data-dir X` 启动时（M491）**：三行只读问的是 presenter 的进程口
//! （`host::env::process_at`），所以它就是 X 那个根——本文件不再有第二份解析。此时「到哪」也仍是 X
//! （钉了根，文件里的 `core.*` 挪不动根），于是迁移那一节照实说「同一个，没东西可搬」。

use std::path::PathBuf;

use unlucky_core::platform::data_dir::DataMode;

use super::data::migrate::state::Migrate;
use super::data_store::{self, Effective, Refusal, Snapshot, Stored};

/// 一节要画的现值（**owned**：调用方拿它算文案，不必再借状态）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct View {
    /// 画选中态用的那一档（草稿优先）。
    pub(crate) mode: DataMode,
    /// 启动解析算出来的三行只读（本进程构造时定的，保存不改）。
    pub(crate) effective: Effective,
    /// 上一次保存被拒的原因（下一次编辑就清掉）。
    pub(crate) refusal: Option<Refusal>,
    /// 上一次保存成功（回执：那句「下次启动生效」）。
    pub(crate) saved: bool,
    /// 有未保存的改动（保存按钮的可点性）。
    pub(crate) dirty: bool,
    /// 这一次运行有没有可写的设置文件 / 读到了真值。
    pub(crate) storage: bool,
    /// 本进程**现在**用的启动器数据目录（旧根；`None` = 没解析出来）。
    pub(crate) old_home: Option<PathBuf>,
    /// 刚保存的那一档，下次启动会落到**另一个**根（`true` ⇒ 要给「旧目录不会自动搬过去」那句）。
    pub(crate) moved: bool,
    /// 本进程被钉了根（`--data-dir`，即 `Snapshot.pin` 有值）。M501：钉根下这一节**只读**
    /// （三个控件禁用 + 一行说明），回执里也**不许**出现「下次启动生效」——钉根是命令行参数，
    /// 运行期改不了；且钉根时启动解析走 `portable_data(X)`（模式硬写 `Portable`、根只认 `X`），
    /// `core.data_mode` / `core.data_custom_root` 在钉根下**永远不生效**，那句话对它们恒假。
    pub(crate) pinned: bool,
}

/// 数据目录一节的状态：上次读到的快照 + 草稿 + 回执 + 迁移那一格。
///
/// `pub` 而不是 `pub(crate)`：`Groups.general` 是 `pub` 字段，而 `private_interfaces` 按类型自身的
/// 声明可见性判（与 `java::State` 同一惯例）。模块本身是 `pub(crate) mod data_state`，crate 外不可见。
#[derive(Debug)]
pub struct State {
    /// 构造时读到的那一份（`None` = 连 exe 目录都拿不到，页面说「没有设置文件」）。
    snapshot: Option<Snapshot>,
    /// 用户点过的档位（`None` = 还是文件里那一档）。
    draft_mode: Option<DataMode>,
    /// 用户在输入框里敲的字（`None` = 还是文件里那一句）。
    draft_root: Option<String>,
    /// 最近一次保存被拒的原因。
    refusal: Option<Refusal>,
    /// 最近一次保存成功。
    saved: bool,
    /// 最近一次保存把数据根挪到了别处（旧根里的实例与配置**不会跟过去**）。
    moved: bool,
    /// M490：搬旧目录的资料（计划 → 确认 → 复制 → 收据）。
    migrate: Migrate,
}

impl Default for State {
    /// **读一次**便携配置（不写、不 panic；理由与降级口径见模块文档）。
    fn default() -> Self {
        Self::fresh()
    }
}

impl State {
    /// 本进程唯一那一次取数（`current_exe()` 只在这里出现一次，见模块文档「注入点」）。
    ///
    /// **与用例走同一个函数**（`fresh_at`）：产品只是「从 `current_exe()` 推出两个路径」，
    /// 三行只读那一步（`data_store::read_process`）一个字都不分叉——r1 复审 P1 的教训正是
    /// 「产品那条推断零覆盖」，所以这里**不许**再有一份只给用例的孪生实现。
    fn fresh() -> Self {
        let Some(exe) = data_store::exe_dir() else {
            // 连自己的 exe 目录都读不到：不猜任何落点，页面显示「没有设置文件」。
            return Self::empty();
        };
        let mut state = Self::fresh_at(&data_store::portable_config(&exe), &exe);
        // 出图夹具（M490 / M491）：`plan|done|…` 只换「画什么」，执行一律拒绝，见 `data/migrate.rs`
        // 的模块文档与 `migrate::state::Migrate::seed`；`live` = **按本进程真的算一次计划**
        // （只读扫盘，给 `--data-dir` 那张图用——种子里的路径是假的，说明不了钉根生效）。
        if let Ok(raw) = std::env::var("ULL_DATA_MIGRATE_STATE") {
            if raw.trim() == "live" {
                state.plan_migration();
            } else if let Some(seeded) = Migrate::seed(&raw) {
                state.migrate = seeded;
            }
        }
        // 出图夹具（M501）：`restart` 只点亮「保存过」这一格（回执那张图要它），**不写盘**——
        // 钉根下那句「下次启动生效」到底出不出现，只有画出来才看得见（那只该出现在非钉根那张里）。
        if std::env::var("ULL_DATA_SAVED").ok().as_deref() == Some("restart") {
            state.saved = true;
        }
        state
    }

    /// [`State::fresh`] 的**路径可注入**版本：`config` = 便携那份，`exe_dir` = 本进程的 exe 目录。
    ///
    /// 与 [`State::commit_at`] 是同一对：这一节**所有**碰磁盘的动作都收在这两个口里，产品路径那两支
    /// 只负责「从 `current_exe()` 推出两个路径再转发」。
    ///
    /// **钉根（`--data-dir`）不在这里给**：它由 `App::new` 从命令行参数登记进 presenter，这里经
    /// `data_store::read_process` → `host::env::process_at` 读同一个进程级登记。用例因此也覆盖了
    /// 「谁来当 pin」这一步（r1 复审 P1）。
    pub(crate) fn fresh_at(config: &std::path::Path, exe_dir: &std::path::Path) -> Self {
        Self::of_snapshot(data_store::read_process(config, exe_dir))
    }

    /// 一份快照 → 一节的状态（草稿/回执/迁移都是空的）。
    fn of_snapshot(snapshot: Snapshot) -> Self {
        Self {
            snapshot: Some(snapshot),
            draft_mode: None,
            draft_root: None,
            refusal: None,
            saved: false,
            moved: false,
            migrate: Migrate::default(),
        }
    }

    /// 没有可读路径时的空态（不变式：`snapshot == None` ⇔ 页面说「没有设置文件」）。
    fn empty() -> Self {
        Self {
            snapshot: None,
            draft_mode: None,
            draft_root: None,
            refusal: None,
            saved: false,
            moved: false,
            migrate: Migrate::default(),
        }
    }

    /// 输入框里现在该显示什么（草稿优先）。
    ///
    /// 返回 `&str` 而不是 `String`：这个值要直接递进 `Field::new(..)`，而那个参数的类型是
    /// `&'a str`（模块文档第一条）。
    pub(crate) fn root_text(&self) -> &str {
        match &self.draft_root {
            Some(text) => text,
            None => self
                .snapshot
                .as_ref()
                .map_or("", |snapshot| snapshot.stored.root.as_str()),
        }
    }

    /// 画选中态用的那一档（草稿优先）。
    pub(crate) fn mode(&self) -> DataMode {
        self.draft_mode
            .or_else(|| self.snapshot.as_ref().map(|snapshot| snapshot.stored.mode))
            .unwrap_or_default()
    }

    /// 迁移那一格（计划 / 结局 / 被拒原因）。
    pub(crate) fn migrate(&self) -> &Migrate {
        &self.migrate
    }

    /// 本进程的钉根（`--data-dir` 的值；`None` = 没钉）。现算「下次启动的根」时要带着它。
    pub(crate) fn pin(&self) -> Option<PathBuf> {
        self.snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.pin.clone())
    }

    /// 现值（三行只读 + 回执 + 保存按钮的可点性）。
    #[must_use]
    pub(crate) fn view(&self) -> View {
        let pinned = self.pin().is_some();
        let Some(snapshot) = &self.snapshot else {
            return View {
                mode: DataMode::default(),
                effective: Effective {
                    mode: DataMode::default(),
                    launcher_home: None,
                    game_home: None,
                },
                refusal: self.refusal.clone(),
                saved: false,
                dirty: false,
                storage: false,
                old_home: None,
                moved: false,
                pinned,
            };
        };
        let mode = self.mode();
        // 只有 `custom` 档的根目录才进文件（见 `data_store::save_at` 的表），所以也只在 `custom`
        // 档比根——否则「便携档下敲了半截路径」会显示成有改动、点保存却什么都不变。
        let dirty = mode != snapshot.stored.mode
            || (mode == DataMode::Custom && self.root_text() != snapshot.stored.root);
        View {
            mode,
            effective: snapshot.effective.clone(),
            refusal: self.refusal.clone(),
            saved: self.saved,
            dirty,
            storage: true,
            old_home: snapshot.effective.launcher_home.clone(),
            moved: self.saved && self.moved,
            pinned,
        }
    }

    /// 换一档（纪律 2：顺手清掉旧拒绝原因；M490：计划与收据说的是上一次那份配置，一并作废）。
    ///
    /// **钉根时这一支什么都不做**（M501）：chip 画成禁用态但 `choice_chip` 摘不掉 `on_press`
    /// （它在 `theme.rs`），所以真话落在这里——钉根由命令行固定，收下这次点击只会造出一次
    /// 永远存不下去的改动。
    pub(crate) fn set_mode(&mut self, mode: DataMode) {
        if self.pin().is_some() {
            return;
        }
        self.draft_mode = Some(mode);
        self.refusal = None;
        self.saved = false;
        self.moved = false;
        self.migrate.reset();
    }

    /// 改根目录文本（纪律 2 同上；**钉根时同样什么都不做**，理由见 [`State::set_mode`]）。
    pub(crate) fn set_root(&mut self, text: String) {
        if self.pin().is_some() {
            return;
        }
        self.draft_root = Some(text);
        self.refusal = None;
        self.saved = false;
        self.moved = false;
        self.migrate.reset();
    }

    /// 落盘（走 `SettingStore`，写的是便携那份 `launcher.json`）。
    ///
    /// 返回 `Ok` 时调用方只需要打日志；拒绝原因已经进状态，界面下一帧就画出来。
    /// **生效值不重算**（纪律 3）。
    ///
    /// # Errors
    /// 没有可用的设置文件（[`Refusal::NoStorage`]）或 [`data_store::save_at`] 的任何一条拒绝。
    pub(crate) fn commit(&mut self) -> Result<Stored, Refusal> {
        let Some(exe) = data_store::exe_dir() else {
            self.commit_err(Refusal::NoStorage);
            return Err(Refusal::NoStorage);
        };
        let config = data_store::portable_config(&exe);
        self.commit_at(&config, &exe)
    }

    /// [`State::commit`] 的**可注入**版本：整条写盘 + 「要不要警告旧目录」的判定都在这里。
    ///
    /// 为什么要这一层（M488 r2 复审 P2-1）：判定那一行 `moved = old_home.is_some() && next_home != old_home`
    /// 曾经藏在不可注入的 `commit()` 里 ⇒ **没有任何用例能走到成功臂**，把它改成恒 `true` / 恒 `false`
    /// 都全绿（前者的后果是「原地保存也警告旧目录还在」，后者是 r1 那条 P2-1 原样复发）。
    ///
    /// # Errors
    /// 同 [`State::commit`]。
    pub(crate) fn commit_at(
        &mut self,
        config: &std::path::Path,
        exe_dir: &std::path::Path,
    ) -> Result<Stored, Refusal> {
        if self.snapshot.is_none() {
            self.commit_err(Refusal::NoStorage);
            return Err(Refusal::NoStorage);
        }
        let mode = self.mode();
        // 非 `custom` 档**不带根**：那两档不写根键（见 `data_store::save_at` 的表）。
        let root = match mode {
            DataMode::Custom => self.root_text().to_string(),
            DataMode::Portable | DataMode::Standard => String::new(),
        };
        match data_store::save_at(config, mode, &root) {
            Ok(stored) => {
                // 下次启动会落到哪个根：**只用来判断「要不要警告旧目录不会跟过去」**，不画成「现在生效」。
                let next_home = data_store::next_root(config, exe_dir, self.pin().as_deref())
                    .map(|root| root.launcher_home);
                let old_home = self
                    .snapshot
                    .as_ref()
                    .and_then(|snapshot| snapshot.effective.launcher_home.clone());
                let moved = old_home.is_some() && next_home != old_home;
                self.commit_ok(stored.clone(), moved);
                Ok(stored)
            }
            Err(refusal) => {
                self.commit_err(refusal.clone());
                Err(refusal)
            }
        }
    }

    /// 落盘成功（纪律 1：**清草稿**；纪律 3：生效值不重算，只换「文件里的选择」）。
    ///
    /// `moved` = 下次启动会落到**另一个**数据根（旧根里的实例与配置不会跟过去，回执要多说一句）。
    pub(crate) fn commit_ok(&mut self, stored: Stored, moved: bool) {
        if let Some(snapshot) = &mut self.snapshot {
            snapshot.stored = stored;
        }
        self.draft_mode = None;
        self.draft_root = None;
        self.refusal = None;
        self.saved = true;
        self.moved = moved;
        // 上一次的迁移计划 / 收据说的是上一次那份配置。
        self.migrate.reset();
    }

    /// 落盘被拒（草稿**留着**：用户要照着那句话改，不是让他重敲一遍）。
    pub(crate) fn commit_err(&mut self, refusal: Refusal) {
        self.refusal = Some(refusal);
        self.saved = false;
        self.moved = false;
    }

    /// 测试用：造一份「快照已就位、没有草稿」的状态（**不碰磁盘**，与 [`State::default`] 相反）。
    #[cfg(test)]
    pub(crate) fn with_snapshot(snapshot: Snapshot) -> Self {
        Self::of_snapshot(snapshot)
    }
}

/// 迁移那几个口（M490）：搬出去零行为变化，在这里只为行数（见 `migrate.rs`）。
mod migrate;

#[cfg(test)]
#[path = "data_state/tests.rs"]
mod tests;

// M501 的钉根只读守卫（`tests.rs` 已 380+ 行，加进去会贴到 400 行硬线）。
#[cfg(test)]
#[path = "data_state/tests_pinned.rs"]
mod pinned_tests;
