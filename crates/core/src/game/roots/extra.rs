//! 用户手动添加的额外游戏根（M737）：`game.extra_roots` 里的路径逐条进根表。
//!
//! 输入是**字符串路径原文**（设置层只校验类型）；本文件只做三件事：存在性 / 目录检查、
//! [`key_of`] 去重、来源标成 [`RootSource::Extra`]。**只读**：不建目录、不写一个字节
//! （与其它发现规则同一条纪律）。
//!
//! 顺序：配置根 → 官方根 → 内置规则②③ → **额外根最后**。额外根与前面任一来源重合时，前者的
//! 分类保留（先到先得），于是「删掉额外根」不会把配置根 / 官方根一起从列表里拿掉。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::{all_from, discover, key_of, GameLayout, GameRoot, RootCandidate, RootSource};

/// 同 [`all_from_with_extra`]，但内置规则②③由 [`discover`] 现扫一遍（[`super::all`] 的带额外根版）。
#[must_use]
pub fn all_with_extra(
    configured: &GameLayout,
    official: Option<&Path>,
    exe_dir: Option<&Path>,
    extra: &[PathBuf],
) -> Vec<GameRoot> {
    let finding = discover(configured.root(), exe_dir);
    all_from_with_extra(configured, official, &finding.roots, extra)
}

/// 全部游戏根 + 用户额外根：顺序与去重判据见模块文档。
///
/// 额外根逐条校验：不存在 / 不是目录 / 与已列出的根同键的一律跳过（配置手改成坏路径不该让实例页
/// 报错或 panic）。来源固定为 [`RootSource::Extra`]。
#[must_use]
pub fn all_from_with_extra(
    configured: &GameLayout,
    official: Option<&Path>,
    discovered: &[RootCandidate],
    extra: &[PathBuf],
) -> Vec<GameRoot> {
    let mut roots = all_from(configured, official, discovered);
    let mut seen: BTreeSet<String> = roots.iter().map(|root| root.key().to_string()).collect();
    for path in extra {
        if !path.is_dir() {
            continue;
        }
        let key = key_of(path);
        if !seen.insert(key) {
            continue;
        }
        roots.push(GameRoot::new(path.clone(), RootSource::Extra));
    }
    roots
}
