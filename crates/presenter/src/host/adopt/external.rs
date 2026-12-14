//! 多游戏根（M729）：根选择器、外部根的扫描，以及外部根走 `adopt::import` 的三段。
//!
//! # 两条路径，判据只有一条
//!
//! | 选中的根 | 扫描 | 预检 / 确认 | 档案 id |
//! |---|---|---|---|
//! | 配置根（`None` 或它的路径） | `adopt::scan` | `adopt::plan` / `adopt::adopt` | UUID（M223 行为不变） |
//! | 其它根（官方根 / 规则②③ / 用户额外根） | `adopt::scan` | `adopt::import` | `ext-<fnv64(根键, 版本)>`（与 CLI 同源） |
//!
//! 判据是**规范化比较键**（`core::game::roots::key_of`），不是路径字面量：同一个根的大小写 /
//! 分隔符写法都算同一个。根必须在发现表里（[`discovered`]）才受理，否则回
//! `adopt_import_root_not_discovered`——id 反查不回根时，「导入成功」之后启动会去配置根找版本。
//!
//! # 零写入
//!
//! 扫描与预检（`import` 的 `dry_run`）只读外部根；确认只写 ULL 自己的 `profiles.json` +
//! `config/instances/<ext>.json`（+ 缺省运行目录），外部根的 `versions/` 一个字节都不动。
//!
//! # 已导入的（`ext-` 档案已在盘上）
//!
//! `import` 幂等地返回 `already_imported`、`plan = None`。这时回程仍要给出**运行目录**——
//! 它是 `config/instances/<ext>.json` 按 D20 覆盖链派生出来的（缺设置文件就是全局
//! `instances.mode`），与启动链路读的是同一份事实。预检阶段就命中幂等时同样直接回 `Done`
//! （界面说「已导入」，不画一个注定不写盘的确认页）。

use std::path::PathBuf;

use unlucky_core::game::adopt::{self, AdoptError, AdoptPlan, ImportOutcome, ImportRequest};
use unlucky_core::game::install::instance::{read_instance_config, Isolation};
use unlucky_core::game::isolation::derive_game_dir;
use unlucky_core::game::layout::GameLayout;
use unlucky_core::game::roots::{self as core_roots, DiscoveryRule, RootCandidate, RootSource};
use unlucky_core::launch::time::{format_rfc3339_millis, now};

use crate::dto::{
    AdoptDoneView, AdoptEvent, AdoptRequestView, AdoptRootView, AdoptScanView, AdoptTargetView,
    InstanceSource,
};

use super::super::env::HostEnv;
use super::{candidate_view, done_view, failure_view, plan_view, Mode};

/// 面板根选择器的一项：配置根 / 官方根 / 规则②③（顺序与来源 = 实例页同一份发现表）。
pub(super) fn root_views(env: &HostEnv) -> Vec<AdoptRootView> {
    discovered(env)
        .into_iter()
        .map(|root| AdoptRootView {
            path: root.path().to_path_buf(),
            source: source_view(root.source()),
        })
        .collect()
}

/// 请求里的路径 → 那个根的游戏布局（`None` / 空串 = 配置根）。
///
/// # Errors
///
/// 路径不在发现表里：`AdoptError::ImportRootNotDiscovered`（不猜、不创建）。
pub(super) fn resolve_root(
    env: &HostEnv,
    source_root: Option<&str>,
) -> Result<GameLayout, AdoptError> {
    let Some(raw) = source_root.map(str::trim).filter(|raw| !raw.is_empty()) else {
        return Ok(env.game.clone());
    };
    let requested = PathBuf::from(raw);
    let key = core_roots::key_of(&requested);
    discovered(env)
        .into_iter()
        .find(|root| root.key() == key)
        .map(|root| root.game().clone())
        .ok_or(AdoptError::ImportRootNotDiscovered { root: requested })
}

/// 扫描一次（只读），回程里带根表与这次扫描的根。
///
/// # Errors
///
/// 根不在发现表里 / 读 `versions/` 失败（与 M223 同一批码）。
pub(super) fn scan_event(
    env: &HostEnv,
    source_root: Option<&str>,
) -> Result<AdoptEvent, AdoptError> {
    let game = resolve_root(env, source_root)?;
    let scan = adopt::scan(&game, &env.layout)?;
    let external_key = external_root_key(env, &game);
    Ok(AdoptEvent::Scan(Box::new(AdoptScanView {
        versions_dir: scan.versions_dir,
        source_root: Some(game.root().to_path_buf()),
        roots: root_views(env),
        candidates: scan
            .candidates
            .iter()
            .map(|candidate| candidate_view(candidate, external_key.as_deref()))
            .collect(),
    })))
}

/// 预检（零写盘）或确认：按选中的根分派到 `adopt`（配置根）或 `import`（其它根）。
pub(super) fn adopt_event(env: &HostEnv, request: &AdoptRequestView, mode: Mode) -> AdoptEvent {
    let game = match resolve_root(env, request.source_root.as_deref()) {
        Ok(game) => game,
        Err(error) => return AdoptEvent::Failed(Box::new(failure_view(error))),
    };
    if external_root_key(env, &game).is_some() {
        import_event(env, &game, request, mode)
    } else {
        configured_event(env, request, mode)
    }
}

/// 配置根：M223 的三段（`plan` / `adopt`，UUID 档案）。
fn configured_event(env: &HostEnv, request: &AdoptRequestView, mode: Mode) -> AdoptEvent {
    let request = super::core_request(request.clone());
    match mode {
        Mode::Preview => match adopt::plan(&env.game, &env.layout, &request) {
            Ok(plan) => AdoptEvent::Planned(Box::new(plan_view(plan))),
            Err(error) => AdoptEvent::Failed(Box::new(failure_view(error))),
        },
        Mode::Confirm => match adopt::adopt(&env.game, &env.layout, &request) {
            Ok(outcome) => AdoptEvent::Done(Box::new(done_view(outcome))),
            Err(error) => AdoptEvent::Failed(Box::new(failure_view(error))),
        },
    }
}

/// 外部根：`import`（`ext-` 档案；`dry_run` 就是预检）。
fn import_event(
    env: &HostEnv,
    game: &GameLayout,
    request: &AdoptRequestView,
    mode: Mode,
) -> AdoptEvent {
    let request = import_request(request, game.clone(), mode);
    let outcome = match adopt::import(&env.layout, &import_roots(env), &request) {
        Ok(outcome) => outcome,
        Err(error) => return AdoptEvent::Failed(Box::new(failure_view(error))),
    };
    match (&outcome.plan, mode) {
        (Some(plan), Mode::Preview) => AdoptEvent::Planned(Box::new(plan_view(plan.clone()))),
        (Some(plan), Mode::Confirm) => AdoptEvent::Done(Box::new(done_imported(&outcome, plan))),
        // 幂等：第二次导入不跑 `plan`（零写入），运行目录按实例设置 / 全局默认派生。
        (None, _) => match done_already_imported(env, game, &outcome) {
            Ok(done) => AdoptEvent::Done(Box::new(done)),
            Err(error) => AdoptEvent::Failed(Box::new(failure_view(error))),
        },
    }
}

/// 视图请求 → `ImportRequest`（三档目标映射到 `Isolation`；`instance_dir` 是缺省 = 不指定）。
fn import_request(view: &AdoptRequestView, game: GameLayout, mode: Mode) -> ImportRequest {
    let isolation = match view.target {
        AdoptTargetView::InstanceDir => None,
        AdoptTargetView::Shared => Some(Isolation::Shared),
        AdoptTargetView::VersionDir => Some(Isolation::Isolated),
    };
    ImportRequest {
        game,
        version_id: view.version_id.clone(),
        name: view.name.clone().filter(|name| !name.trim().is_empty()),
        isolation,
        game_dir: None,
        dry_run: mode == Mode::Preview,
        created_at: Some(format_rfc3339_millis(now())),
    }
}

/// 全部游戏根（配置根在前、官方根随后、规则②③再次、用户额外根最后；顺序与去重全在 core 的
/// `all_from_with_extra`）。
///
/// `HostEnv.discovered_games` 只装路径、不保留命中的规则，标成 `Sibling` 不影响分类结果
/// （规则②③与额外根都翻成 [`InstanceSource::Extra`]，与实例页 `host::game::roots` 同一条口径）。
fn discovered(env: &HostEnv) -> Vec<core_roots::GameRoot> {
    let candidates = env
        .discovered_games
        .iter()
        .map(|path| RootCandidate {
            path: path.clone(),
            rule: DiscoveryRule::Sibling,
        })
        .collect::<Vec<_>>();
    core_roots::all_from_with_extra(
        &env.game,
        env.standard_game.as_deref(),
        &candidates,
        &extra_roots(env),
    )
}

/// 用户手写的额外根（`game.extra_roots`，M737）：**现读**设置文件，坏值逐条交给 core 丢掉。
///
/// 与实例页发现（`host::game::roots`）同一套解析：每次发现都读一遍，不另造缓存，于是设置里删掉
/// 的根当拍从列表消失（core 的 `all_from_with_extra` 还会复查 `is_dir()`，被删 / 改名的目录跳过）。
fn extra_roots(env: &HostEnv) -> Vec<PathBuf> {
    env.store()
        .effective(unlucky_core::setting::keys::game::KEY_EXTRA_ROOTS)
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default()
}

/// core 的来源分类 → 界面三档（与实例页同一套词表）。
fn source_view(source: RootSource) -> InstanceSource {
    match source {
        RootSource::Configured => InstanceSource::Configured,
        RootSource::Official => InstanceSource::Official,
        RootSource::Sibling | RootSource::Portable | RootSource::Extra => InstanceSource::Extra,
    }
}

/// core 的根表（`import` 只认 core 的 `GameRoot`）。
fn import_roots(env: &HostEnv) -> Vec<core_roots::GameRoot> {
    discovered(env)
}

/// 这次选中的根是外部根时返回它的比较键（配置根返回 `None`）。
fn external_root_key(env: &HostEnv, game: &GameLayout) -> Option<String> {
    let key = core_roots::key_of(game.root());
    (key != core_roots::key_of(env.game.root())).then_some(key)
}

/// `import` 真写盘的那一支：`plan` 就是刚落盘的那份落点。
fn done_imported(outcome: &ImportOutcome, plan: &AdoptPlan) -> AdoptDoneView {
    AdoptDoneView {
        instance_id: outcome.instance_id.clone(),
        name: outcome.name.clone(),
        version_id: outcome.version_id.clone(),
        isolation: super::isolation_view(plan.isolation),
        run_dir: plan.run_dir.clone(),
        dir_created: outcome.dir_created,
        notes: outcome.notes.clone(),
    }
}

/// 已导入的 `ext-` 档案：回程仍要给出运行目录（按实例设置 / 全局默认派生，不猜）。
///
/// # Errors
///
/// 读实例设置失败或运行目录派生失败（都是 `adopt_io`）。
fn done_already_imported(
    env: &HostEnv,
    game: &GameLayout,
    outcome: &ImportOutcome,
) -> Result<AdoptDoneView, AdoptError> {
    let config = read_instance_config(&env.layout, &outcome.instance_id)?;
    let global = super::super::game::global_mode(env);
    let derivation = derive_game_dir(game, &outcome.version_id, global, config.as_ref(), None)?;
    Ok(AdoptDoneView {
        instance_id: outcome.instance_id.clone(),
        name: outcome.name.clone(),
        version_id: outcome.version_id.clone(),
        isolation: super::isolation_view(derivation.isolation),
        run_dir: derivation.game_dir,
        dir_created: false,
        notes: outcome.notes.clone(),
    })
}
