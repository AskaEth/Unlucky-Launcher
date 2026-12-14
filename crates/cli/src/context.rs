//! 数据根解析与目录视图。
//!
//! 三模式（D6 / `04-data-and-config.md` §1）全部交给 `core::platform::data_dir`：
//! - `--data-dir <dir>` → custom 模式（`<dir>/.ULL` + `<dir>/.minecraft`），**不跟随**
//!   `<dir>/.ULL/redirect.json`：钉根是硬边界（M620），见 [`Ctx::resolve_in`]；
//! - 否则先按便携目录的 `launcher.json` 读 `core.data_mode` / `core.data_custom_root` /
//!   `core.launcher_home` / `core.game_home`，再交 [`Resolver`] 解析（含 `redirect.json` 跟随）。
//!
//! CLI 不自己拼路径：目录形状的真相在 `core::platform::layout`。
//!
//! 设置文件的落点也从这里出，而且**只从这里出**：[`Ctx::setting_path_for`] 是全 CLI 唯一的
//! 落点判据（`config get/set/dump` 与 `agent serve` 的 AI `set_config` 都只问它），
//! 让决定数据根的 `core.*` 键落在**便携目录那份** `launcher.json`（与解析同源），其余键落
//! 解析后的数据根；`--data-dir` 钉根时四键不参与解析，于是整轮只有一份设置文件。

use std::path::{Path, PathBuf};

use unlucky_core::game::instance_id::{external_instance_id, DISCOVERED_ID_PREFIX};
use unlucky_core::game::roots::{self as game_roots, GameRoot};
use unlucky_core::game::GameLayout;
use unlucky_core::platform::data_dir::{DataDirRequest, DataMode, ResolvedData, Resolver};
use unlucky_core::platform::data_lock::DataRootLock;
use unlucky_core::platform::layout::{
    LauncherLayout, CONFIG_DIR, LAUNCHER_CONFIG_FILE, LAUNCHER_HOME_DIR,
};
use unlucky_core::platform::paths::Platform;
use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::store::SettingStore;

use crate::cli::Globals;
use crate::error::CliError;
use crate::os;

/// 决定数据根本身的配置键（`request_from_portable_config` 读的就是它们）。
///
/// `ull config get/set` 对这几个键必须读写**同一份文件**（便携目录那份），否则会出现
/// 「`config get core.data_mode` 说 portable、实际按 standard 跑」这种两套真相
/// （finding 20261030-worker-java2-improve-ull-config-get-set-launcher-json）。
pub const DATA_ROOT_KEYS: [&str; 4] = [
    "core.data_mode",
    "core.data_custom_root",
    "core.launcher_home",
    "core.game_home",
];

/// 该键是否决定数据根。
#[must_use]
pub fn is_data_root_key(key: &str) -> bool {
    DATA_ROOT_KEYS.contains(&key)
}

/// 便携目录那份 `launcher.json` 的路径（`<exe 目录>/.ULL/config/launcher.json`）。
#[must_use]
pub fn portable_config_path(exe_dir: &Path) -> PathBuf {
    exe_dir
        .join(LAUNCHER_HOME_DIR)
        .join(CONFIG_DIR)
        .join(LAUNCHER_CONFIG_FILE)
}

/// 一次命令执行的上下文：数据根 + 平台 + 系统摘要。
#[derive(Debug, Clone)]
pub struct Ctx {
    /// 解析后的数据目录（launcher home / game home）。
    pub data: ResolvedData,
    /// 宿主平台族。
    pub platform: Platform,
    /// 系统信息与支持等级（D19 探测 / D21 Win10+ 单基线）。
    pub os: unlucky_core::platform::os_info::OsInfo,
    /// exe 目录（便携目录那份 `launcher.json` 的根；拿不到时为 `None`）。
    exe_dir: Option<PathBuf>,
    /// `--data-dir` 是否由命令行强制指定（此时数据根不看 `core.*` 键）。
    data_dir_forced: bool,
}

impl Ctx {
    /// 解析数据根。
    ///
    /// 钉根（`--data-dir`）时**不跟随** `redirect.json`：钉根是用户/宿主显式指定的
    /// 「这次就只碰这个」，跟过去等于脱离它承诺的沙箱；`redirect.json` 是**默认根**的迁移
    /// 机制，不是钉根下的重定向授权（M620，与 presenter 的
    /// `portable_data` 口径对齐）。没钉根时照旧跟随。
    ///
    /// # Errors
    ///
    /// `--data-dir` 非绝对路径、exe 目录拿不到、`redirect.json` 损坏（仅未钉根时）等返回用户错误。
    pub fn resolve(globals: &Globals) -> Result<Self, CliError> {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(Path::to_path_buf));
        Self::resolve_in(globals, exe_dir)
    }

    /// 指定 exe 目录的解析入口（单测用它把便携目录钉在临时目录里）。
    ///
    /// # Errors
    ///
    /// 同 [`Self::resolve`]。
    pub fn resolve_in(globals: &Globals, exe_dir: Option<PathBuf>) -> Result<Self, CliError> {
        let platform = Platform::current();
        let data_dir_forced = globals.data_dir.is_some();
        let request = match &globals.data_dir {
            Some(dir) => {
                if !dir.is_absolute() {
                    return Err(CliError::usage(format!(
                        "--data-dir 需要绝对路径，收到 `{}`",
                        dir.display()
                    )));
                }
                DataDirRequest {
                    mode: DataMode::Custom,
                    custom_root: Some(dir.clone()),
                    ..DataDirRequest::default()
                }
            }
            None => request_from_portable_config(exe_dir.clone()),
        };
        let resolver = Resolver::new(platform, exe_dir.clone());
        // 钉根分支**不调** `resolve_default`：它多出来的那一步是 `<launcher_home>/redirect.json`
        // 跟随。钉根是硬边界，跟过去就脱离用户指定的沙箱（M620：修前 `--data-dir X` + 指针时
        // 这里读到 Y，而 presenter 的 `portable_data` 读 X ⇒ AI 写 Y、设置页读 X）。
        // 没钉根时行为完全不变。
        let data = if data_dir_forced {
            resolver.resolve(&request)
        } else {
            resolver.resolve_default(&request)
        }
        .map_err(|error| CliError::user("data_dir", error.to_string()))?;
        Ok(Self {
            data,
            platform,
            os: os::detect(),
            exe_dir,
            data_dir_forced,
        })
    }

    /// 启动器数据布局（`.ULL/` 四分区）。
    #[must_use]
    pub fn layout(&self) -> LauncherLayout {
        self.data.layout()
    }

    /// 取本进程对这个数据根的独占锁（M662）。
    ///
    /// **只给会写数据根的命令用**（判据在 [`crate::cli::Command::writes_data_root`]）：只读命令
    /// 不取，它们不写就不会覆盖。返回的是**局部句柄**——调用方必须把它存到命令结束，
    /// `let _ =` 或直接丢弃等于没拿。不能用进程级单例：CLI 测试夹具在同一个进程里反复
    /// `run()`，单例会让第二条命令拿到 `Reentrant`（M661 复审提醒 2）。
    ///
    /// # Errors
    ///
    /// 另一实例持锁（→ 退出码 75）、同进程重复获取（→ 内部错误）、锁文件不可用（→ 用户错误）。
    pub fn lock_data_root(&self) -> Result<DataRootLock, CliError> {
        DataRootLock::try_acquire(&self.data.launcher_home)
            .map_err(|error| CliError::platform(error.into()))
    }

    /// 游戏目录布局（`.minecraft/`，**配置的那个根**）。
    #[must_use]
    pub fn game(&self) -> GameLayout {
        GameLayout::new(self.data.game_home.clone())
    }

    /// 全部游戏根：配置根 → 官方启动器的标准位置 → 规则②③发现（同级目录 / exe 便携）。
    ///
    /// 判据（比较键的规范化、顺序、去重）全在 [`unlucky_core::game::roots`]——与 GUI 的实例页
    /// 同源。**会扫盘**：一次命令只调一次，把结果交给 [`Self::game_in`] 反复查表
    /// （`instances list` 有 N 条档案时不要 N 次重扫）。
    ///
    /// `--data-dir` 钉根时**照常**发现官方与同级根：钉的是数据根，不是「别看别的启动器」
    /// （与 presenter 的 `HostEnv::at_data_root` 同口径；CLI 的测试用 `--data-dir` 隔离，
    /// 发现表里额外出现开发机上的真实根不影响本命令的判据）。
    #[must_use]
    pub fn roots(&self) -> Vec<GameRoot> {
        let official = unlucky_core::platform::paths::standard_game_home(
            self.platform,
            &unlucky_core::platform::paths::ProcessEnv,
        );
        game_roots::all(&self.game(), official.as_deref(), self.exe_dir.as_deref())
    }

    /// 实例所属的那个根的布局（读盘路径的唯一入口）：`ext-` 档案按 `(根键, 版本)` 重算 id 反查，
    /// 其余档案（UUID / 自带 id）一律是配置根。
    ///
    /// 反查落空（M273 老档案、根已移走）⇒ 配置根 + 一行 `[multiroot]` 日志，与 presenter 的
    /// `host::game::game_for` 同一取舍：宁可读配置根（旧行为），也不猜一个目录。
    ///
    /// **会扫盘**（`roots()`）：单实例动作（启动 / 模组 / 存档）每次建一份根表；列表类命令用
    /// [`Self::game_in`] 复用一份表。
    #[must_use]
    pub fn game_for(&self, instance_id: &str, version_id: &str) -> GameLayout {
        if let Some(game) = Self::game_in(&self.roots(), instance_id, version_id) {
            return game;
        }
        if instance_id.starts_with(DISCOVERED_ID_PREFIX) {
            unlucky_core::launch::launcher_log::record(
                "multiroot",
                &format!(
                    "实例 {instance_id} 反查不到所属根（老档案：M273 之前生成，id 不含根；或该根此刻不在发现表里）⇒ 按配置根 {} 解析",
                    self.data.game_home.display()
                ),
            );
        }
        self.game()
    }

    /// 在**已建好的根表**里按实例 id + 版本 id 反查（不扫盘）：命中返回那个根的布局。
    ///
    /// 判据与 GUI 的 `discovered::root_by_known_version` 同一份（
    /// [`unlucky_core::game::instance_id::external_instance_id`]），不是第二套。
    /// `None` = 不是 `ext-` id，或根表里对不上（调用方退回配置根）。
    #[must_use]
    pub fn game_in(roots: &[GameRoot], instance_id: &str, version_id: &str) -> Option<GameLayout> {
        if !instance_id.starts_with(DISCOVERED_ID_PREFIX) {
            return None;
        }
        roots
            .iter()
            .find(|root| external_instance_id(root.key(), version_id) == instance_id)
            .map(|root| root.game().clone())
    }

    /// `launcher.json` 路径。
    #[must_use]
    pub fn launcher_config(&self) -> PathBuf {
        self.layout().launcher_config()
    }

    /// 便携目录那份 `launcher.json`（数据根解析的唯一输入；拿不到 exe 目录时为 `None`）。
    #[must_use]
    pub fn portable_launcher_config(&self) -> Option<PathBuf> {
        self.exe_dir.as_deref().map(portable_config_path)
    }

    /// `--data-dir` 是否由命令行强制指定（此时 `core.*` 数据根键本轮不参与解析）。
    #[must_use]
    pub const fn data_dir_forced(&self) -> bool {
        self.data_dir_forced
    }

    /// 某个配置键的读写落点——**全 CLI 唯一的落点判据**。
    ///
    /// `ull config get/set/dump` 与 `agent serve` 的 AI 工具 `set_config` 都只问这一个函数，
    /// 所以「写进去的那份」和「下一次读的那份」不可能是两份（M491 / M507 / M508 收的
    /// 就是这种分家）。
    ///
    /// - `--data-dir` 钉了根：[`Self::resolve`] 那条路**一个 `core.*` 都不读**，数据根键这一轮
    ///   就是普通键 → 落解析后的数据根（`<X>/.ULL/config/launcher.json`），也正是本次运行
    ///   其余命令读设置的那一份；
    /// - 否则数据根键（[`DATA_ROOT_KEYS`]）走便携目录那份——和 [`Self::resolve`] 读的是同一份
    ///   文件，这样 `config get core.data_mode` 展示的就是真正生效的值，`config set` 也真的会
    ///   影响下次解析；其余键走解析后的数据根。
    #[must_use]
    pub fn setting_path_for(&self, key: &str) -> PathBuf {
        if self.data_dir_forced {
            return self.launcher_config();
        }
        if is_data_root_key(key) {
            if let Some(path) = self.portable_launcher_config() {
                return path;
            }
        }
        self.launcher_config()
    }

    /// [`DATA_ROOT_KEYS`] 四键共同的落点（任一情形下它们只认一份文件，所以问一条就够）。
    #[must_use]
    pub fn data_root_keys_path(&self) -> PathBuf {
        self.setting_path_for(DATA_ROOT_KEYS[0])
    }

    /// `profiles.json` 路径。
    #[must_use]
    pub fn profiles_config(&self) -> PathBuf {
        self.layout().profiles_config()
    }

    /// 会话根（M188 起 = `<data>/logs`；launch 的事件流与索引都在这下面）。
    #[must_use]
    pub fn sessions_root(&self) -> PathBuf {
        self.layout().sessions_root()
    }

    /// 会话日志的**旧家**（`<data>/data/agent/sessions`）：只读兼容，M188 起不再往里写。
    #[must_use]
    pub fn legacy_sessions_root(&self) -> PathBuf {
        self.layout().agent_sessions()
    }

    /// 启动器日志目录（`<data>/logs`：`launcher.log` + `game/` 会话）。
    #[must_use]
    pub fn logs_dir(&self) -> PathBuf {
        self.layout().logs()
    }

    /// 账户数据目录（`data/auth/`：`accounts.json` + `credentials.dat`）。
    #[must_use]
    pub fn auth_data(&self) -> PathBuf {
        self.layout().auth_data()
    }

    /// 会话索引文件（`<sessions_root>/game/index.jsonl`）。
    #[must_use]
    pub fn session_index(&self) -> PathBuf {
        unlucky_core::launch::session_index::index_path(&self.sessions_root())
    }

    /// 旧家的会话索引（`data/agent/sessions/game/index.jsonl`）：只读兼容。
    #[must_use]
    pub fn legacy_session_index(&self) -> PathBuf {
        unlucky_core::launch::session_index::index_path(&self.legacy_sessions_root())
    }

    /// D19/D21：低于基线（Win10+ / macOS 12+ / Linux 达标）时拒绝执行。
    ///
    /// # Errors
    ///
    /// 系统不支持时返回 `unsupported_os` 用户错误（文案与核心自检同一份）。
    pub fn ensure_supported(&self) -> Result<(), CliError> {
        let check = os::check();
        if check.is_usable() {
            return Ok(());
        }
        Err(CliError::user("unsupported_os", check.message)
            .with_hint(format!("最低要求：{}", os::BASELINE)))
    }

    /// 环境级提示（低于基线时的升级指引；一等基线时为空）。
    #[must_use]
    pub fn notes(&self) -> Vec<String> {
        os::notes(&self.os)
    }
}

/// 便携目录的 `launcher.json` → 三模式请求。
///
/// 只读 `effective`（文件值 → 默认值），坏文件也永不 panic（`SettingStore` 的加载降级）。
/// 路径由 [`portable_config_path`] 决定，`config get/set` 用的是同一个函数（同源）。
fn request_from_portable_config(exe_dir: Option<PathBuf>) -> DataDirRequest {
    let mut request = DataDirRequest::default();
    let Some(exe_dir) = exe_dir else {
        return request;
    };
    let path = portable_config_path(&exe_dir);
    if !path.is_file() {
        return request;
    }
    let store = SettingStore::load(&path, launcher_schema());
    let text = |key: &str| store.doc().effective_str(key).map(str::to_string);
    if let Some(mode) = text("core.data_mode").as_deref().and_then(DataMode::parse) {
        request.mode = mode;
    }
    if let Some(root) = text("core.data_custom_root") {
        request.custom_root = Some(PathBuf::from(root));
    }
    if let Some(home) = text("core.launcher_home") {
        request.launcher_home = Some(PathBuf::from(home));
    }
    if let Some(home) = text("core.game_home") {
        request.game_home = Some(PathBuf::from(home));
    }
    request
}
