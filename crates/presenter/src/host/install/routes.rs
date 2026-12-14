//! 两条安装路线（原版 / 加载器）——M105 从 `install.rs` 搬出，守 400 行硬线。
//!
//! 搬移是**纯搬移**：函数体一行没改，只多了本文件自己的 `use`。
//! 父模块（`install`）的项对子模块可见，所以 `Job` / `cancel_reason` / `job_error` /
//! `ensure_complete` / `stage_keyed` 一律按规定可见性直接用。
//!
//! M684：两条路线都返回 [`Reason`]（稳定码 + args），中文句在 `catalog/toast.rs`。

use std::sync::atomic::Ordering;
use std::sync::Arc;

use unlucky_core::addon::loader::{
    LoaderInstallPlan, LoaderKind as CoreLoaderKind, LoaderPlanInput, LoaderSource,
};
use unlucky_core::download::blocking::block_on;
use unlucky_core::download::cache::now_ms;
use unlucky_core::download::DownloadEngine;
use unlucky_core::game::arguments::Environment;
use unlucky_core::game::install::{execute_with_cancel, InstallPlan, PlanInput, RemoteSource};

use crate::dto::{
    install_plain_reason, install_reason, CreateRequest, InstallStage, LoaderKind, Reason,
    INSTALL_METER_LOCK_CODE, INSTALL_PLAN_INCOMPLETE_CODE, INSTALL_STAGE_DOWNLOADING_CODE,
    INSTALL_STAGE_LOADER_DOWNLOADING_CODE, INSTALL_UNKNOWN_LOADER_CODE,
};

use super::super::install_processors::{self, StageInput};
use super::super::meter::sink_for;
use super::{
    cancel_reason, ensure_complete, install_error, job_error, stage_keyed, Job, CONCURRENCY,
};

/// 原版安装（`resolve → plan → [prefetch 资源索引] → execute`）。
pub(super) fn install_vanilla(
    job: &Job<'_>,
    engine: &DownloadEngine,
    request: &CreateRequest,
) -> Result<String, Reason> {
    let env = job.env;
    let version = request.version.trim();
    let meta_cache = env.layout.meta_cache();
    let now = now_ms();
    let sink = sink_for(job.tx.clone(), Arc::clone(job.meter));
    block_on(async {
        let source = RemoteSource::new(engine, &env.game, &meta_cache, now);
        let resolved = source.resolve(version).await.map_err(install_error)?;
        let fetched = match resolved
            .asset_index
            .as_ref()
            .filter(|index| index.url.is_some())
        {
            Some(reference) => {
                let (index, bytes) = source.asset_index(reference).await.map_err(install_error)?;
                Some((index, env.game.asset_index(&reference.id), bytes))
            }
            None => None,
        };
        let mut plan = InstallPlan::build(PlanInput {
            layout: &env.game,
            version_id: version,
            resolved: &resolved,
            asset_index: fetched.as_ref().map(|(index, _, _)| index),
            environment: &Environment::host(),
        })
        .map_err(|error| Reason::prose(error.to_string()))?;
        if let Some((_, dest, bytes)) = fetched {
            plan.prefetch(dest, bytes);
        }
        if !plan.is_installable() {
            return Err(install_reason(
                INSTALL_PLAN_INCOMPLETE_CODE,
                vec![
                    ("version", version.to_string()),
                    ("warnings", plan.warnings.join(", ")),
                ],
            ));
        }
        let (bytes_total, _) = plan.total_bytes();
        {
            let mut guard = job
                .meter
                .lock()
                .map_err(|_| install_plain_reason(INSTALL_METER_LOCK_CODE))?;
            guard.progress.files_total = u64::try_from(plan.file_count()).unwrap_or(u64::MAX);
            guard.progress.bytes_total = bytes_total;
            stage_keyed(
                &mut guard,
                InstallStage::Downloading,
                install_reason(
                    INSTALL_STAGE_DOWNLOADING_CODE,
                    vec![("count", plan.file_count().to_string())],
                ),
            );
        }
        if job.cancel.load(Ordering::SeqCst) {
            return Err(cancel_reason());
        }
        let report = execute_with_cancel(
            engine,
            &plan,
            CONCURRENCY,
            Some(sink),
            Some(job.cancel.as_ref()),
        )
        .await
        .map_err(|error| job_error(job, error))?;
        job.journal_report(&report);
        ensure_complete(&report)?;
        Ok::<String, Reason>(version.to_string())
    })
}

/// 加载器安装（原版前置 → installer processors → 加载器库 → 版本 JSON 落盘）。
pub(super) fn install_loader(
    job: &Job<'_>,
    engine: &DownloadEngine,
    request: &CreateRequest,
) -> Result<String, Reason> {
    let env = job.env;
    let version = request.version.trim();
    let kind = CoreLoaderKind::parse(request.loader.as_str()).ok_or_else(|| {
        install_reason(
            INSTALL_UNKNOWN_LOADER_CODE,
            vec![("loader", request.loader.as_str().to_string())],
        )
    })?;
    let meta_cache = env.layout.meta_cache();
    let loader_version = request.loader_version.trim().to_string();
    let explicit = (!loader_version.is_empty()).then_some(loader_version.as_str());
    let release = block_on(async {
        LoaderSource::new(engine, &meta_cache)
            .resolve(kind, version, explicit)
            .await
    })
    .map_err(|error| Reason::prose(error.to_string()))?;
    job.journal.line(&format!(
        "加载器解析：{} {} → {}",
        release.kind.label(),
        release.loader_version,
        release.version_id
    ));

    let plan = LoaderInstallPlan::build(LoaderPlanInput {
        layout: &env.game,
        release: &release,
        environment: &Environment::host(),
        // 向导/下载页只能装「叠在原版上」的层（CreateRequest 没有父版本槽位），
        // 所以父版本恒等于原版版本；真装缺原版时由下面的 `vanilla_install_needed` 补装。
        parent_installed: env.game.is_version_installed(&release.parent_version_id),
    })
    .map_err(|error| Reason::prose(error.to_string()))?;
    if plan.vanilla_install_needed {
        let mut vanilla = request.clone();
        vanilla.loader = LoaderKind::Vanilla;
        install_vanilla(job, engine, &vanilla)?;
    }
    // 两段（加载器库 + 处理器依赖库）在动手前一次预记账：进度条只走一条单调曲线，
    // 处理器依赖库下完不会先满格、再在加载器库开始时回落到一半。
    {
        let mut guard = job
            .meter
            .lock()
            .map_err(|_| install_plain_reason(INSTALL_METER_LOCK_CODE))?;
        let (bytes, _) = plan.install.total_bytes();
        guard.expect(plan.files().len(), bytes);
    }
    // Forge/NeoForge：installer processors 必须先跑完，`execute` 才允许写版本 JSON。
    if release.requires_installer() {
        let input = StageInput {
            kind: release.kind,
            mc_version: &release.mc_version,
            version_id: &release.version_id,
            profile: release.install_profile.as_ref(),
            installer: release.installer.as_deref(),
            installed: env.game.is_version_installed(&release.version_id),
        };
        // `None` = 这一版不需要跑处理器（版本 JSON 已在盘上 / profile 没有 client 侧步骤），
        // 进度与日志都由处理器段自己写全，这里只消费返回值。
        let _ = install_processors::stage(
            env,
            engine,
            &input,
            &install_processors::CORE,
            &job.reporter(),
            job.cancel,
        )?;
    }
    {
        let mut guard = job
            .meter
            .lock()
            .map_err(|_| install_plain_reason(INSTALL_METER_LOCK_CODE))?;
        stage_keyed(
            &mut guard,
            InstallStage::Downloading,
            install_reason(
                INSTALL_STAGE_LOADER_DOWNLOADING_CODE,
                vec![("count", plan.files().len().to_string())],
            ),
        );
    }
    if job.cancel.load(Ordering::SeqCst) {
        return Err(cancel_reason());
    }
    let sink = sink_for(job.tx.clone(), Arc::clone(job.meter));
    let report = block_on(async {
        execute_with_cancel(
            engine,
            &plan.install,
            CONCURRENCY,
            Some(sink),
            Some(job.cancel.as_ref()),
        )
        .await
    })
    .map_err(|error| job_error(job, error))?;
    job.journal_report(&report);
    ensure_complete(&report)?;
    Ok(release.version_id)
}
