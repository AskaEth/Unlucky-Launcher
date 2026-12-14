//! 规则②③：非配置根的游戏根**只读发现**（M647）：**扫描判据委托给 core**（M718）。
//!
//! 用户原话：「有些玩家喜欢在同一个 `.minecraft` 上级目录放置多个启动器，我们要确保完好的
//! 兼容性。」官方启动器的标准位置是规则①，由 [`super::super::env::HostEnv::standard_game`]
//! 提供（`core::platform::paths::standard_game_home`，M274）。规则②③的扫描本身在
//! [`unlucky_core::game::roots::discover`]：
//!
//! | 规则 | 输入 | 找出什么 |
//! |---|---|---|
//! | ② 同级目录 | 配置的 `game_home`（通常 `<父>/.minecraft`） | `<父>/.minecraft` + `<父>/<启动器>/.minecraft` |
//! | ③ exe 便携 | 可执行文件目录 | `<exe 目录>/.minecraft` |
//!
//! 扫描深度、排除项（非目录 / 名字以 `.` 开头的子目录）、「为什么父目录不存在不算错误」的
//! 取舍全在 core 那份实现里；本文件只剩两件事：
//!
//! 1. **读失败写成 `[multiroot]` 日志**（core 刻意不打日志：纯计算好测，写盘/日志留给调用方）；
//! 2. 返回形状：core 给的是 [`unlucky_core::game::roots::RootCandidate`]（带命中的规则），
//!    presenter 的调用方只要路径（去重与来源分类在 [`super::roots`]），这里做一次翻译。
//!
//! # 只读纪律
//!
//! 全程只有 `read_dir` / `metadata`：不建目录、不写一个字节（core 保证）。发现的是**别人的**
//! 数据目录，写进去等于篡改第三方启动器的数据（M274 的只读纪律同样适用）。读不出来的目录
//! （无权限 / 坏链接 / 半路消失）**跳过而不 panic**：错误收进 [`Finding::errors`]，由
//! [`discover`] 写一行日志，实例页照常出其余根。
//!
//! # 去重
//!
//! 本文件**不去重**：同一个物理目录可能同时被规则②和③命中（`exe` 就在父目录里），也可能
//! 与配置根 / 官方根重合。归一化比较键与去重统一在 [`super::roots::all`]（[`super::roots::key_of`]
//! 是唯一判据，core 的规范化 `canonicalize` 之后比较）。

use std::path::{Path, PathBuf};

/// 一次发现的结果：候选根（可能重复、可能与配置/官方根重合）+ 读失败记录。
#[derive(Debug, Default)]
pub(in crate::host) struct Finding {
    /// 候选游戏根（`versions/` 所在目录）；顺序 = 规则②在前、规则③在后。
    pub roots: Vec<PathBuf>,
    /// 读不出来的路径 + 原因（调用方写日志用；一条都不丢，方便排障）。
    pub errors: Vec<(PathBuf, String)>,
}

impl From<unlucky_core::game::roots::Finding> for Finding {
    fn from(finding: unlucky_core::game::roots::Finding) -> Self {
        Self {
            roots: finding
                .roots
                .into_iter()
                .map(|candidate| candidate.path)
                .collect(),
            errors: finding.errors,
        }
    }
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
///
/// 扫描与错误收集全在 [`unlucky_core::game::roots::discover`]；这里只换返回形状。
pub(in crate::host) fn collect(game_home: &Path, exe_dir: Option<&Path>) -> Finding {
    unlucky_core::game::roots::discover(game_home, exe_dir).into()
}
