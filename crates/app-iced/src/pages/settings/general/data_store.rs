//! 「数据目录」一节的**真读写**（M488）：`core.data_mode` / `core.data_custom_root`。
//!
//! ## 写的是**哪一份** `launcher.json`（本节最容易读错的一处）
//!
//! **便携那份** `<exe 目录>/.ULL/config/launcher.json`——不是「当前数据根那份」。理由不在本文件
//! 的判断里，而在 presenter 早就定死的契约（`crates/presenter/src/settings_bridge.rs`，`setting_path`）：
//!
//! ```text
//! /// 一次设置写回该落到哪份 `launcher.json`：数据根四键（`DATA_ROOT_KEYS`，判据只留
//! /// `host::env` 那一份）→ 便携那份 `<exe>/.ULL/config/launcher.json`，启动解析读的就是它；
//! /// 其余键 → `env_config`（解析后数据根那份）。
//! ```
//!
//! 启动解析（`SettingsBridge::open` → `settings_bridge` 的 `settings_file` → `host::env::resolve_for`
//! → `request_from_config` 读便携那份）**只读**便携那份的 `core.*`。所以把 `core.data_mode` 写进
//! 「标准模式那份」的后果是：界面说改了、下次启动照旧（M216 ① 修的就是这个 bug：老代码在 Standard
//! 模式下把 `core.data_mode` 写进 `%APPDATA%/ULL/config/launcher.json`，于是切到 portable 后切不回来）。
//!
//! 落点由 [`portable_config`] 一处算：`unlucky_presenter::backend::config_path`（presenter 自己的
//! 公共入口，不在本文件手拼 `.ULL/config/launcher.json`）。
//!
//! ## 三行只读的值从哪来：**presenter 的公共只读口**（M491 的收口）
//!
//! 「启动器数据目录 / 游戏目录 / 生效模式」答的是「**本进程真正在用的那个根**」，而这个问题只有
//! 一个答案来源：presenter 的 `host::env`。本文件**不再自己拼请求、不再自己跑 `Resolver`**——
//! M488 那份 `request_of`（自读四键）+ 自己的 `Resolver` 已经删掉，因为它**看不见 `--data-dir`**：
//! 真启动走 `HostEnv::at_data_root(X)`，页面却按便携配置算，于是带钉根启动时页面说得跟真跑的不一样
//! （M488 与 M490 各自把这条登记在「没验」里，M491 就是来收这个洞的）。
//!
//! 两种入口都只是**换输入**，不是换实现：
//!
//! | 入口 | 三行只读从哪来 | 谁用 |
//! |---|---|---|
//! | [`read_process`] | `presenter::host::env::process_at(exe_dir, config)`（含 `--data-dir`） | 产品（`State::fresh`） |
//! | `read_at` | `presenter::host::env::resolve_for(exe_dir, config, pin)`（路径注入） | 用例（临时树） |
//!
//! **这一次运行真正在用的目录**与本进程之外的任何人算出来的可能不同（改了文件但没重启）：这正是
//! [`crate::pages::settings::general::data_state::State`] 只在本进程**第一次**取数时算一次、保存之后
//! **不重算**的原因——本节绝不假装「当场切了目录」。
//!
//! ## 诚实边界
//!
//! - **抓得住**：写哪一份文件、写哪两个键、非法根不落盘、三行只读跟着真值走、带 `--data-dir` 时三行
//!   只读报的是钉根（`the_pinned_config_is_what_the_rows_show` 那条用例）；
//! - **抓不住**：`--data-dir` 的命令行解析（app 侧）与 `Resolver` 内部的 `redirect.json` 跟随
//!   （那是 core 的用例）；本节只保证「页面问的是同一处」。

use std::path::{Path, PathBuf};

use unlucky_core::platform::data_dir::{DataMode, ResolvedData};
use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::schema::FileAccess;
use unlucky_core::setting::store::{SaveOutcome, SettingStore, SkipReason};

use unlucky_presenter::host::env;

use crate::pages::settings::ai::keys::SettingFailure;

/// 模式键 / 自定义根键（与 `presenter::host::env::DATA_ROOT_KEYS` 的前两格同名同义）。
pub(crate) const MODE_KEY: &str = "core.data_mode";
/// 自定义根键。
pub(crate) const ROOT_KEY: &str = "core.data_custom_root";

/// 便携那份 `config/launcher.json`（数据根四键的落点，也是启动解析读的那一份）。
///
/// 只有这一处知道「便携配置在哪」：`unlucky_presenter::backend::config_path` 是 presenter 的公共
/// 入口（`root` = exe 所在目录）。
#[must_use]
pub(crate) fn portable_config(exe_dir: &Path) -> PathBuf {
    unlucky_presenter::backend::config_path(exe_dir)
}

/// 本进程的可执行文件目录（`None` = 连自己的路径都读不到，这时不猜任何落点）。
#[must_use]
pub(crate) fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
}

/// 文件里**存着**的选择（用户点过的那一档 + 输入框里存下的那句原文）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stored {
    /// `core.data_mode`（缺键 = 便携，与启动解析同一条默认）。
    pub(crate) mode: DataMode,
    /// `core.data_custom_root` 原文（未 `trim`：用户存的是什么就画回什么）。
    pub(crate) root: String,
}

/// 三行只读（这一节画的就是它）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Effective {
    /// 生效模式。
    pub(crate) mode: DataMode,
    /// 启动器数据目录（`.ULL` 那一层）。
    pub(crate) launcher_home: Option<PathBuf>,
    /// 游戏目录（`.minecraft`）。
    pub(crate) game_home: Option<PathBuf>,
}

/// 一节要画的全部数据：存着的选择 + 本进程在用的根（三行只读是它的一种画法）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Snapshot {
    /// 文件里的选择。
    pub(crate) stored: Stored,
    /// 本进程**真正**在用的数据根（presenter 公共口的结果；`None` = 没解析出来）。
    pub(crate) root: Option<ResolvedData>,
    /// 三行只读（只决定这三行；保存不改它）。
    pub(crate) effective: Effective,
    /// 本进程的钉根（`--data-dir` 的值；`None` = 没钉，按便携配置解析）。
    pub(crate) pin: Option<PathBuf>,
}

/// **产品路径**：三行只读直接问 presenter 的进程口（含 `--data-dir`）。
///
/// `config` 只用来读文件里那两个键（chip 的选中态 + 输入框原文），不参与路径解析；`exe_dir` 是
/// **环境事实**（本进程的 exe 目录），交给 [`unlucky_presenter::host::env::process_at`]。
///
/// 钉根（`--data-dir`）**不由这里给**：它由 `App::new` 从命令行参数登记进 presenter（复审 P1）。
/// 于是产品与用例走的是**同一个函数**（`data_state::State::fresh` 与 `fresh_at` 都调它）：用例只是
/// 把两个路径换成临时树，pin 那一格永远来自同一个地方。
#[must_use]
pub(crate) fn read_process(config: &Path, exe_dir: &Path) -> Snapshot {
    let process = env::process_at(exe_dir, config);
    snapshot_of(config, process.data, process.pin)
}

/// **用例路径**：把 `pin` 也当参数注入（产品那条 `pin` 来自进程登记）。
///
/// `#[cfg(test)]`：**用例支撑，不是死码**。8 个调用点全在用例里（`data_store/tests.rs`、
/// `data_store/tests_guard.rs` 与 `data_state/tests.rs` 经由 `with_snapshot`），用途是同一件事——
/// 「给定钉根/给定文件，三行只读与迁移 from 就是那个根」的下游断言；「谁来当 pin」这件事由
/// `read_process` 的产品路径用例守着（r1 漏就漏在那一层）。
#[cfg(test)]
#[must_use]
pub(crate) fn read_at(config: &Path, exe_dir: &Path, pin: Option<&Path>) -> Snapshot {
    let root = env::resolve_for(exe_dir, config, pin);
    snapshot_of(config, root, pin.map(Path::to_path_buf))
}

fn snapshot_of(config: &Path, root: Option<ResolvedData>, pin: Option<PathBuf>) -> Snapshot {
    let stored = stored_at(config);
    Snapshot {
        effective: effective_of(root.as_ref(), stored.mode),
        stored,
        root,
        pin,
    }
}

/// 解析结果 → 三行只读。
///
/// 解析不出来（拿不到 exe 目录 / 自定义根不合法）时**照实**报文件里那一档 + 两个 `None`，
/// 界面显示「数据根没解析出来」——不猜一个目录。
fn effective_of(root: Option<&ResolvedData>, fallback: DataMode) -> Effective {
    match root {
        Some(data) => Effective {
            mode: data.mode,
            launcher_home: Some(data.launcher_home.clone()),
            game_home: Some(data.game_home.clone()),
        },
        None => Effective {
            mode: fallback,
            launcher_home: None,
            game_home: None,
        },
    }
}

/// **「下次启动会用哪个根」**：同一个公共口、同样的 `pin` 现算一次。
///
/// 两种用途都不画成「现在生效」：保存之后判「根会不会挪走」（`moved`），以及迁移计划的「到哪」。
/// 钉了根时它必然等于本进程那个根（文件里的 `core.*` 挪不动根）——那不是巧合，是 `--data-dir` 的语义。
#[must_use]
pub(crate) fn next_root(config: &Path, exe_dir: &Path, pin: Option<&Path>) -> Option<ResolvedData> {
    env::resolve_for(exe_dir, config, pin)
}

/// 只读文件里的两个键（保存后「读回来」也走这里）。
#[must_use]
pub(crate) fn stored_at(config: &Path) -> Stored {
    let store = SettingStore::load(config, launcher_schema());
    let doc = store.doc();
    Stored {
        mode: doc
            .effective_str(MODE_KEY)
            .and_then(DataMode::parse)
            // 缺键的默认值**跟随启动解析**（`DataDirRequest::default()` 是便携），不另立一套。
            .unwrap_or_default(),
        root: doc.effective_str(ROOT_KEY).unwrap_or_default().to_string(),
    }
}

/// 自定义根的本地校验（**写盘之前**跑：非法根一个字节都不落）。
///
/// 四条各自对应界面上一句话（见 `catalog/settings/general.rs` 的 `SettingsDataReasonRoot*`）：
/// 空 / 相对路径 / 不存在 / 不是目录。**不存在也拒**：`Resolver` 不检查存在性，于是「路径写错一个
/// 字母」会安静地在下次启动时创建一个新数据根——用户丢的是「我的实例在哪」。
///
/// # Errors
/// 四条之一（[`Refusal`] 的前四个变体）。
pub(crate) fn check_root(root: &str) -> Result<PathBuf, Refusal> {
    let trimmed = root.trim();
    if trimmed.is_empty() {
        return Err(Refusal::RootEmpty);
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() {
        return Err(Refusal::RootRelative);
    }
    if !path.exists() {
        return Err(Refusal::RootMissing);
    }
    if !path.is_dir() {
        return Err(Refusal::RootNotDir);
    }
    Ok(path)
}

/// 写盘失败的原因：**每一条都能让用户照着改**。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// 这一次运行没有可用的设置文件（连 exe 目录都读不到）。
    NoStorage,
    /// 自定义模式下根目录是空的。
    RootEmpty,
    /// 根目录不是绝对路径（`Resolver` 会拒，界面上先拒）。
    RootRelative,
    /// 那个路径上什么都没有。
    RootMissing,
    /// 那个路径是个文件，不是目录。
    RootNotDir,
    /// 设置文件层面拒绝（只读 / 不可信 / 没有改动）：有**共用句子**（`SettingsJavaSkip*`）。
    Skip(SkipReason),
    /// 设置层交出来的失败：**码 + core 原文 + args**（`SettingFailure`），句子按语言现求。
    ///
    /// 为什么不是 `String`（M488 复审 P2-6）：core 的 `Display` 是**中文**（`文件只读，拒绝保存: …`），
    /// 英文界面上原样冒出中文——那正是 M484~M486 三连在清的那类回归。走 `ai/keys.rs` 那张码表
    /// （M484 建的，MCP 令牌行也用它）才是「同一个文件层面事实说同一句话」的唯一落点。
    Setting(SettingFailure),
}

/// 写两键，返回**落盘后从磁盘读回来**的选择。
///
/// 写什么由模式决定：
///
/// | 模式 | 写 `core.data_mode` | 写 `core.data_custom_root` |
/// |---|---|---|
/// | `portable` / `standard` | 写 | **不写**（保留用户原来的自定义根；输入框此时是禁用态，值也不会变） |
/// | `custom` | 写 | 写（先过 [`check_root`]） |
///
/// 只认 [`SaveOutcome::Saved`]：`Skipped` 三档一律当失败往上抛（「界面说已保存、重启回旧值」是
/// 本页最不该出现的一句话，与 `java/store.rs` 同一条口径）。
///
/// # Errors
/// 自定义根不合法（[`Refusal`] 前四个）、文件层面拒绝（[`Refusal::Skip`]）或设置层拒绝
/// （[`Refusal::Setting`]：码 + 参数，句子按语言现求）。
pub(crate) fn save_at(config: &Path, mode: DataMode, root: &str) -> Result<Stored, Refusal> {
    let root_path = match mode {
        DataMode::Custom => Some(check_root(root)?),
        DataMode::Portable | DataMode::Standard => None,
    };
    let mut store = SettingStore::load(config, launcher_schema());
    // **先看这个文件能不能写**（M488 复审 P2-6）：`set` 在只读 / 不可信文件上会先返回
    // `SettingError`（core 的中文 `Display`），而「只读」这件事有**共用句子**（`SettingsJavaSkip*`）。
    // 不先拦，用户看到的是 `未保存：文件只读，拒绝保存: …` 被塞进码通道，英文界面冒中文。
    match store.access() {
        FileAccess::ReadWrite => {}
        FileAccess::ReadOnly => return Err(Refusal::Skip(SkipReason::ReadOnly)),
        FileAccess::Unreadable => return Err(Refusal::Skip(SkipReason::Unreadable)),
    }
    store
        .set(MODE_KEY, mode.as_str().to_string().into())
        .map_err(|error| Refusal::Setting(SettingFailure::from(&error)))?;
    if let Some(path) = root_path {
        store
            .set(ROOT_KEY, path.display().to_string().into())
            .map_err(|error| Refusal::Setting(SettingFailure::from(&error)))?;
    }
    match store.save() {
        Ok(SaveOutcome::Saved(_)) => Ok(stored_at(config)),
        Ok(SaveOutcome::Skipped(reason)) => Err(Refusal::Skip(reason)),
        Err(error) => Err(Refusal::Setting(SettingFailure::from(&error))),
    }
}

/// 临时树夹具（三个测试文件共用：两个 store 用例文件 + `data_state/tests.rs`）。
#[cfg(test)]
#[path = "data_store/fixture.rs"]
pub(crate) mod fixture;

#[cfg(test)]
#[path = "data_store/tests.rs"]
mod tests;

// M488 r1 复审的三条（文件层面 / 环境层面）单开一个文件：`data_store/tests.rs` 加完它们 436 行。
#[cfg(test)]
#[path = "data_store/tests_guard.rs"]
mod guard_tests;
