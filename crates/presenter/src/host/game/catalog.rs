//! 实例快照的**合成**：`profiles.json` ∪ 盘上的 `versions/*` → [`InstanceSummary`]。
//!
//! M679 从 `game.rs` 整块搬出（那个文件贴着 400 行硬线，而这一轮要往里加 `run_dir` 子模块）：
//! **纯搬移**——每个函数体、每一行签名都与搬移前逐行相同；对外路径靠 `game.rs` 的 `pub use`
//! 保住（`host::game::instances` / `describe_version` / `isolation_of` / `last_played` 不变）。
//!
//! 判据与不变量（并集 / 多根 / 只读 / 档案优先 / 坏东西不当实例）仍以 [`instances`] 的文档为准。

use std::collections::BTreeMap;

use unlucky_core::game::install::instance::read_instance_config;
use unlucky_core::game::{GameLayout, InstanceProfile, VersionJson};

use crate::dto::{InstanceRuntime, InstanceSource, InstanceSummary, LoaderInfo};

use super::super::env::HostEnv;
use super::{discovered, loader_from_id, profiles, roots};

/// 全会话索引里「每个实例最近一次启动」的时间串（`logs/` + 旧家合并）。
pub fn last_played(env: &HostEnv) -> BTreeMap<String, String> {
    let entries = super::super::logs::entries(env);
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    for entry in entries {
        if entry.instance_id.is_empty() || entry.started_at.is_empty() {
            continue;
        }
        let current = map.get(&entry.instance_id);
        if current.is_none_or(|existing| existing.as_str() < entry.started_at.as_str()) {
            map.insert(entry.instance_id.clone(), entry.started_at.clone());
        }
    }
    map
}

/// 版本 JSON 的继承链根 id + 加载器（读不到返回 `(version_id, 原版)`）。
///
/// **按传入的那个根读**（M274）：外部实例的版本清单在自己那个根下，拿配置根去读会读空。
pub fn describe_version(game: &GameLayout, version_id: &str) -> (String, LoaderInfo) {
    let loader = loader_from_id(version_id);
    let mut current = version_id.to_string();
    let mut seen = 0;
    while seen < 16 {
        seen += 1;
        let path = game.version_json(&current);
        let Ok(text) = std::fs::read_to_string(&path) else {
            break;
        };
        let Ok(json) = VersionJson::from_json_str(&text) else {
            break;
        };
        match json.inherits_from {
            Some(parent) if !parent.is_empty() => current = parent,
            _ => break,
        }
    }
    (current, loader)
}

/// 实例的隔离档位（实例文件优先，缺省 = [`super::base_mode`]）。
///
/// `game` 是这个实例**自己那个根**的布局（多根之后同一个版本 id 在两个根里可以有不同基底档）。
pub fn isolation_of(env: &HostEnv, game: &GameLayout, id: &str, version_id: &str) -> String {
    let base = super::base_mode(env, game, id, version_id);
    match read_instance_config(&env.layout, id) {
        Ok(Some(config)) => config.effective_isolation(base).as_str().to_string(),
        _ => base.as_str().to_string(),
    }
}

/// 实例快照：**档案 ∪ 盘上的版本目录**（M273），版本目录来自**多个游戏根**（M274）。
///
/// ## 为什么是并集（M273）
///
/// 用户实测：HMCL 能看见 `<.minecraft>/versions/樱落怡然客户端`，ULL 的实例页却是空的——
/// 因为这里以前只列 `profiles.json` 里的档案。第三方启动器（HMCL / PCL / 官方启动器）把实例
/// 存在 `versions/<id>/<id>.json`，**没有**我们的档案记录。只读档案 ⇒ 已装好的实例在界面上
/// 不存在，用户以为「读不到这个 .minecraft」。
///
/// ## 为什么是多个根（M274）
///
/// 官方启动器用的是 `%APPDATA%\.minecraft`，便携模式的 ULL 用的是 `<exe>/.minecraft`——**两个
/// 不同的目录**。只扫配置根等于「装了官方启动器也看不见它的实例」。所以这里遍历
/// `roots::all(env)`：配置根 + 官方启动器的标准位置（规范化真实路径去重，见 `roots::key_of`）。
///
/// 那一批根里**只有配置根**有档案语义：`profiles.json` 的 `version_id` 指的是配置根下的版本，
/// 所以「已被档案绑定 ⇒ 不重复列」这条只对配置根成立；别的根里的同名版本是**另一个实例**
/// （id 里带着根，见 `discovered::external_instance_id`）。
///
/// ## 三条不变量
///
/// 1. **只读**：合成视图不建目录、不写 `profiles.json`、不碰任何 `versions/` 里一个字节
///    （`instances()` 会被每次刷新调用，写盘会变成「一打开启动器就改别人的文件夹」）；
/// 2. **档案优先**：配置根里某个版本已经有档案绑定（不论档案 id 是什么）⇒ 只按档案出**一条**，
///    不重复挂合成视图（用户改过的名字/隔离档不会因为盘上有同名版本被顶掉）；
/// 3. **坏东西不当实例**：清单缺 / JSON 坏 / `id` 与目录名不一致 / 缺父版本 / 越界符号链接
///    ⇒ 不进列表（`AdoptCandidate::adoptable()`）；某个根整个读不出来也只是少列它那几条，
///    不让实例页因此报错。
pub fn instances(env: &HostEnv) -> Vec<InstanceSummary> {
    let profiles = profiles(env);
    let played = last_played(env);
    // **每个根只扫一遍**（M274 r1 复审 P2-1）：这一拍的「根 × 版本」清单读一次，之后
    // ①每份档案属于哪个根、②它是否占住配置根的同名版本，都是内存查表。
    // 反查写进循环里是 `#根 × (1 + #ext 档案)` 次全树扫描——官方根 200 版本 + 10 份 ext 档案
    // 时 `instances()` 会从 236ms 涨到 1.35s（复审实测 ×5.7）。
    let found = discovered::Found::scan(env);
    let mut homes: Vec<Option<roots::GameRoot>> = Vec::with_capacity(profiles.profiles.len());
    let mut bound: Vec<&str> = Vec::new();
    for profile in &profiles.profiles {
        // 两件事用**同一份**判据（`binds_configured_root` 与写盘那道门共用一个函数）：
        // ① 这条档案属于哪个根（磁贴按它描述自己）；② 它是否占住配置根的同名版本。
        if discovered::binds_configured_root(&found, profile) {
            bound.push(profile.version_id.as_str());
        }
        homes.push(
            found
                .find(profile.id.as_str())
                .map(|(root, _)| root.clone()),
        );
    }
    let mut snapshot: Vec<InstanceSummary> = profiles
        .profiles
        .iter()
        .zip(&homes)
        .map(|(profile, home)| profile_summary(env, profile, home.as_ref(), &played))
        .collect();
    let known: Vec<&str> = profiles
        .profiles
        .iter()
        .map(|profile| profile.id.as_str())
        .collect();
    for (root, versions) in found.roots() {
        let configured = root.configured();
        for version_id in versions {
            let id = discovered::external_instance_id(root.key(), version_id);
            if known.contains(&id.as_str()) {
                continue;
            }
            if configured && bound.contains(&version_id.as_str()) {
                continue;
            }
            snapshot.push(discovered::external_summary(env, root, version_id, &played));
        }
    }
    snapshot
}

/// 一条档案 → 磁贴（档案路径的唯一翻译点）。
///
/// `home` 是这条档案**自己那个根**（[`discovered::Found`] 查出来的；`None` = 配置根）：
/// 懒创建出来的 `ext-` 档案可能属于官方根，那时「版本在不在盘上 / 隔离档 / MC 版本 / 版本门槛」
/// 都必须按那个根算——否则磁贴说「文件缺失 · 共用目录」，而存档与启动实际读的是官方根
/// （M274 r1 复审 P1-1：显示与行为分叉，最坏的一种）。
///
/// M646：`source` / `root_path` 也从**同一个根对象**来（`GameRoot::source`），不从档案字段猜。
fn profile_summary(
    env: &HostEnv,
    profile: &InstanceProfile,
    home: Option<&roots::GameRoot>,
    played: &BTreeMap<String, String>,
) -> InstanceSummary {
    let version_id = profile.version_id.clone();
    let game = home.map_or(&env.game, roots::GameRoot::game);
    let (mc_version, loader) = describe_version(game, &version_id);
    let id = profile.id.as_str();
    InstanceSummary {
        id: id.to_string(),
        name: profile.name.clone(),
        mc_version,
        loader,
        last_played: played.get(id).cloned(),
        runtime: InstanceRuntime::Idle,
        icon: None,
        isolation: isolation_of(env, game, id, &version_id),
        version_present: game.is_version_installed(&version_id),
        launch: super::super::launch_args::view(env, game, id, &version_id),
        version_id,
        // M646：来源与展示路径都从**根对象**取；反查落空（老档案 / 根暂时不可登记）按配置根口径。
        source: home.map_or(InstanceSource::Configured, roots::GameRoot::source),
        root_path: home.map_or_else(
            || env.game.root().to_path_buf(),
            |root| root.path().to_path_buf(),
        ),
    }
}
