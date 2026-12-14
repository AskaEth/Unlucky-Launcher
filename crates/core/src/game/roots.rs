//! 游戏根的发现与去重（M274/M647 的规则，M717 搬进 core）：**配置根** + **官方启动器的标准位置** +
//! **同级目录** + **exe 同级**。
//!
//! 这是多根判据的**唯一真相**：presenter 的实例页与 CLI 的显式导入都必须用同一个比较键与同一套
//! 发现规则，否则同一批实例会列两遍、或导入的根反查不回去。本模块只做纯计算 + 只读探测：
//! **不打日志、不读全局状态**；把读失败写成日志留给调用方（presenter 侧在 M718 接）。
//!
//! # 五类来源
//!
//! | 来源 | 输入 | 谁在用 |
//! |---|---|---|
//! | [`RootSource::Configured`] | `core.game_home`（配置的游戏根） | 永远是列表第一位 |
//! | [`RootSource::Official`] | 官方启动器的标准位置（`core::platform::paths::standard_game_home`） | 规则① |
//! | [`RootSource::Sibling`] | 配置根的父目录本身 + 它的直接子目录里的 `.minecraft` | 规则② |
//! | [`RootSource::Portable`] | `<exe 目录>/.minecraft` | 规则③ |
//! | [`RootSource::Extra`] | `game.extra_roots`（用户手动添加的其它启动器目录） | 设置页添加；**最后** |
//!
//! 规则②③的扫描深度与排除项写死在 [`sibling_minecraft_roots`] 的文档里；两者**都不去重**
//! （同一个物理目录可能被两条规则同时命中），去重统一在 [`all_from`] / [`all_from_with_extra`]。
//!
//! # 什么算「同一个根」
//!
//! 同一个目录可以有四种写法：大小写不同、`\` 与 `/` 混用、8.3 短名（`PROGRA~1`）、符号链接 /
//! 目录联接。按字面量比较会让**同一批实例列两遍**，所以判据落在 [`key_of`] 的**规范化真实路径**上：
//!
//! 1. `canonicalize`（Windows 上是 `GetFinalPathNameByHandle`：短名展开成长名，联接解析到目标）；
//! 2. `\` → `/`；
//! 3. **去掉 `\\?\` 前缀**——Windows 的 `canonicalize` 一律返回 verbatim 形式（`\\?\C:\…`），
//!    不去掉的话「同一路径的两种写法」永远不相等；
//! 4. Windows / macOS 折成小写。
//! # 已知取舍
//! 第 4 步折小写是为了让 `C:\Mc` 与 `c:\mc`（Windows 上同一个目录）算同一个根；代价在 macOS：
//! APFS 可按卷区分大小写，那种卷上折小写会把两个真实目录并成一个键（第二个根被静默跳过）。
//!
//! `\\?\UNC\server\share` 剥前缀后成 `unc/server/share`：仍唯一、不会误合并，只是丢了 UNC 语义
//! （键只用于相等比较，不再当路径用）。`\\?\C:\` 去尾斜杠之后是 `c:`，与 `c:/foo` 这类前缀不相同，
//! 不会撞。Linux 的 `/` 去尾斜杠会得到空串，有兜底写回 `"/"`。
//!
//! `canonicalize` 失败（根还不存在）时退化成「字面量归一」：`\`→`/`、去尾斜杠、折小写（目录创建
//! 之后键可能变一次）。
//!
//! # 只读
//! 本模块只 `canonicalize` / `metadata` / `read_dir`：不建目录、不写一个字节。发现的是**别人的**
//! 数据目录（官方启动器那个根上尤其要紧）。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::layout::GameLayout;

mod extra;
pub use extra::{all_from_with_extra, all_with_extra};
mod display;

/// 一个根属于哪一类来源（M646 的分类，M717 增加规则②③两档，M737 增加用户额外根）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RootSource {
    /// 当前配置的游戏根（`core.game_home`）。
    Configured,
    /// 官方启动器的标准位置（规则①）。
    Official,
    /// 规则②：配置根的父目录本身 / 它的直接子目录里的 `.minecraft`。
    Sibling,
    /// 规则③：`<exe 目录>/.minecraft`。
    Portable,
    /// 用户手动添加的额外根（`game.extra_roots`，M737）。
    Extra,
}

impl RootSource {
    /// 稳定字符串 id（日志 / `--json` 的 `source` 用）。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Configured => "configured",
            Self::Official => "official",
            Self::Sibling => "sibling",
            Self::Portable => "portable",
            Self::Extra => "extra",
        }
    }

    /// 是不是当前配置的那个根（`env.game`）。
    #[must_use]
    pub const fn configured(self) -> bool {
        matches!(self, Self::Configured)
    }
}

/// 规则②③给候选根打的标记（去重之前）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DiscoveryRule {
    /// 规则②：配置根的父目录及其直接子目录里的 `.minecraft`。
    Sibling,
    /// 规则③：`<exe 目录>/.minecraft`。
    Portable,
}

impl DiscoveryRule {
    /// 这条规则命中的根属于哪一类来源。
    #[must_use]
    pub const fn source(self) -> RootSource {
        match self {
            Self::Sibling => RootSource::Sibling,
            Self::Portable => RootSource::Portable,
        }
    }
}

/// 规则②③发现的一个候选根（**未去重**，也没与配置 / 官方根比过）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootCandidate {
    /// 候选根目录（`versions/` 所在目录）。
    pub path: PathBuf,
    /// 哪条规则命中的。
    pub rule: DiscoveryRule,
}

/// 一次发现的全部结果：候选根 + 读失败记录。
///
/// `errors` 一条都不丢（调用方写日志 / 排障用）。**读失败不等于没有根**：无权限、坏链接、半路
/// 消失的目录都只记错误，其余根照常返回。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Finding {
    /// 候选根（规则②在前、规则③在后；可能重复、可能与配置 / 官方根重合）。
    pub roots: Vec<RootCandidate>,
    /// 读不出来的路径 + 原因。
    pub errors: Vec<(PathBuf, String)>,
}

/// 一个被发现的游戏根（去重之后）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameRoot {
    key: String,
    game: GameLayout,
    source: RootSource,
}

impl GameRoot {
    /// 从路径 + 来源建一个根（`key` 由 [`key_of`] 现算）。
    #[must_use]
    pub fn new(path: impl Into<PathBuf>, source: RootSource) -> Self {
        let path = path.into();
        Self {
            key: key_of(&path),
            game: GameLayout::new(path),
            source,
        }
    }

    /// 这个根的布局（`versions/` / `libraries/` / `assets/` 都在它下面）。
    #[must_use]
    pub fn game(&self) -> &GameLayout {
        &self.game
    }

    /// 规范化后的比较键（实例 id 的哈希输入之一，见 [`super::instance_id`]）。
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// 这个根属于哪一类来源。
    #[must_use]
    pub const fn source(&self) -> RootSource {
        self.source
    }

    /// 是不是**当前配置**的那个根（`env.game`）。
    #[must_use]
    pub const fn configured(&self) -> bool {
        self.source.configured()
    }

    /// 根目录本身（显示用）。
    #[must_use]
    pub fn path(&self) -> &Path {
        self.game.root()
    }
}

/// 路径 → **比较键**（判据的完整理由见模块文档）。
///
/// 同一个物理目录的所有写法必须给同一个键；不同的目录必须给不同的键（大小写不敏感的平台除外，
/// 那里它们本来就是同一个目录）。
#[must_use]
pub fn key_of(path: &Path) -> String {
    let resolved: PathBuf = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let text = resolved.to_string_lossy().replace('\\', "/");
    // verbatim 前缀（`\\?\C:\…` 在上一步已经变成 `//?/C:/…`）：不去掉就与普通写法永不相等。
    let text = text
        .strip_prefix("//?/")
        .or_else(|| text.strip_prefix("//./"))
        .unwrap_or(text.as_str());
    let text = text.trim_end_matches('/');
    let text = if text.is_empty() { "/" } else { text };
    if cfg!(any(windows, target_os = "macos")) {
        text.to_lowercase()
    } else {
        text.to_string()
    }
}

/// 规则②③合起来跑一遍（**不写日志**；日志包装留给 presenter）。
#[must_use]
pub fn discover(game_home: &Path, exe_dir: Option<&Path>) -> Finding {
    let mut finding = sibling_minecraft_roots(game_home);
    if let Some(exe_dir) = exe_dir {
        let candidate = exe_dir.join(".minecraft");
        match probe_dir(&candidate) {
            Ok(true) => finding.roots.push(RootCandidate {
                path: candidate,
                rule: DiscoveryRule::Portable,
            }),
            Ok(false) => {}
            Err(error) => finding.errors.push((candidate, error.to_string())),
        }
    }
    finding
}

/// 全部游戏根：**配置根永远第一位**，官方启动器的标准位置第二位，规则②③发现的其它根随后。
///
/// 不存在的根一律不列（「没装 / 没这个目录」不该在列表上留一个空根）。三个来源合流后按
/// [`key_of`] 的**规范化真实路径**去重：同一个物理目录被两条规则命中（或与配置 / 官方根重合）时
/// 只留最先出现的那一条，②③ 因此不会把同一批实例列两遍。
#[must_use]
pub fn all(
    configured: &GameLayout,
    official: Option<&Path>,
    exe_dir: Option<&Path>,
) -> Vec<GameRoot> {
    let finding = discover(configured.root(), exe_dir);
    all_from(configured, official, &finding.roots)
}

/// 同 [`all`]，但候选根已经由调用方（`discover` 或 `HostEnv`）扫好。
///
/// 顺序与去重判据完全一致：配置根 → 官方根 → 发现顺序里的其余根；同一个键先到先得。
/// 用户额外根走 [`all_from_with_extra`]（本函数 = 没有额外根那一档）。
#[must_use]
pub fn all_from(
    configured: &GameLayout,
    official: Option<&Path>,
    discovered: &[RootCandidate],
) -> Vec<GameRoot> {
    let configured_key = key_of(configured.root());
    let mut roots = vec![GameRoot {
        key: configured_key.clone(),
        game: configured.clone(),
        source: RootSource::Configured,
    }];
    let official_key = official.map(key_of);
    let mut seen: BTreeSet<String> = BTreeSet::from([configured_key]);
    if let Some(official) = official.filter(|path| path.is_dir()) {
        let key = key_of(official);
        if seen.insert(key.clone()) {
            roots.push(GameRoot {
                key,
                game: GameLayout::new(official.to_path_buf()),
                source: RootSource::Official,
            });
        }
    }
    for candidate in discovered {
        if !candidate.path.is_dir() {
            continue;
        }
        let key = key_of(&candidate.path);
        if !seen.insert(key.clone()) {
            continue;
        }
        let source = if official_key.as_deref() == Some(key.as_str()) {
            RootSource::Official
        } else {
            candidate.rule.source()
        };
        roots.push(GameRoot {
            key,
            game: GameLayout::new(candidate.path.clone()),
            source,
        });
    }
    roots
}

/// 磁贴的显示名：配置根里的版本就是版本目录名；**别的根**里的版本带上根路径。
///
/// 实现搬到子模块 `display`（`roots.rs` 贴 400 行硬线），路径不变。
pub use display::display_name;

/// 规则②：`game_home` 的父目录及其直接子目录里的 `.minecraft`（深度 2，只读）。
///
/// 父目录自己的 `.minecraft` **永远先探一次**：配置了 `core.game_home` 覆盖的用户可能把游戏目录
/// 指到别处，而 `<父>/.minecraft` 仍是那台机器上最正统的那个根。子目录里以 `.` 开头的跳过
/// （`.ULL` / `.git` / `.minecraft` 这些不是玩家放启动器的位置）。
///
/// 返回的候选**未去重**：配置根、官方根、规则③都可能与它重合，比较与去重在 [`all_from`]。
#[must_use]
pub fn sibling_minecraft_roots(game_home: &Path) -> Finding {
    let mut finding = Finding::default();
    let Some(parent) = game_home.parent() else {
        return finding;
    };
    let direct = parent.join(".minecraft");
    match probe_dir(&direct) {
        Ok(true) => finding.roots.push(RootCandidate {
            path: direct,
            rule: DiscoveryRule::Sibling,
        }),
        Ok(false) => {}
        Err(error) => finding.errors.push((direct, error.to_string())),
    }
    let entries = match std::fs::read_dir(parent) {
        Ok(entries) => entries,
        // 全新 custom / 便携根第一次构造时父目录可能还不存在：这不是错误（也避免「一启动就写日志」）。
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return finding,
        Err(error) => {
            finding
                .errors
                .push((parent.to_path_buf(), error.to_string()));
            return finding;
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                finding
                    .errors
                    .push((parent.to_path_buf(), error.to_string()));
                continue;
            }
        };
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let child = entry.path();
        match probe_dir(&child) {
            Ok(true) => {}
            Ok(false) => continue,
            Err(error) => {
                finding.errors.push((child, error.to_string()));
                continue;
            }
        }
        // 必须**枚举子目录本身**（不是只 probe `child/.minecraft`）：Windows 上对一个无读权限的
        // 目录，`metadata(child)` 仍可能成功、而 `child/.minecraft` 的查找返回「不存在」——
        // 只 probe 会把「没权限」静默当成「没有这个启动器」，读失败记录就丢了。
        let entries = match std::fs::read_dir(&child) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                finding.errors.push((child, error.to_string()));
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => {
                    finding.errors.push((child.clone(), error.to_string()));
                    continue;
                }
            };
            if entry.file_name().to_string_lossy() != ".minecraft" {
                continue;
            }
            let candidate = entry.path();
            match probe_dir(&candidate) {
                Ok(true) => finding.roots.push(RootCandidate {
                    path: candidate,
                    rule: DiscoveryRule::Sibling,
                }),
                Ok(false) => {}
                Err(error) => finding.errors.push((candidate, error.to_string())),
            }
            break;
        }
    }
    finding
}

/// `path` 是不是一个目录；不存在算 `false`，其它 IO 错误（无权限等）原样返回。
///
/// **不能用 `Path::is_dir`**：它把所有错误（包括 `PermissionDenied`）都折叠成 `false`，
/// 于是「没权限」会静默消失、调用方就永远拿不到那条错误记录。
fn probe_dir(path: &Path) -> std::io::Result<bool> {
    match std::fs::metadata(path) {
        Ok(metadata) => Ok(metadata.is_dir()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests;
