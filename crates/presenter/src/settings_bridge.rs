//! 设置持久化桥：把 UI 偏好落到 `core::setting` 的 schema 文件里，并支持**外部热改热切**。
//!
//! 三条纪律（`DevDocs/SubAgentsTalk/app-DTO通道约定.md` §6 / AGENTS §6）：
//!
//! 1. **不另立配置文件**：读写的就是 `ull config set/get` 与 AI `set_config` 用的那一份
//!    `<data root>/config/launcher.json`（`core::platform::data_dir` 解析数据根、`layout` 给路径）；
//! 2. **不自己拼 JSON**：一律过 `core::setting::store::SettingStore`（schema 校验 + 原子写）；
//! 3. **不 import 领域类型**：跨边界只看「键名 + 取值」，领域模型留在 core。
//!
//! 热切：文件 `mtime` 变了就整份重读（AI / CLI 改完下一拍即生效），见 [`SettingsBridge::reload_if_changed`]。
//!
//! # 一次运行**一份**设置文件（M507）
//!
//! 桥、`HostEnv::launcher_config()`、`setting_path` 普通键落点三者逐字同源（表在 `settings_file`）。
//! 钉根（`--data-dir X`）+ 绝对路径 `core.launcher_home = Y` 时生效的是 `Y/config/launcher.json`
//! （覆盖键在钉根下照样生效，见 `crate::host::env::at_root`）；X 那份只剩引导配置的角色。
//! 不变量是**设置跟着「生效的那个家」走**，不是「谁都不丢」：升级/撤掉覆盖时旧家里的
//! `appearance.*` / `ui.*` 会一次性回到出厂值，但不会再有「主题在 X、其余在 Y」的半份状态。
//! 不做一次性搬家：那要再配一套「已经搬过」的收据，代价大于收益（详见 M507）。

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;
use unlucky_core::platform::layout::{LauncherLayout, LAUNCHER_HOME_DIR};
use unlucky_core::setting::appearance::Appearance;
use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::store::SettingStore;

use crate::prefs::{AppearanceBase, AppearancePrefs, ThemeMode};

#[path = "settings_bridge/write.rs"]
mod write;

pub(crate) use write::Edit;

/// 一次设置写回该落到哪份 `launcher.json`。
///
/// | 键 | 落点 | 为什么 |
/// |---|---|---|
/// | 数据根四键（`DATA_ROOT_KEYS`，判据只留 `host::env` 那一份） | **下一次启动解析会打开的那份便携配置**：钉了根（`--data-dir X`）就是 `X/.ULL/config/launcher.json`，否则 `<exe>/.ULL/config/launcher.json` | 启动解析只从这一份读 `core.*` |
/// | 其余键 | `env_config`（解析后数据根那份） | 运行期读的就是它，**也就是桥开的那一份**（M507） |
///
/// 两种落点合起来才是「一次运行有几份文件」，而**份数按情形不同**（三格，别压成两格）：
///
/// | 情形 | 份数 | 那几份是谁 |
/// |---|---|---|
/// | 无钉根 + 便携 | **1** | 引导配置 = 解析后那份（`portable_config_path(<exe>)` 就是 `layout().launcher_config()`） |
/// | 钉根 + 无覆盖 | **1** | `<pin>/.ULL/config/launcher.json`：解析后 `launcher_home` 就是 `<pin>/.ULL` ⇒ 两格同一条路径（M498 的用例第一句断言的就是这个相等） |
/// | 无钉根 + 标准 / 自定义；钉根 + 覆盖键 | **2** | 一份**引导配置**（只装 `core.*` 四键）+ 一份**设置文件**（其余键，含 `appearance.*` / `ui.*`） |
///
/// 第三格那一份**设置文件**的定义见 `settings_file`；桥开的就是它（M507）。
///
/// **写侧与读侧同源就是这一个函数**（M216 ①）：老代码在 Standard 模式下把 `core.data_mode`
/// 写进 `%APPDATA%/ULL/config/launcher.json`，而下次启动只读 `<exe>/.ULL/…` 里的旧值 ⇒
/// 切到 portable 后切不回来。CLI 的 `Ctx::setting_path_for` 早就是这个契约；`pin` / `exe_dir`
/// 都给不出来时退回 `env_config`（不 panic、不丢写）。
///
/// **`pin` 那一格是 M498 修的**：钉根运行**只读** `<pin>/.ULL/config/launcher.json`
/// （[`crate::host::env::resolve_for`] 的 `pin` 分支，`portable_data` 也只从这一份取
/// `launcher_home` / `game_home` 两个覆盖键），而老实现把四键一律写向 `<exe>/.ULL/…`——那份
/// 这一次运行**没有任何人读**，于是「已保存」之后下次启动照旧。
///
/// `pin` **不是**从路径形状反推的（M491 r1 复审 P1：`<R>/.ULL/config/launcher.json` 对
/// `--data-dir R`、custom 根 `R`、`redirect.json` 的目标三者都成立）：它只来自
/// [`crate::host::env::process_pin`]，而那个值只由 `App::new` 从命令行参数登记。
#[must_use]
pub(crate) fn setting_path(
    env_config: &Path,
    exe_dir: Option<&Path>,
    pin: Option<&Path>,
    key: &str,
) -> PathBuf {
    if !crate::host::env::DATA_ROOT_KEYS.contains(&key) {
        return env_config.to_path_buf();
    }
    match pin.or(exe_dir) {
        Some(root) => crate::host::env::portable_config_path(root),
        None => env_config.to_path_buf(),
    }
}

/// 设置文件桥（一个进程一份）。
#[derive(Debug)]
pub struct SettingsBridge {
    /// `config/launcher.json`；`None` = 数据根解析不出来（内存态运行，不落盘）
    pub(super) path: Option<PathBuf>,
    /// 设置文档（schema 校验 + 原子写的唯一入口）
    pub(super) store: Option<SettingStore>,
    /// 上次读/写之后的文件 `mtime`（热切探测用）
    pub(super) last_mtime: Option<SystemTime>,
}

impl SettingsBridge {
    /// 按三模式数据根打开真实配置文件（启动时调用一次）。
    ///
    /// 落点见 `settings_file`：**本进程真在用的那一份**（钉了根就是钉根那份，见那里的表）。
    #[must_use]
    pub fn open() -> Self {
        match crate::host::env::exe_dir() {
            Some(exe_dir) => Self::with_settings_path(settings_file(
                &exe_dir,
                crate::host::env::process_pin().as_deref(),
            )),
            None => Self::memory_only(),
        }
    }

    /// 指定路径打开（测试与特殊数据根用）。
    ///
    /// **这里不登记钉根**（M491 r2 / 复审 P1）：桥的配置路径**不能**当「是不是 `--data-dir`」的判据
    /// ——`<R>/.ULL/config/launcher.json` 这条形状同时对 `--data-dir R`、custom 模式的根 `R`、
    /// `redirect.json` 的目标成立。钉根只由命令行参数回答，登记在 `App::new`
    /// （`crate::host::env::record_pin`）。
    ///
    /// **M507**：给进来的路径若是**本进程钉根**的引导配置（`App::new` 的
    /// `with_path(config_path(root))` 正是这一个），改开**解析后**那份——见 `rehomed_pinned`。
    /// 其余一切路径逐字照开（无钉根的三档、全部单测都走这一格，行为零变化）。
    #[must_use]
    pub fn with_path(path: impl Into<PathBuf>) -> Self {
        Self::with_settings_path(rehomed_pinned(path.into()))
    }

    /// [`SettingsBridge::with_path`] 与 [`SettingsBridge::open`] 的**唯一落盘构造**（不再改道）。
    fn with_settings_path(path: PathBuf) -> Self {
        let store = SettingStore::load(&path, launcher_schema());
        let last_mtime = mtime(&path);
        Self {
            path: Some(path),
            store: Some(store),
            last_mtime,
        }
    }

    /// 不落盘（数据根解析失败 / 单测）。
    #[must_use]
    pub fn memory_only() -> Self {
        Self {
            path: None,
            store: None,
            last_mtime: None,
        }
    }

    /// 配置文件路径（诊断/日志用）。
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// 当前生效的外观配置与主题模式。
    #[must_use]
    pub fn load(&self) -> (AppearancePrefs, ThemeMode) {
        let Some(store) = &self.store else {
            return (AppearancePrefs::factory(), ThemeMode::Auto);
        };
        let appearance = Appearance::from_store(store);
        let theme = ThemeMode::from_key_value(&appearance.theme_mode);
        (
            AppearancePrefs {
                bg_image_enabled: appearance.bg_image_enabled,
                bg_image: appearance.bg_image,
                bg_fill: appearance.bg_fill,
                bg_dim: appearance.bg_dim as f32,
                panel_alpha: appearance.panel_alpha as f32,
                glass: appearance.glass,
                accent_color: appearance.accent_color,
            },
            theme,
        )
    }

    /// 外观**下层**的只读快照（D36·D37·D38 · M116）：整窗 α / 标题栏三态 / 配色来源档 /
    /// 窗口圆角策略（`AppearanceBase` 的**四个**字段）。
    ///
    /// 为什么不并进 [`SettingsBridge::load`] 的返回值：那个结构体（`AppearancePrefs`）是
    /// **UI 写入用**的（每个字段都会被 `persist` 回写），而这**四个**键**只读不写**——
    /// 落盘走 core 的 `Appearance::write`。并进去会让每个 `AppearancePrefs` 构造点都要补字段，
    /// 还会让「这四项只读」这件事在类型上消失。
    ///
    /// UI 侧（`crates/app-iced`）拿它读启动值：`app-iced` 不直接依赖 `unlucky-core`，
    /// 所以「把 core 的 `SettingDocument` 翻译成只读快照」这一步必须留在本 crate。
    #[must_use]
    pub fn load_base(&self) -> AppearanceBase {
        match &self.store {
            Some(store) => AppearanceBase::from_document(store.doc()),
            None => AppearanceBase::factory(),
        }
    }

    /// 左侧导航轨的折叠档（**M300**）：`UiPrefs::nav_collapsed` 的**唯一读入口**。
    ///
    /// `ui.*` 这一族偏好此前**全部只在内存里**（见 `prefs.rs` 模块文档的「其余 UI 偏好键仍只在
    /// 内存里」）——M300 起那句对 `nav_collapsed` 不再成立：它在 core 的 schema 里登记了
    /// （`ui.nav.collapsed`）、在这里读、在 [`SettingsBridge::persist_nav_collapsed`] 写。
    ///
    /// 缺键 / 值被手改成非布尔 → **`false`（展开）**：出厂态是展开，坏配置不许把用户关进图标条。
    #[must_use]
    pub fn load_nav_collapsed(&self) -> bool {
        self.store
            .as_ref()
            .and_then(|store| {
                store
                    .doc()
                    .effective_bool(crate::prefs::keys::NAV_COLLAPSED)
            })
            .unwrap_or(false)
    }

    /// 写回左侧导航轨的折叠档（**M300**）。返回 `true` = 磁盘上真的有新内容。
    ///
    /// 走 `SettingsBridge::write_with`（唯一写入口：现读 → 改 → 落盘 → 刷 mtime），于是
    /// 「刚存完 AI 配置就点折叠」不会把 `ai.*` 连密钥一起抹掉（M174 两轮复审的教训）。
    /// 值没变时返回 `Edit::Unchanged`：重复点同一个档位不该产生一次写盘 + `mtime` 抖动。
    pub fn persist_nav_collapsed(&mut self, collapsed: bool) -> bool {
        self.write_with(|store| {
            if store
                .doc()
                .effective_bool(crate::prefs::keys::NAV_COLLAPSED)
                == Some(collapsed)
            {
                return Edit::Unchanged;
            }
            match store.set(crate::prefs::keys::NAV_COLLAPSED, Value::from(collapsed)) {
                Ok(()) => Edit::Changed,
                Err(_) => Edit::Rejected,
            }
        })
        .is_saved()
    }

    /// 四个「档位」偏好键的**唯一读入口**（**M383**）：`ui.ai.collapsed` /
    /// `ui.instances.tile_size` / `ui.instances.view` / `ui.download.category`。
    ///
    /// 与 [`SettingsBridge::load_nav_collapsed`] 同一条纪律：缺键 / 值被手改成词表外的串 →
    /// **出厂值**（老配置不许把界面锁在一个认不出的档位上）。值的翻译与词表在
    /// [`crate::prefs::UiKeys`] 那一卷里（`prefs/ui_keys.rs`），本函数只负责「现读一份文档」。
    ///
    /// 内存态桥（数据根解析不出来）→ 出厂值。
    #[must_use]
    pub fn load_ui_keys(&self) -> crate::prefs::UiKeys {
        match &self.store {
            Some(store) => crate::prefs::UiKeys::from_document(store.doc()),
            None => crate::prefs::UiKeys::default(),
        }
    }

    /// 写回四个档位键（**M383**）。返回 `true` = 磁盘上真的有新内容。
    ///
    /// 走 `SettingsBridge::write_with`（唯一写入口：现读 → 改 → 落盘 → 刷 mtime），于是
    /// 「刚存完 AI 配置就切磁贴尺寸」不会把 `ai.*` 连密钥一起抹掉（M174 两轮复审的教训）。
    /// 值没变时返回 `false`：重复点同一个档位不该产生一次写盘 + `mtime` 抖动。
    pub fn persist_ui_keys(&mut self, keys: &crate::prefs::UiKeys) -> bool {
        self.write_with(|store| {
            if crate::prefs::UiKeys::from_document(store.doc()) == *keys {
                return Edit::Unchanged;
            }
            match keys.write_to(store) {
                Ok(()) => Edit::Changed,
                Err(_) => Edit::Rejected,
            }
        })
        .is_saved()
    }

    /// 落盘（失败静默——配置写不进去不该把 UI 卡住，诊断走日志）。
    ///
    /// **写走 `SettingsBridge::write_with`**（M174 r1/r2 复审）：本桥的 store 是长生命的
    /// （启动时 load 一次），而 `SettingStore::save` 是**整份文档**落盘。不先重读就会拿「≤1 秒前
    /// 的旧快照」整体覆盖文件：用户刚存下的 `ai.base_url` / `ai.model` / `ai.api_key` 会在下一秒
    /// 被外观写回抹掉。现在「现读」这一步收在唯一写入口里，本函数只管改哪些键。
    pub fn persist(&mut self, appearance: &AppearancePrefs, theme: ThemeMode) {
        let _ = self.write_with(|store| {
            let mut snapshot = Appearance::from_store(store);
            snapshot.theme_mode = theme.as_str().to_owned();
            snapshot.bg_image_enabled = appearance.bg_image_enabled;
            snapshot.bg_image = appearance.bg_image.clone();
            snapshot.bg_fill = appearance.bg_fill;
            snapshot.bg_dim = f64::from(appearance.bg_dim);
            snapshot.panel_alpha = f64::from(appearance.panel_alpha);
            snapshot.glass = appearance.glass;
            snapshot.accent_color = appearance.accent_color.clone();
            if snapshot.write(store).is_err() {
                return Edit::Rejected;
            }
            Edit::Changed
        });
    }

    /// 文件被外部（AI / `ull config set`）改过就重读；返回新的生效值。
    ///
    /// `mtime` 采样不到（某些文件系统精度/权限）时返回 `None`，退化为「只在启动时读一次」。
    pub fn reload_if_changed(&mut self) -> Option<(AppearancePrefs, ThemeMode)> {
        let path = self.path.clone()?;
        let current = mtime(&path);
        if current.is_none() || current == self.last_mtime {
            return None;
        }
        self.last_mtime = current;
        let store = self.store.as_mut()?;
        store.reload();
        Some(self.load())
    }
}

/// 本进程的**设置文件**：数据根解析之后那一份 `config/launcher.json`。
///
/// 与 CLI 同一套语义：先读便携目录那份 `launcher.json` 的 `core.*`（数据根决定键），
/// 再交 `Resolver` 解析（含 `redirect.json` 跟随）。任何一步失败都退回内存态。
///
/// **M216 ①**：读这一步不再自带一份实现，直接用 `crate::host::env::request_from_portable`
/// ——`HostEnv::resolve` 与 [`setting_path`] 读的也是它，于是「启动读到的」与「设置页写回的」
/// 是同一份文件、同一段解析（presenter 侧原先两份逐字拷贝，现合一处）。
///
/// **M491 / M507**：解析本身只剩一处（[`crate::host::env::resolve_for`]），**出口也只剩一个**
/// ——`ResolvedData::layout().launcher_config()`。这一行就是「一次运行一份设置文件」的判据：
/// 它与 `HostEnv::launcher_config()`、`host::settings::set` 写普通键的落点**逐字相同**：
///
/// | 情形 | 生效启动器目录 | 本函数答的（= `launcher_config()`） |
/// |---|---|---|
/// | 无钉根 + 便携（默认） | `<exe>/.ULL` | `<exe>/.ULL/config/launcher.json` |
/// | 无钉根 + 标准 | `%APPDATA%/ULL` | `%APPDATA%/ULL/config/launcher.json` |
/// | 无钉根 + 自定义 | `<R>/.ULL` | `<R>/.ULL/config/launcher.json` |
/// | 钉根 + 无覆盖 | `<pin>/.ULL` | `<pin>/.ULL/config/launcher.json` |
/// | 钉根 + `core.launcher_home=Y` | `Y` | `Y/config/launcher.json` |
///
/// 最后一格是 M507 修的洞：`--data-dir X` 且 X 的引导配置把启动器目录指到 Y 时，桥原先仍对着
/// `X/.ULL/config/launcher.json` 开（`App::new` 的 `with_path(config_path(root))`），于是
/// `appearance.*` / `ui.*` 落在 X、其余设置在 Y ⇒ 一次运行两份设置文件（日志目录与自更新缓存
/// 也跟着桥的路径反推，一并指进 X）。
fn settings_file(exe_dir: &Path, pin: Option<&Path>) -> PathBuf {
    let portable = crate::host::env::portable_config_path(exe_dir);
    match crate::host::env::resolve_for(exe_dir, &portable, pin) {
        Some(resolved) => resolved.layout().launcher_config(),
        // 连 exe 目录都解析不了（极端情况）：仍旧用便携落点，至少设置能存下来
        None => portable,
    }
}

/// 本进程设置桥实际使用的数据根（`launcher_home`）——GUI 启动取数据根锁就用它。
///
/// 与 `settings_file` **同一条解析**（`crate::host::env::resolve_for`）：成功 → 解析结果的
/// `launcher_home`；失败 → `settings_file` 的便携回退落点 `<exe>/.ULL/config/launcher.json`
/// 的父目录（即 `<exe>/.ULL`）。两者必须永远一致，否则锁保护的不是桥真正会写的那棵树
/// （M662 r1 P2-2：解析失败时桥会回退写 `<exe>/.ULL`，启动侧不能静默跳过取锁）。
///
/// `pin` 与 [`SettingsBridge::open`] 用的 `process_pin()` 同义；启动早期（`record_pin` 之前）
/// 调用方要显式传入 `--data-dir`。
#[must_use]
pub fn launcher_home_for(exe_dir: &Path, pin: Option<&Path>) -> PathBuf {
    let portable = crate::host::env::portable_config_path(exe_dir);
    match crate::host::env::resolve_for(exe_dir, &portable, pin) {
        Some(resolved) => resolved.launcher_home,
        // 与 `settings_file` 的 `None => portable` 同一棵树；家目录从布局 API 取，
        // 不按 `<config 路径>.parent().parent()` 反推（布局常量变化会静默漂移）。
        None => LauncherLayout::new(exe_dir.join(LAUNCHER_HOME_DIR))
            .home()
            .to_path_buf(),
    }
}

/// **钉根那一格的回代**：`path` 与**本进程钉根**的引导配置逐字相同 ⇒ 换成解析后那份（M507）。
///
/// 判据是**回代**（`portable_config_path(pin) == path`），不是「长得像便携配置」——形状判据会把
/// custom 模式的根 `<R>/.ULL` 也认成钉根（M491 r1 复审 P1 的教训见 `host::env` 的模块文档）。
/// 没有钉根时（三档正常启动、全部单测）这里原样返回：**非钉根零变化**不是口号，是这一句。
///
/// 为什么改道的方向是「桥跟 `launcher_config()`」而不是反过来（把 `launcher_config()` 拉回钉根）：
/// 钉根下 `core.launcher_home` 覆盖**照样生效**是刻意的、有用例守着的语义
/// （`host::env::tests::the_pinned_port_is_the_real_boot_resolution`、`host::env::at_root` 的文档
/// ——演示根常靠它把目录指到既有真数据上）。把它收掉会连带搬走 `logs/`、`cache/`、`profiles.json`，
/// 那是**启动语义**的改动，不是本缺陷的修法。
fn rehomed_pinned(path: PathBuf) -> PathBuf {
    let Some(pin) = crate::host::env::process_pin() else {
        return path;
    };
    if crate::host::env::portable_config_path(&pin) != path {
        return path;
    }
    // 钉了根时 `resolve_for` 的两个入参都不参与（`portable_data` 只读根下那份配置）。
    match crate::host::env::resolve_for(&path, &path, Some(&pin)) {
        Some(resolved) => resolved.layout().launcher_config(),
        None => path,
    }
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}
#[cfg(test)]
#[path = "settings_bridge/tests.rs"]
mod tests;
// M507：钉根 + 覆盖键那一格的用例族（碰进程级 `record_pin`，与上面那份注入式用例分开）。
#[cfg(test)]
#[path = "settings_bridge/pinned_tests.rs"]
mod pinned_tests;
