//! M654：用户**显式**重扫时重跑一次多根发现，并把结果换进当前 host。
//!
//! # 取证：为什么运行中新建的根扫不到
//!
//! | 环节 | 落点 |
//! |---|---|
//! | 用户点「重新扫描」 | `InstanceMessage::RetryScan` → `AppCommand::RefreshInstances`（`dto/events.rs`） |
//! | host 分支 | `host/dispatch.rs` 的 `AppCommand::RefreshInstances` |
//! | 旧行为 | `CoreHost::retry_scan` → `request_scan` → `spawn_scan(self.env.clone(), …)` |
//! | 扫描读哪个 env | `game::instances(env)` → `roots::all(env)`：`env.standard_game` + `env.discovered_games` |
//!
//! `HostEnv::discovered_games` 只在构造时算一次（`host/env.rs::from_data` 里的
//! `discovery::discover(...)`）。`CoreHost` 装配时拿走一份克隆（`host/mod.rs` 的 `env` 字段），
//! 之后每一趟扫描都克隆同一份；`refresh_instances` / `retry_scan` **都不重建** `HostEnv`。
//! 于是用户在 `D:/MC` 旁边新建 `HMCL/.minecraft` 再点重扫，规则②根本不会再看一眼盘——列表
//! 当然不变。`roots::all` 每趟只对**已经在清单里的候选**复查 `is_dir()`：删掉的根会消失，
//! **新长出来的根不会出现**。
//!
//! 规则①（官方标准位置 `standard_game`）不需要重发现：它是一个只由平台环境变量决定的固定
//! 路径，`roots::all` 每趟都会对它复查 `is_dir()`。本文件重跑的是规则②③
//! （[`super::discovery::discover`]）——与 `HostEnv::from_data` 用的是**同一个纯函数**。
//!
//! # 闸门：只有显式重扫
//!
//! [`rescan`] 的唯一调用点是 `host/dispatch.rs` 的 `AppCommand::RefreshInstances` 分支。
//! `refresh_all` / `refresh_instances` / `refresh_instances_unchanged` / 扫描收尾补跑 / `tick`
//! **都不许**调它：那会把发现变成「每次列表刷新都读一遍父目录」的隐式盘读。判据是
//! `rescan_tests::list_refreshes_do_not_rediscover` 的计数（只数真的跑到 `discover` 的次数）。
//!
//! # env 同步（M647 r1 复审点过的坑）
//!
//! 派去扫描的 env 与 host 手里的 env 必须是**同一份**：[`rescan`] 的顺序是「重建 → 换进
//! `host.env` → 把同一份克隆交给这一趟扫描」。列表看得见的根，`game_for` / 启动反查也一定
//! 看得见。变异判据：删掉 `rescan` 里 `host.env = env.clone();` 这一行 ⇒ 扫描仍用新 env（列表
//! 出现 B），但 `game_for(host.env(), …)` 只认旧 env ⇒
//! `rescan_tests::a_root_created_while_running_appears_after_the_explicit_rescan` 的「启动反查」
//! 那半红。
//!
//! # 可解释性：变化时一行 `[multiroot]` 日志
//!
//! 选**日志**而不是界面提示：重扫是用户显式动作，列表本身已经给出「多了什么」；新增一条 Toast
//! 要新增 i18n 键与 app 层接线，而本 mission 只要求「说明发现了变化」。日志与发现错误同一条
//! 通道（`[multiroot]`），排障时一处能看全。**零变化不记账**——否则每次点重扫都多一行噪音。
//!
//! # 重扫保留什么
//!
//! 只替换 `env.discovered_games` 一个字段：host 的账户 / Java / 安装槽 / 自更新 / 启动中列表 /
//! 已发布快照（扫描回程之前）一律不动。界面的选中实例（按 id 的路由）、来源筛选、搜索、视图
//! 档位与滚动位置也不由 host 触碰——重扫只追加一条 `InstancesChanged` 快照，选中项只要还在
//! 新快照里就仍然选中（app 侧既有判据见 `pages/instances/state.rs` 与
//! `app/update/instances/scan_phase.rs` 的 `a_refresh_after_ready_keeps_the_list_and_the_tree`）。

use std::collections::BTreeMap;
use std::path::PathBuf;

use super::super::env::{exe_dir, HostEnv};
use super::roots;
use crate::host::CoreHost;

/// 一次重扫前后**发现集**的差。
///
/// 比较用 [`roots::key_of`]（与列表去重同一个判据）：大小写 / 斜杠 / 短名 / 联接的不同写法
/// 不会把同一个物理根报成「一增一减」。
#[derive(Debug, Default, PartialEq, Eq)]
pub(in crate::host) struct Change {
    /// 这次新出现的根（按规范化比较键判「新」）
    pub added: Vec<PathBuf>,
    /// 这次不再发现的根（目录没了 / 读不出来）
    pub removed: Vec<PathBuf>,
}

impl Change {
    fn between(before: &[PathBuf], after: &[PathBuf]) -> Self {
        let index = |paths: &[PathBuf]| {
            paths
                .iter()
                .map(|path| (roots::key_of(path), path.clone()))
                .collect::<BTreeMap<_, _>>()
        };
        let before = index(before);
        let after = index(after);
        Self {
            added: after
                .iter()
                .filter(|(key, _)| !before.contains_key(*key))
                .map(|(_, path)| path.clone())
                .collect(),
            removed: before
                .iter()
                .filter(|(key, _)| !after.contains_key(*key))
                .map(|(_, path)| path.clone())
                .collect(),
        }
    }

    fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty()
    }

    /// 变化写一行 `[multiroot]` 日志；零变化什么都不写。
    fn record(&self, total: usize) {
        if self.is_empty() {
            return;
        }
        let list = |paths: &[PathBuf]| {
            paths
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join("、")
        };
        let mut line = format!("重新扫描：当前发现 {total} 个候选根");
        if !self.added.is_empty() {
            line.push_str(&format!(
                "，新增 {} 个（{}）",
                self.added.len(),
                list(&self.added)
            ));
        }
        if !self.removed.is_empty() {
            line.push_str(&format!(
                "，消失 {} 个（{}）",
                self.removed.len(),
                list(&self.removed)
            ));
        }
        unlucky_core::launch::launcher_log::record("multiroot", &line);
    }
}

/// 重扫描的**开关**：截图 / 演示 / 用例通道（`HostEnv::at_root`）把 `standard_game` 清成 `None`，
/// 重扫在那里必须保持「一个根都不发现」——否则同一份用例在装了别的启动器的机器上会变红变绿。
///
/// 这条不等式的另一头由 `host/env/tests.rs::only_the_product_entries_discover_the_official_root`
/// 钉着（`at_root` = `None`，生产入口 = `Some`）。产品路径里 `standard_game` 只会因为平台连
/// `%APPDATA%` / `$HOME` 都算不出来才是 `None`——那种环境连官方启动器都不存在，不重发现无害。
fn discovery_enabled(env: &HostEnv) -> bool {
    env.standard_game.is_some()
}

/// 重跑规则②③，结果换进 `env`；返回发现集的差（通道关闭时 `None`）。
///
/// 与启动时同一条纯函数（[`super::discovery::discover`]），只读：不建目录、不写一个字节。
fn rebuild(env: &mut HostEnv) -> Option<Change> {
    if !discovery_enabled(env) {
        return None;
    }
    #[cfg(test)]
    probe::bump();
    let before = std::mem::take(&mut env.discovered_games);
    let after = super::discovery::discover(&env.data.game_home, exe_dir().as_deref());
    let change = Change::between(&before, &after);
    change.record(after.len());
    env.discovered_games = after;
    Some(change)
}

/// 用户**显式**重扫：重跑发现 → 换进 host → 用同一份 env 派这一趟扫描。
///
/// `RefreshInstances` 同时肩负「扫描挂死后的恢复」语义（M505），所以这里最终仍走
/// [`CoreHost::retry_scan`]（破闸门 + 立刻派新一趟）。重发现只是排在它前面的一步：即使闸门里
/// 有一趟在飞，用户点的这一下也要读到新的根。
pub(in crate::host) fn rescan(host: &mut CoreHost) {
    let mut env = host.env.clone();
    let _ = rebuild(&mut env);
    // 展示（这一趟扫描）与启动反查（`host.env`）必须是同一份 env：删掉这一行就只剩展示更新，
    // 新根在列表里点得着却启动不了（`game_for` 反查不到 → 回落配置根）。
    host.env = env.clone();
    host.retry_scan(env);
}

/// 单测探针：本线程跑到 [`super::discovery::discover`] 的次数（判「列表刷新不重跑发现」）。
#[cfg(test)]
pub(in crate::host) fn rediscoveries_on_current_thread() -> usize {
    probe::count()
}

/// 单测探针：把本线程的计数清零。
#[cfg(test)]
pub(in crate::host) fn reset_rediscoveries() {
    probe::reset();
}

#[cfg(test)]
mod probe {
    use std::cell::Cell;

    thread_local! {
        static COUNT: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn bump() {
        COUNT.with(|count| count.set(count.get() + 1));
    }

    pub(super) fn reset() {
        COUNT.with(|count| count.set(0));
    }

    pub(super) fn count() -> usize {
        COUNT.with(Cell::get)
    }
}
