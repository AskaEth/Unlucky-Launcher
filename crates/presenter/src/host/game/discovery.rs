//! 规则②③：配置根之外的游戏根**只读发现**（M647）。
//!
//! 用户原话：「有些玩家喜欢在同一个 `.minecraft` 上级目录放置多个启动器，我们要确保完好的
//! 兼容性。」官方启动器的标准位置是规则①，由 [`super::super::env::HostEnv::standard_game`]
//! 提供（`core::platform::paths::standard_game_home`，M274）。本文件补另外两条：
//!
//! | 规则 | 输入 | 找出什么 | 谁在用 |
//! |---|---|---|---|
//! | ② 同级目录 | 配置的 `game_home`（通常 `<父>/.minecraft`） | `<父>/.minecraft` + `<父>/<启动器>/.minecraft` | 玩家把多个启动器塞进同一个父目录 |
//! | ③ exe 便携 | 可执行文件目录 | `<exe 目录>/.minecraft` | ULL 在标准 / 自定义模式，exe 旁边还留着一份便携数据 |
//!
//! # 扫描深度与排除项（写死在这里，别靠印象）
//!
//! 规则②只走**两层**：`game_home` 的父目录本身 + 它的**直接子目录**（每个只再看一层
//! `.minecraft`）。不递归、不进入第二层以下——启动器目录再深就不是「同一个父目录」了。
//! 排除：
//! - 非目录（先 `metadata` 判目录，再用 `read_dir` 找它下面的 `.minecraft`）；
//! - 名字以 `.` 开头的**子目录**（`.ULL` / `.git` / `.minecraft` 这些不是玩家放启动器的位置；
//!   父目录自己的 `.minecraft` 单独探测，不受这条影响）；
//! - 规则③只探一个固定路径 `<exe 目录>/.minecraft`，不扫 exe 目录的兄弟。
//!
//! # 已知限制：锚点是 `game_home.parent()`（不改行为，写清楚）
//!
//! 规则②只扫**配置的 `game_home` 的父目录**。如果 ULL 自己装在子目录里
//! （如 `D:/MC/ULL/ULL.exe`，数据根是 `D:/MC/ULL`），玩家放在**上一层**的
//! `D:/MC/HMCL/.minecraft` 不会被扫到——规则②看的是 `D:/MC/ULL/*/.minecraft`。
//! 不往上再爬一层是刻意的：再往上会把 `D:/` 这类大目录也当成「启动器父目录」扫一遍；
//! 这类布局请把数据根设在 `D:/MC`（或把 ULL 放到那一层）。规则③只补 exe 同级。
//!
//! # 只读纪律
//!
//! 全程只有 `read_dir` / `metadata`：不建目录、不写一个字节。发现的是**别人的**数据目录，
//! 写进去等于篡改第三方启动器的数据（M274 的只读纪律同样适用）。
//! 读不出来的目录（无权限 / 坏链接 / 半路消失）**跳过而不 panic**：错误收进
//! [`Finding::errors`]，由 [`discover`] 写一行 `[multiroot]` 日志，实例页照常出其余根。
//!
//! # 去重
//!
//! 本文件**不去重**：同一个物理目录可能同时被规则②和③命中（`exe` 就在父目录里），也可能
//! 与配置根 / 官方根重合。归一化比较键与去重统一在 [`super::roots::all`]（`key_of` 是唯一
//! 判据，规范化 `canonicalize` 之后比较，见那个模块的文档）。

use std::path::{Path, PathBuf};

/// 一次发现的结果：候选根（可能重复、可能与配置/官方根重合）+ 读失败记录。
#[derive(Debug, Default)]
pub(in crate::host) struct Finding {
    /// 候选游戏根（`versions/` 所在目录）；顺序 = 规则②在前、规则③在后。
    pub roots: Vec<PathBuf>,
    /// 读不出来的路径 + 原因（调用方写日志用；一条都不丢，方便排障）。
    pub errors: Vec<(PathBuf, String)>,
}

/// 规则②③合起来跑一遍，并把读失败写成 `[multiroot]` 日志。
///
/// 这是产品入口（[`super::super::env::HostEnv::from_data`] 调它）。纯函数是
/// [`collect`]：不给 IO 之外加任何副作用，用例可以直接验候选与错误。
pub(in crate::host) fn discover(game_home: &Path, exe_dir: Option<&Path>) -> Vec<PathBuf> {
    let finding = collect(game_home, exe_dir);
    for (path, error) in &finding.errors {
        unlucky_core::launch::launcher_log::record(
            "multiroot",
            &format!(
                "发现游戏根时跳过读不出来的目录 `{}`：{error}",
                path.display()
            ),
        );
    }
    finding.roots
}

/// 规则②+③：候选根 + 错误（不写日志、不落盘）。
pub(in crate::host) fn collect(game_home: &Path, exe_dir: Option<&Path>) -> Finding {
    let mut finding = sibling_minecraft_roots(game_home);
    if let Some(exe_dir) = exe_dir {
        let candidate = exe_dir.join(".minecraft");
        match probe_dir(&candidate) {
            Ok(true) => finding.roots.push(candidate),
            Ok(false) => {}
            Err(error) => finding.errors.push((candidate, error.to_string())),
        }
    }
    finding
}

/// 规则②：`game_home` 的父目录及其直接子目录里的 `.minecraft`（深度 2，只读）。
///
/// 父目录自己的 `.minecraft` **永远先探一次**：配置了 `core.game_home` 覆盖的用户可能把
/// 游戏目录指到别处，而 `<父>/.minecraft` 仍是那台机器上最正统的那个根。
/// 子目录里以 `.` 开头的跳过（见模块文档的排除项）。
///
/// 返回的候选**未去重**：配置根、官方根、规则③都可能与它重合，比较与去重在
/// [`super::roots::all`]。
pub(in crate::host) fn sibling_minecraft_roots(game_home: &Path) -> Finding {
    let mut finding = Finding::default();
    let Some(parent) = game_home.parent() else {
        return finding;
    };
    let direct = parent.join(".minecraft");
    match probe_dir(&direct) {
        Ok(true) => finding.roots.push(direct),
        Ok(false) => {}
        Err(error) => finding.errors.push((direct, error.to_string())),
    }
    let entries = match std::fs::read_dir(parent) {
        Ok(entries) => entries,
        // 全新 custom / 便携根第一次构造 `HostEnv` 时父目录可能还不存在：这不是错误。
        // 若这里记一条错，`record` 会 `create_dir_all(<.ULL>/logs)`，等于「一启动就写盘」，
        // 还会打一行误导性的「发现游戏根时跳过……」——与 `probe_dir` 的 NotFound 同口径静默跳过。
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
        // 只 probe 会把「没权限」静默当成「没有这个启动器」，任务④要的日志就丢了。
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
                Ok(true) => finding.roots.push(candidate),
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
/// 于是「没权限」会静默消失、任务④要求的日志就永远没有落点。
fn probe_dir(path: &Path) -> std::io::Result<bool> {
    match std::fs::metadata(path) {
        Ok(metadata) => Ok(metadata.is_dir()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}
