//! host 的环境快照：一份 `ResolvedData` + 由其派生的布局视图。
//!
//! app 自己不解析三模式数据根（那是 `core::platform::data_dir` 的活）；这里只做两件事：
//! ①按「exe 同级便携 `launcher.json` 的 `core.*` 四键」拼请求；②把解析结果与
//! `Platform` / `DataMode` 打成一个可克隆的结构，交给后台线程。
//!
//! 截图/演示通道用 [`HostEnv::at_root`] 直接钉一个根（`<root>/.ULL` + `<root>/.minecraft`）。
//!
//! # 「本进程真正在用的数据根」只有一个出口（M491）
//!
//! 这条洞被 M488 与 M490 各报过一次：设置页的三行只读与迁移的 from/to 当时**自带一份解析**
//! （自己读 `core.*` 四键 + 自己跑 `Resolver`），于是 `--data-dir X` 启动时页面说得跟真跑的不一样
//! ——真启动走 [`HostEnv::at_data_root`]（= `portable_data`），而页面那条**看不见** `--data-dir`。
//!
//! 现在只有三个出口，别处一律调它们：
//!
//! | 出口 | 干什么 | 谁用 |
//! |---|---|---|
//! | [`resolve_for`] | **唯一的解析**：`pin`（`--data-dir`）+ 便携配置 → `ResolvedData` | 启动链（[`HostEnv::resolve`] / [`HostEnv::at_data_root`] / `SettingsBridge::open`）与页面层 |
//! | [`process_at`] | 本进程**已经**在用的那份：`data`（含 `--data-dir`）+ `pin` | 设置页「数据目录」一节（三行只读 + 迁移 from/to） |
//! | [`record_pin`] | 把 `--data-dir` 的落点登记进进程（**唯一来源是命令行参数**，一次为准） | `App::new`（`app/state/construct.rs`） |
//!
//! **唯一真相是 `ResolvedData` 本身**（core 的类型）。`request_from_portable` 只给「请求」，
//! 不给「结果」；拿请求再喂一遍 `Resolver` 得到的是第二份结果——页面层那份已删（M491）。
//!
//! `pin` **不许**由路径形状反推（r1 复审 P1）：`<R>/.ULL/config/launcher.json` 这条形状同时对
//! `--data-dir R`、custom 模式的根 `R`、`redirect.json` 的目标三者成立，按形状猜会把后两者误当成
//! 命令行的钉根，于是 custom 用户的三行只读画成便携、`moved` 恒假（M490 的迁移在默认路径上死掉）。
//!
//! 钉根为什么登记在**建桥**那一拍、而不是 `HostEnv`：`App::new` 先建桥（`config_path(root)`）再建
//! 后端，出图通道是 mock 后端、根本不建 `HostEnv`，但**一定**建桥——只记在 `HostEnv` 里的话，
//! `--data-dir X --screenshot` 那种跑法就没有钉根了。**注意：理由是「建桥只比登记晚一行」，不是
//! 「桥的配置路径能反推出钉根」**——那条形状判据正是 r1 被打回的东西（`<R>/.ULL` 对 custom 根也成立），
//! 登记只能来自命令行参数（[`record_pin`]）。

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use unlucky_core::game::GameLayout;
use unlucky_core::platform::data_dir::{DataDirRequest, DataMode, ResolvedData, Resolver};
use unlucky_core::platform::layout::LauncherLayout;
use unlucky_core::platform::paths::Platform;
use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::store::SettingStore;

/// 数据根决定键（与 CLI 的 `DATA_ROOT_KEYS` 同源同义）。
pub(crate) const DATA_ROOT_KEYS: [&str; 4] = [
    "core.data_mode",
    "core.data_custom_root",
    "core.launcher_home",
    "core.game_home",
];

/// 本进程的钉根（`--data-dir` 的落点）。**只登记一次**：一个进程一个数据根。
///
/// 用 `Mutex<Option<_>>` 而不是 `OnceLock`：r1 复审 P2-2 要的是「登记只有一个来源」，而
/// `OnceLock` 让「谁先写谁赢」这件事在用例里变成顺序相关的隐藏状态；`Mutex` 至少让 [`record_pin`]
/// 能把「已经钉过」当成返回值说出来。
static PINNED: Mutex<Option<PathBuf>> = Mutex::new(None);

/// 用例里碰 [`PINNED`] 的互斥闸：登记 / 复位是**进程级**状态，两条用例同时持有就会互相看见对方的根
/// （一条刚 `record_pin`、另一条正断言 `process_pin().is_none()` ⇒ 随机红）。产品一个进程只登记一次、
/// 从不复位，所以这块整片挂在 `cfg(test)` 上。
#[cfg(test)]
pub(crate) static PIN_TEST_LOCK: Mutex<()> = Mutex::new(());

/// host 运行期需要的一切路径/平台信息（可克隆进线程）。
#[derive(Debug, Clone)]
pub struct HostEnv {
    /// 数据根解析结果
    pub data: ResolvedData,
    /// `.ULL/` 布局
    pub layout: LauncherLayout,
    /// `.minecraft/` 布局（**配置的这个根**；多根发现的判据在 `game/roots.rs`）
    pub game: GameLayout,
    /// 平台
    pub platform: Platform,
    /// 官方启动器的标准游戏目录（`paths::standard_game_home`）：规则①。`None` = 不去发现
    /// （[`HostEnv::at_root`] 的截图/演示/用例通道：钉了根就不该把用户真实的 `%APPDATA%\.minecraft`
    /// 也读进来）。生产路径由 [`HostEnv::from_data`] 填。
    pub standard_game: Option<PathBuf>,
    /// 规则②③发现的额外候选根（`game/discovery.rs`）；`at_root` 清空 = 不做发现。
    pub discovered_games: Vec<PathBuf>,
}

impl HostEnv {
    /// 按便携目录的 `core.*` 解析真实数据根；解析不出来返回 `None`（host 退回 mock）。
    pub fn resolve() -> Option<Self> {
        let exe_dir = exe_dir()?;
        let data = resolve_process(&exe_dir, None)?;
        Some(Self::from_data(data))
    }

    /// **钉根但照常做多根发现**：`--data-dir`（生产通道）与 [`HostEnv::at_root`] 同一个落点，
    /// 差别只有一格——`standard_game` 保留（用户钉的是数据根，不是「别看官方启动器」）。
    ///
    /// 为什么两个入口必须分开（M274 r1 复审 P2-2）：`--data-dir` 是**产品**开关，之前它走
    /// [`HostEnv::at_root`]，于是用户一钉数据根就永久静默看不到官方启动器里的实例。而
    /// [`HostEnv::at_root`] 还被截图 / 演示 / 七十多处用例用着，那些地方**必须**确定性
    /// （不能因为开发机上装了官方启动器就让用例结果变），所以它继续不填 `standard_game`。
    ///
    /// 与 [`resolve_for`] 的关系：这里就是 `resolve_for(_, _, Some(root))` 的落地版本（同一个
    /// `portable_data`），所以页面层拿到的三行只读与真启动**物理上同源**。
    pub fn at_data_root(root: impl AsRef<Path>) -> Self {
        Self::from_data(portable_data(root.as_ref()))
    }

    /// 直接钉一个根：`<root>/.ULL` + `<root>/.minecraft`。
    ///
    /// **给谁用**：截图 / 演示 / 单元测试——凡是「结果必须与这台机器上装没装官方启动器无关」的地方。
    /// **生产路径不要用这个**：产品里钉数据根（`--data-dir`）走 [`HostEnv::at_data_root`]，
    /// 那条会照常发现官方启动器里的实例；用错这里，用户会**静默**看不到官方实例（M274 r1 复审 P2-2）。
    ///
    /// 根下已有 `config/launcher.json` 时**尊重其中的 `core.game_home` / `core.launcher_home`**：
    /// 演示根常用它把游戏目录指到既有真数据上（避免复制几 GB 的 assets/libraries）。
    ///
    /// 生产钉根（`--data-dir`）走的是同一条：[`HostEnv::at_data_root`] 也尊重这两个覆盖键。于是
    /// `launcher_home` 被指到别处时，**设置文件也跟着去那边**（`<launcher_home>/config/launcher.json`，
    /// [`HostEnv::launcher_config`]），而 `<root>/.ULL/config/launcher.json` 只剩引导配置的角色
    /// （装 `core.*` 四键）。设置桥按解析结果开文件，不是按钉根拼路径——M507 修的就是那一格。
    ///
    /// 实现上**委托**给 `at_data_root` 再关掉发现（不是复制一份构造）：两个入口的落点/模式因此
    /// 物理上不可能漂开。
    pub fn at_root(root: impl AsRef<Path>) -> Self {
        let mut env = Self::at_data_root(root);
        // 钉一个根的**测试/截图**通道不做多根发现：见 `standard_game` / `discovered_games` 的文档。
        env.standard_game = None;
        env.discovered_games.clear();
        env
    }

    /// 由解析结果建环境。
    ///
    /// **顺带做一件有副作用的事**：把本进程的日志目录登记给 `launch::launcher_log`（M188）。
    /// 这是**启动早期那几行诊断**能落到 `<.ULL>/logs/launcher.log` 的唯一时机——app 层在
    /// presenter 打开之前就在打 `[probe]` / `[font]` / `[theme]`，那些行先被 core 缓冲
    /// （上限 200 行），到这里一次刷出。此前只有「启动一次游戏」或「导出诊断包」才登记，
    /// 于是「双击 → 启动 → 崩」的进程根本不产生 launcher.log——正是用户投诉的那一半。
    pub fn from_data(data: ResolvedData) -> Self {
        let layout = data.layout();
        unlucky_core::launch::launcher_log::set_dir(layout.logs());
        let platform = Platform::current();
        let standard_game = unlucky_core::platform::paths::standard_game_home(
            platform,
            &unlucky_core::platform::paths::ProcessEnv,
        );
        let discovered_games =
            super::game::discovery::discover(&data.game_home, exe_dir().as_deref());
        Self {
            layout,
            game: GameLayout::new(data.game_home.clone()),
            platform,
            standard_game,
            discovered_games,
            data,
        }
    }

    /// `config/launcher.json` 路径——**本进程的设置文件**（M507）。
    ///
    /// 这一份与设置桥打开的那一份、`settings_bridge::setting_path` 给普通键的落点**逐字
    /// 相同**，五种情形都一样（桥那一侧的表在 `settings_bridge::settings_file`）：桥的路径也是
    /// 「同一个 [`resolve_for`] 的结果 → 同一个 `layout().launcher_config()`」，不是另算一条。
    ///
    /// 钉根（`--data-dir X`）**且** `X/.ULL/config/launcher.json` 里写了绝对路径
    /// `core.launcher_home = Y` 时，本函数答的是 `Y/config/launcher.json`：覆盖键在钉根下照样生效
    /// （[`HostEnv::at_root`] 的文档、`env/tests.rs` 的
    /// `the_pinned_port_is_the_real_boot_resolution`）。这时 X 那份只剩**引导配置**一个角色——
    /// 只装 `core.*` 四键（数据根四键的写回落点见 `settings_bridge::setting_path`）。
    pub fn launcher_config(&self) -> PathBuf {
        self.layout.launcher_config()
    }

    /// 设置存储（每次现读一份；写操作自己 save）。
    pub fn store(&self) -> SettingStore {
        SettingStore::load(self.launcher_config(), launcher_schema())
    }

    /// 启动会话根（M188 起 = `logs/`；`LauncherConfig` 在其下建 `game/`）。
    pub fn sessions_root(&self) -> PathBuf {
        self.layout.sessions_root()
    }

    /// 会话日志的**旧家**（`data/agent/sessions/`）：只读兼容，M188 起不再往里写。
    pub fn legacy_sessions_root(&self) -> PathBuf {
        self.layout.agent_sessions()
    }

    /// 启动器日志目录（`logs/`：`launcher.log` + `game/` 会话）。
    pub fn logs_dir(&self) -> PathBuf {
        self.layout.logs()
    }

    /// 数据目录模式。
    pub fn mode(&self) -> DataMode {
        self.data.mode
    }

    /// 人读一行（设置页「数据」分组展示）。
    pub fn data_line(&self) -> String {
        format!(
            "{} · 启动器 {} · 游戏 {}",
            self.data.mode,
            self.data.launcher_home.display(),
            self.data.game_home.display()
        )
    }
}

/// **唯一的解析**：`pin`（`--data-dir` 的落点）+ 便携配置 → 本进程会用的数据根。
///
/// 两条分支各自只有一处实现，别的调用方只是换输入：
///
/// | `pin` | 解析 | 谁在走 |
/// |---|---|---|
/// | `Some(root)` | `portable_data(root)`（= [`HostEnv::at_data_root`]） | `--data-dir X` 启动、设置页 |
/// | `None` | `Resolver` 解析 `config`（含 `redirect.json` 跟随） | 便携/标准/自定义三档启动、设置页 |
///
/// `config` = 便携那份 `launcher.json`（`portable_config_path`）；只有 `pin` 为 `None` 时才读它
/// ——钉了根的时候「模式 / 自定义根」两个键本来就不参与，根下那份配置只贡献两个覆盖键。
///
/// `pin = Some` 分支**不跟随** `redirect.json`：钉根是硬边界（M620）。cli 的 `Ctx` 钉根分支
/// 同样走 `Resolver::resolve`（不跟），所以 AI 与设置页读同一棵树；`pin = None` 才跟随，
/// 而那条仍只有 `Resolver::resolve_default` 一份实现（这里不另写 redirect 逻辑）。
///
/// 解析不出来返回 `None`（不猜一个目录），并打一行诊断（调用方可能没有日志通道）。
#[must_use]
pub fn resolve_for(exe_dir: &Path, config: &Path, pin: Option<&Path>) -> Option<ResolvedData> {
    if let Some(root) = pin {
        return Some(portable_data(root));
    }
    let request = request_from_config(config);
    let resolver = Resolver::new(Platform::current(), Some(exe_dir.to_path_buf()));
    match resolver.resolve_default(&request) {
        Ok(resolved) => Some(resolved),
        Err(error) => {
            eprintln!("[settings] 数据目录解析失败：{error}");
            None
        }
    }
}

/// 本进程**已经**在用的数据根 + 它是怎么定的（设置页的公共只读口，M491）。
///
/// 「已经」是关键词：它答的是**这一次运行**，不是「下次启动会怎样」——后者由同一份
/// [`resolve_for`] 现算（页面层用它判「保存之后根会不会挪走」）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    /// 真启动解析出来的那一份（含 `--data-dir`；`None` = 解析不出来）
    pub data: Option<ResolvedData>,
    /// `--data-dir` 的值（`None` = 没钉，按便携配置解析）
    pub pin: Option<PathBuf>,
}

/// 本进程的数据根（**与真启动同源**：同一条 [`resolve_for`]、同一个 `pin`）。
///
/// - `exe_dir` / `config` 是**环境事实**：本进程的 exe 目录 + 它读的那份便携 `launcher.json`
///   （产品路径就是 `portable_config_path(exe_dir)`；用例换成临时树里那一份）。
/// - `pin` **不是参数、也不许从路径反推**：它只由 [`process_pin`] 给，而它只由 [`record_pin`] 写、
///   只由 `App::new` 在**真的拿到 `--data-dir`** 时调（r1 复审 P1：早先用「设置桥打开的配置路径
///   长得像 `<root>/.ULL/config/launcher.json`」反推，而 custom 模式的根 `<R>/.ULL` 与它逐字相同
///   ⇒ 没钉根的用户被当成钉了，三行只读画成便携、`moved` 恒假）。
///
/// `data` 为 `None` 时照实返回、不猜目录：便携配置里是无绝对路径的自定义根、`redirect.json` 坏掉。
#[must_use]
pub fn process_at(exe_dir: &Path, config: &Path) -> Process {
    let pin = process_pin();
    let data = match &pin {
        // 钉了根：解析不依赖 exe 目录（`portable_data` 只读根下那份配置）。
        Some(root) => Some(portable_data(root)),
        None => resolve_for(exe_dir, config, None),
    };
    Process { data, pin }
}

/// 本进程的钉根（`--data-dir` 的值；`None` = 没钉）。
#[must_use]
pub fn process_pin() -> Option<PathBuf> {
    PINNED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// 登记本进程的钉根：**唯一来源是命令行参数 `--data-dir`**（`App::new` 里调一次，第一次为准）。
///
/// 为什么必须显式传、不许从别处反推：`<R>/.ULL/config/launcher.json` 这条形状同时对
/// ①`--data-dir R` ②custom 模式的根 `R` ③`redirect.json` 的目标成立（`core::platform::data_dir`：
/// custom ⇒ `root.join(".ULL")`）。任何「按形状猜」的判据都会把 ②③ 误当成 ①（r1 复审 P1 实测）。
#[must_use = "登记失败（已经钉过）也算事实：同一个进程只有一个数据根"]
pub fn record_pin(root: &Path) -> bool {
    let mut slot = PINNED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if slot.is_some() {
        return false;
    }
    *slot = Some(root.to_path_buf());
    true
}

/// 清掉本进程的钉根。**只给用例**（`#[cfg(test)]`）：让「登记 → 读」那条用例不把临时根留给后面的
/// 用例，也让它的第一句断言（`process_pin() == None`）不再依赖执行顺序。产品路径永远不调它——
/// 「一个进程只有一个数据根」这条不变式不因为测试而放宽。
#[cfg(test)]
pub(crate) fn forget_pin() {
    *PINNED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

/// `<root>/.ULL/config/launcher.json` → `root`（`portable_config_path` 的反函数）。
///
/// **只作一致性断言 / 诊断用，不作 [`record_pin`] 的来源**（r1 复审 P1）：它答的是「这条路径像不像
/// 便携根」，而「是不是 `--data-dir`」只有命令行参数能回答。判定靠**回代**
/// （`portable_config_path(root) == config`），不是「往上数三层」——后者连标准模式的
/// `%APPDATA%/ULL/config/launcher.json` 也会认。
#[must_use]
pub fn pinned_root_of_config(config: &Path) -> Option<PathBuf> {
    let root = config.parent()?.parent()?.parent()?;
    (portable_config_path(root) == config).then(|| root.to_path_buf())
}

/// 本进程的可执行文件目录（`None` = 连自己的路径都读不到）。
pub(crate) fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
}

/// [`resolve_for`] 的产品形态：配置路径按「exe 同级便携那份」算（`portable_config_path`）。
fn resolve_process(exe_dir: &Path, pin: Option<&Path>) -> Option<ResolvedData> {
    resolve_for(exe_dir, &portable_config_path(exe_dir), pin)
}

/// 便携钉根的一份 `ResolvedData`（`at_root` / `at_data_root` / `resolve_for` 的 `pin` 分支共用）。
///
/// **不读 `redirect.json`**：钉根是硬边界（M620）——用户/宿主显式指定的「这次就只碰这个」，
/// 跟过去等于脱离它承诺的沙箱；`redirect.json` 是默认根的迁移机制，不是钉根下的重定向授权。
/// cli 的 `Ctx` 钉根分支也从 `resolve_default` 改成 `Resolver::resolve`，两边因此读同一棵树。
fn portable_data(root: &Path) -> ResolvedData {
    let request = request_from_config(&portable_config_path(root));
    let absolute = |path: Option<PathBuf>| path.filter(|path| path.is_absolute());
    ResolvedData {
        mode: DataMode::Portable,
        launcher_home: absolute(request.launcher_home).unwrap_or_else(|| root.join(".ULL")),
        game_home: absolute(request.game_home).unwrap_or_else(|| root.join(".minecraft")),
        redirected_from: None,
    }
}

/// 一份 `launcher.json` → 数据根请求（只读 `core.*` 四键）。
///
/// `pub(crate)` 的产品调用点：[`resolve_for`] 的 `pin == None` 分支（启动解析；产品启动传的是便携那份）
/// 与 `portable_data`（钉根分支，读 `<pin>/.ULL/config/launcher.json`）；测试侧 `host::settings` 的
/// `data_mode_tests` 也用它验「写侧 `setting_path` 算出来的那份，读回来是同一个值」。
///
/// 四个键一个都不能少：`Resolver` 里 `launcher_home` / `game_home` 是**真覆盖键**
/// （`data_dir.rs` 的 `request.launcher_home.unwrap_or(…)`），漏一个就会把用户设的覆盖值当成没设。
///
/// **不做空串过滤**（M491 r2 收回）：r1 把页面层那份 `filter(!trim().is_empty())` 合并进来，那是一次
/// 启动侧语义的收紧——留着它，公共口对「手写了 `core.launcher_home: ""`」这种配置说出来的根就与真启动
/// 不一样（真启动会把 `Some("")` 交给 `Resolver`）。页面层那份已经不存在了，没有需要迁就的第二版，
/// 所以这里与旧的 `request_from_portable` **逐字同义**。
pub(crate) fn request_from_config(config: &Path) -> DataDirRequest {
    let mut request = DataDirRequest::default();
    if !config.is_file() {
        return request;
    }
    let store = SettingStore::load(config, launcher_schema());
    let doc = store.doc();
    let text = |key: &str| doc.effective_str(key).map(str::to_string);
    let path_of = |key: &str| doc.effective_str(key).map(PathBuf::from);
    if let Some(mode) = text(DATA_ROOT_KEYS[0]).as_deref().and_then(DataMode::parse) {
        request.mode = mode;
    }
    request.custom_root = path_of(DATA_ROOT_KEYS[1]);
    request.launcher_home = path_of(DATA_ROOT_KEYS[2]);
    request.game_home = path_of(DATA_ROOT_KEYS[3]);
    request
}

/// 便携目录那份 `launcher.json` → 数据根请求（[`request_from_config`] 的产品形态）。
///
/// **`cfg(test)`**（M498 r1 复审 P2-2）：lib 里已经没有调用点——读侧只剩 [`resolve_for`]
/// （`settings_bridge::open` 与 [`HostEnv::resolve`] 都走它），写侧看
/// [`crate::settings_bridge::setting_path`]；这条只是「产品会怎么拼请求」那个形状本身，由用例守着。
#[cfg(test)]
pub(crate) fn request_from_portable(exe_dir: &Path) -> DataDirRequest {
    request_from_config(&portable_config_path(exe_dir))
}

/// `<exe 目录>/.ULL/config/launcher.json`。
pub(crate) fn portable_config_path(exe_dir: &Path) -> PathBuf {
    LauncherLayout::new(exe_dir.join(".ULL")).launcher_config()
}

#[cfg(test)]
#[path = "env/tests.rs"]
mod tests;
