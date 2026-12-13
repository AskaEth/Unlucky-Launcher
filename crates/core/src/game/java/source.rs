//! 版本查询的发行版分派 + 回退链记录（D23）。
//!
//! 两件事：
//!
//! 1. [`fetch`]：把一次「某发行版某大版本的最新 GA」查询分派给对应实现——
//!    Temurin 走 `api.adoptium.net`（v1 既有），Oracle / MS / Zulu 各走自己的源表；
//! 2. [`ChainLog`]：按用户优先级依次尝试时，**每一跳的结果与降级原因**都记下来。
//!    这份记录直接进 `--json` 与事件流，是「为什么最后装的是 MS 而不是 Temurin」的唯一解释。
//!
//! 回退的粒度是**发行版级**（D23 原话）：版本不存在、镜像全 4xx、校验失败都算这一家失败，
//! 换下一家；同一家内部的镜像换源（TUNA→官方、华为云→南大）仍然归 `core::download` 引擎管。

use super::api;
use super::catalog;
use super::error::{JavaError, JavaErrorKind};
use super::microsoft;
use super::oracle;
use super::release::JdkRelease;
use super::target::AdoptiumTarget;
use super::vendor::JdkVendor;
use super::zulu;
use crate::download::stall::Deadlines;
use crate::download::{DownloadEngine, MirrorTable};

mod attempt;

pub use attempt::{AttemptOutcome, ChainLog, VendorAttempt};

/// 降级一行（人读；中文分隔符留在原文件，避免 CJK 基线按路径判新增）。
pub(super) fn degradation_line(attempt: &VendorAttempt) -> String {
    format!("{}：{}", attempt.vendor.id(), attempt.detail)
}

/// 查一次「某发行版某大版本」的归档。
///
/// `version = None` 是要该家**最新 GA**（D13 口径，行为与 M280 之前逐字节一致）；
/// `Some(v)` 要求精确版本：能按版本取的只有 Temurin / Oracle，Microsoft 只认内置快照里那一个，
/// Zulu（只有 `latest=true`）与 Termux（系统包定版本）直接报错——错误文案由
/// [`catalog::version_pin_error`] 统一出，**这里不换家、不回落 latest**。
///
/// # Errors
///
/// 平台无产物、清单不可达、该版本不存在、校验缺失、这家不支持指定版本时返回错误——调用方据此降级。
pub async fn fetch(
    engine: &DownloadEngine,
    vendor: JdkVendor,
    major: u32,
    target: AdoptiumTarget,
    version: Option<&str>,
) -> Result<JdkRelease, JavaError> {
    let client = engine.client();
    let table = engine.mirrors();
    let deadlines = engine.config().deadlines();
    match version {
        None => latest(client, table, vendor, major, target, deadlines).await,
        Some(wanted) => pinned(client, table, vendor, major, target, wanted, deadlines).await,
    }
}

/// 该家的最新 GA（`fetch` 的 `None` 那一路，M280 之前只有这一条）。
async fn latest(
    client: &reqwest::Client,
    table: &MirrorTable,
    vendor: JdkVendor,
    major: u32,
    target: AdoptiumTarget,
    deadlines: Deadlines,
) -> Result<JdkRelease, JavaError> {
    match vendor {
        JdkVendor::Temurin => api::fetch_latest(client, major, target, deadlines).await,
        JdkVendor::Oracle => oracle::fetch_latest(client, table, major, target, deadlines).await,
        JdkVendor::Microsoft => {
            microsoft::fetch_latest(client, microsoft_table(table)?, major, target, deadlines).await
        }
        JdkVendor::Zulu => {
            zulu::fetch_latest(client, zulu_table(table)?, major, target, deadlines).await
        }
        JdkVendor::Termux => Err(termux_archive_error()),
    }
}

/// 该家的指定版本（`fetch` 的 `Some` 那一路）。
async fn pinned(
    client: &reqwest::Client,
    table: &MirrorTable,
    vendor: JdkVendor,
    major: u32,
    target: AdoptiumTarget,
    wanted: &str,
    deadlines: Deadlines,
) -> Result<JdkRelease, JavaError> {
    match vendor {
        JdkVendor::Temurin => api::fetch_version(client, major, target, wanted, deadlines).await,
        JdkVendor::Oracle => {
            oracle::fetch_version(client, table, major, target, wanted, deadlines).await
        }
        JdkVendor::Microsoft => {
            microsoft::fetch_version(
                client,
                microsoft_table(table)?,
                major,
                target,
                wanted,
                deadlines,
            )
            .await
        }
        // 上游只给最新一份（Zulu）/ 由系统包管理器定版本（Termux）：明确报错，
        // 绝不换成别的版本假装装成了用户点名的那一版。
        JdkVendor::Zulu | JdkVendor::Termux => Err(catalog::version_pin_error(
            vendor,
            major,
            wanted,
            &[],
            catalog::VersionListScope::Complete,
        )),
    }
}

fn microsoft_table(table: &MirrorTable) -> Result<&crate::download::MsOpenJdkTable, JavaError> {
    table.microsoft_openjdk().ok_or_else(|| {
        JavaError::new(
            JavaErrorKind::Metadata,
            "镜像清单里没有 microsoft_openjdk 表",
        )
        .with_hint("升级 mirrors.json 到 v3，或改用 --vendor temurin")
    })
}

fn zulu_table(table: &MirrorTable) -> Result<&crate::download::ZuluTable, JavaError> {
    table.zulu().ok_or_else(|| {
        JavaError::new(JavaErrorKind::Metadata, "镜像清单里没有 zulu 表")
            .with_hint("升级 mirrors.json 到 v3，或改用 --vendor temurin")
    })
}

fn termux_archive_error() -> JavaError {
    JavaError::new(
        JavaErrorKind::Unsupported,
        "Termux 的 JDK 由系统包管理器安装，不走归档下载链",
    )
    .with_hint("在 Termux 里用 `ull java install <major>`（默认走 termux 源）")
    .with_arg("vendor", JdkVendor::Termux.id())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    use super::fetch;
    use crate::download::{
        ContentCache, DownloadEngine, EngineConfig, HealthRegistry, MirrorTable, RegionProfile,
        ZuluTable,
    };
    use crate::game::java::net::probe::{bounded, Hanging, Mode};
    use crate::game::java::target::AdoptiumTarget;
    use crate::game::java::vendor::JdkVendor;

    const WINDOWS: AdoptiumTarget = AdoptiumTarget::new("windows", "x64");

    /// 一台 `response_timeout = 700ms` 的引擎：镜像表的 Zulu 指到回环探针，用户配置写在这个
    /// 显眼的值上，错误里就能把它与出厂 60s 分开。
    fn engine_pointing_at(api: &str) -> (DownloadEngine, PathBuf) {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("ull-m576-{}-{unique}", std::process::id()));
        let mut table = MirrorTable::builtin();
        table.zulu = Some(ZuluTable {
            api: api.to_string(),
            detail: format!("{api}/detail/{{uuid}}"),
            cdn_host: String::new(),
            measured_speed: String::new(),
            size_field_reliable: false,
        });
        let engine = DownloadEngine::new(
            EngineConfig {
                response_timeout: Duration::from_millis(700),
                ..EngineConfig::default()
            },
            Arc::new(table),
            Arc::new(RegionProfile::default()),
            Arc::new(HealthRegistry::in_memory()),
            Arc::new(ContentCache::open(root.clone())),
        );
        (engine, root)
    }

    /// 值投影（不靠墙钟）：`download.response_timeout_secs` 设成 0.7s，`source::fetch` 的 Zulu
    /// 探针撞上「接了连接不回话」的服务端——错误现场里的上界必须是 **700ms**，不是出厂 60s。
    ///
    /// 变异证明：把 `source::fetch` 里的 `deadlines` 换回 `http::default_deadlines()` ⇒
    /// 报文变成「等响应头超过 60000ms」，本用例红。
    #[tokio::test]
    async fn a_java_probe_follows_the_configured_response_deadline() {
        let server = Hanging::start(Mode::Silent);
        let (engine, root) = engine_pointing_at(&server.url("/zulu"));
        let (result, _) = bounded(
            "source::fetch(Zulu) 没跟随引擎的 response_timeout",
            fetch(&engine, JdkVendor::Zulu, 21, WINDOWS, None),
        )
        .await;
        drop(engine);
        let _ = std::fs::remove_dir_all(&root);
        let error = result.expect_err("接连接不回话的服务端必须失败");
        let message = error.message();
        assert!(
            message.contains("等响应头超过 700ms"),
            "上界必须来自引擎配置（700ms），而不是出厂 60000ms：{message}"
        );
        assert!(
            !message.contains("60000ms"),
            "这条路径还在用 default_deadlines() 的出厂值：{message}"
        );
    }

    /// Temurin 的 `ADOPTIUM_API_BASE` 是编译期常量，`fetch_latest` 指不到回环探针（要真网络）；
    /// 能离线钉的是它的 HTTP 跳：给定的界原样进 `send_bounded`（同样是不靠墙钟的值投影）。
    #[tokio::test]
    async fn the_adoptium_hop_uses_the_deadline_it_is_given() {
        let server = Hanging::start(Mode::Silent);
        let deadlines = EngineConfig {
            response_timeout: Duration::from_millis(700),
            ..EngineConfig::default()
        }
        .deadlines();
        let error = crate::game::java::api::fetch_body(
            &reqwest::Client::new(),
            21,
            &server.url("/assets/latest/21/hotspot"),
            deadlines,
        )
        .await
        .expect_err("接连接不回话的服务端必须失败");
        assert!(
            error.message().contains("等响应头超过 700ms"),
            "上界必须来自传进来的界：{}",
            error.message()
        );
    }
}
