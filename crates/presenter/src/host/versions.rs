//! 版本清单（下载页）：远端 manifest（12h 缓存）+ 内嵌 unlisted 清单 → 分类好的行。
//!
//! 分类口径抄 analyse/03 §2.4：官方 `type` 决定 release/snapshot/远古；远古再按 id
//! 前缀拆 classic（`rd-*`）/ old_alpha（`a*`）/ old_beta（`b*`），其余归 unlisted 汇总。
//! 拉取失败但有旧缓存时用旧缓存（离线可用），全无才报错。

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use unlucky_core::download::blocking::block_on;
use unlucky_core::download::cache::now_ms;
use unlucky_core::game::install::{
    InstallError, InstallErrorKind, ManifestFreshness, RemoteSource,
};
use unlucky_core::game::unlisted;
use unlucky_core::game::version::{ReleaseType, RemoteVersion};

use crate::dto::{
    versions_reason, AncientKind, Reason, VersionKind, VersionSummary, VERSION_LIST_CONTENT_CODE,
    VERSION_LIST_IO_CODE, VERSION_LIST_NETWORK_CODE,
};
use crate::toast::VERSION_LIST_FAILED_CODE;

use super::env::HostEnv;
use super::job::{spawn, HostTask, JobSender};

/// 版本 id / 官方类型 → 下载页的四种归类。
pub fn kind_of(id: &str, release_type: ReleaseType) -> VersionKind {
    match release_type {
        ReleaseType::Release => VersionKind::Release,
        ReleaseType::Snapshot | ReleaseType::Pending | ReleaseType::Unobfuscated => {
            VersionKind::Snapshot
        }
        ReleaseType::OldAlpha | ReleaseType::OldBeta | ReleaseType::Modified => {
            VersionKind::Ancient(ancient_kind(id))
        }
        ReleaseType::Unknown => {
            if id.starts_with("rd-") || id.starts_with("a") || id.starts_with("b") {
                VersionKind::Ancient(ancient_kind(id))
            } else {
                VersionKind::Release
            }
        }
    }
}

/// 远古版子类（`rd-*` → classic；`a1.*` → old_alpha；`b1.*` → old_beta；其余 unlisted）。
pub fn ancient_kind(id: &str) -> AncientKind {
    if id.starts_with("rd-") || id.starts_with("inf-") {
        AncientKind::Classic
    } else if id.starts_with("a1.") || id.starts_with("a0.") || id.starts_with('a') {
        AncientKind::OldAlpha
    } else if id.starts_with("b1.") || id.starts_with('b') {
        AncientKind::OldBeta
    } else {
        AncientKind::Unlisted
    }
}

/// 发布日期取 `releaseTime` 的日期部分（缺失时退回 `time`，再退回空串）。
fn released_of(version: &RemoteVersion) -> String {
    version
        .release_time
        .as_deref()
        .or(version.time.as_deref())
        .map(|text| text.get(..10).unwrap_or(text).to_string())
        .unwrap_or_default()
}

/// 拉清单并翻译成 DTO（安装状态按盘上版本判定）。
///
/// 返回 cache freshness 只给单测用：`Cached` 证明这一次**一条 HTTP 都没发**（M653 的
/// 「缓存命中零网络」判据，见下方 `a_fresh_cache_answers_without_touching_the_network`）。
fn fetch(env: &HostEnv) -> Result<Vec<VersionSummary>, Reason> {
    fetch_with(env, None).map(|(list, _freshness)| list)
}

/// [`fetch`] 的可注入版：`manifest_url = None` 走生产常量，测试传一个必失败的地址。
fn fetch_with(
    env: &HostEnv,
    manifest_url: Option<&str>,
) -> Result<(Vec<VersionSummary>, ManifestFreshness), Reason> {
    let engine = super::engine::engine(env);
    let meta_cache = env.layout.meta_cache();
    let now = now_ms();
    let mut source = RemoteSource::new(&engine, &env.game, &meta_cache, now);
    if let Some(url) = manifest_url {
        source = source.with_manifest_url(url);
    }
    let (mut list, freshness) =
        block_on(source.manifest(false)).map_err(|error| failure_reason(&error))?;
    // 内嵌 unlisted 清单先合（同 id 先插入者胜），保证远古版显式可达（09 §G2）。
    unlisted::merge_into(&mut list);
    list.sort_newest_first();

    let installed: BTreeSet<String> = env
        .game
        .installed_versions()
        .unwrap_or_default()
        .into_iter()
        .collect();
    let summaries = list
        .versions
        .iter()
        .map(|version| VersionSummary {
            id: version.id.clone(),
            kind: kind_of(&version.id, version.version_type),
            released: released_of(version),
            installed: installed.contains(&version.id),
        })
        .collect();
    Ok((summaries, freshness))
}

/// `InstallError` → 上屏的 [`Reason`]（M686）。
///
/// 失败**类别**决定码（一条码一条模板），参数只剩 ASCII 数据；`{reason}` 只在兜底码上出现，
/// 取 core 的稳定码（`install_cancelled`），**不再塞 core 的中文 `Display`**。旧中文整句进
/// `prose`：认不出码的老 UI / 新码还没接线时画它，信息不丢（`handle.rs` 另记一行 diag）。
fn failure_reason(error: &InstallError) -> Reason {
    let code = match error.kind() {
        InstallErrorKind::Network => VERSION_LIST_NETWORK_CODE,
        InstallErrorKind::Metadata
        | InstallErrorKind::Integrity
        | InstallErrorKind::VersionNotFound => VERSION_LIST_CONTENT_CODE,
        InstallErrorKind::Io => VERSION_LIST_IO_CODE,
        // 清单这一跳没有取消通道；将来若接上，走兜底码 + `{reason}`（core 稳定码）。
        InstallErrorKind::Cancelled => VERSION_LIST_FAILED_CODE,
    };
    let args = if code == VERSION_LIST_FAILED_CODE {
        error.args()
    } else {
        Vec::new()
    };
    versions_reason(code, format!("拉取版本清单失败：{error}"), args)
}

/// 后台拉清单（网络在后台线程里，UI 不卡）。
pub fn spawn_list(env: HostEnv, tx: JobSender) {
    super::startup_net::note_version(&env);
    spawn("versions", move || {
        let result = fetch(&env);
        let _ = tx.send(HostTask::Versions(result));
    });
}

/// 启动段的版本清单回执（M653）：带轮次，窄槽避开 `handle.rs` 的失败 Toast——
/// 启动失败由 host 聚合**一条**提示，不在这里各弹一条。
pub(super) type StartupReply = (u64, Result<Vec<VersionSummary>, String>);

/// 启动段拉清单：结果只进窄槽，由 `CoreHost::pump_startup_net` 认领后发同一份
/// `CoreEvent::VersionListChanged`（成功）或记入本批失败（失败）。
///
/// M686：聚合提示不带这一段的原因，所以结构化 [`Reason`] 在这里收敛回旧中文 `prose`——
/// 窄槽形状与 `host/mod.rs` 的消费方一个字不动。
pub(super) fn spawn_startup(env: HostEnv, epoch: u64, outbox: Arc<Mutex<Vec<StartupReply>>>) {
    super::startup_net::note_version(&env);
    spawn("versions", move || {
        let result = fetch(&env).map_err(|reason| reason.prose);
        outbox
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((epoch, result));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_follow_official_types() {
        assert_eq!(
            kind_of("1.21.9", ReleaseType::Release),
            VersionKind::Release
        );
        assert_eq!(
            kind_of("1.21.9-pre3", ReleaseType::Snapshot),
            VersionKind::Snapshot
        );
        assert_eq!(
            kind_of("rd-132211", ReleaseType::OldAlpha),
            VersionKind::Ancient(AncientKind::Classic)
        );
        assert_eq!(
            kind_of("a1.1.1", ReleaseType::OldAlpha),
            VersionKind::Ancient(AncientKind::OldAlpha)
        );
        assert_eq!(
            kind_of("b1.7.3", ReleaseType::OldBeta),
            VersionKind::Ancient(AncientKind::OldBeta)
        );
        assert_eq!(
            kind_of("x-modified", ReleaseType::Modified),
            VersionKind::Ancient(AncientKind::Unlisted)
        );
    }

    #[test]
    fn released_uses_date_part() {
        let version = RemoteVersion {
            id: "1.20.4".to_string(),
            version_type: ReleaseType::Release,
            url: String::new(),
            time: None,
            release_time: Some("2023-12-07T12:00:00+00:00".to_string()),
            sha1: None,
            size: None,
        };
        assert_eq!(released_of(&version), "2023-12-07");
        let empty = RemoteVersion {
            id: "x".to_string(),
            version_type: ReleaseType::Unknown,
            url: String::new(),
            time: None,
            release_time: None,
            sha1: None,
            size: None,
        };
        assert_eq!(released_of(&empty), "");
    }

    #[test]
    fn unlisted_merge_keeps_ancient_versions_reachable() {
        // core 的内嵌清单里一定有远古版（`rd-*` / `a1.*` / `b1.*`）
        let mut list = unlucky_core::game::version::VersionList::default();
        let added = unlisted::merge_into(&mut list);
        assert!(added > 0, "内嵌 unlisted 清单不该为空");
        assert!(
            list.versions.iter().any(|v| v.id.starts_with("a1.")
                || v.id.starts_with("b1.")
                || v.id.starts_with("rd-")),
            "远古版必须显式可达"
        );
    }

    /// **M653 判据：缓存命中时零网络**。
    ///
    /// 造一份**未过期**的清单缓存，再把清单地址指向一个必定连不上的端口：
    /// * 真走了网络 ⇒ 请求失败；即便退回旧缓存，freshness 也是 `StaleFallback`；
    /// * 命中缓存 ⇒ `ManifestFreshness::Cached`，请求根本没发。
    ///
    /// 抓得住：删掉 `RemoteSource::manifest` 的 TTL 短路、或把 `fetch` 改成强制刷新。
    #[test]
    fn a_fresh_cache_answers_without_touching_the_network() {
        let root = std::env::temp_dir().join(format!("ull-m653-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let env = HostEnv::at_root(&root);
        let cache = env
            .layout
            .meta_cache()
            .join(unlucky_core::game::install::source::MANIFEST_CACHE_FILE);
        std::fs::create_dir_all(cache.parent().expect("缓存目录")).expect("建缓存目录");
        let body = serde_json::json!({
            "fetched_at_ms": now_ms(),
            "list": {
                "versions": [
                    {"id": "1.20.1", "type": "release", "url": "http://127.0.0.1:1/never"}
                ]
            }
        });
        std::fs::write(&cache, serde_json::to_vec(&body).expect("序列化")).expect("写缓存");

        let (list, freshness) = fetch_with(&env, Some("http://127.0.0.1:1/manifest"))
            .expect("未过期缓存必须能离线回答");
        assert_eq!(
            freshness,
            ManifestFreshness::Cached,
            "未过期缓存命中时不许发 HTTP（freshness 必须是 Cached）"
        );
        assert!(
            list.iter().any(|version| version.id == "1.20.1"),
            "缓存里的版本必须出现在结果里"
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    /// 失败类别 → 码：一个类别一条模板，所有可分类的失败都**不带参数**（自然也不会带中文）。
    #[test]
    fn manifest_failure_categories_map_to_their_own_codes() {
        let cases = [
            (InstallErrorKind::Network, VERSION_LIST_NETWORK_CODE),
            (InstallErrorKind::Metadata, VERSION_LIST_CONTENT_CODE),
            (InstallErrorKind::Integrity, VERSION_LIST_CONTENT_CODE),
            (InstallErrorKind::VersionNotFound, VERSION_LIST_CONTENT_CODE),
            (InstallErrorKind::Io, VERSION_LIST_IO_CODE),
        ];
        for (kind, expected) in cases {
            let reason = failure_reason(&InstallError::new(kind, "core 的中文原话"));
            assert_eq!(
                reason.code.as_deref(),
                Some(expected),
                "大类 {kind:?} 的码不对"
            );
            assert!(
                reason.args.is_empty(),
                "类别码不带参数（`{{reason}}` 这条中文化通道在这里不存在）：{kind:?}"
            );
            assert!(
                reason.prose.contains("core 的中文原话"),
                "旧中文原话必须留在 prose（认不出码时画它）"
            );
        }
    }

    /// 兜底码的 `{reason}` 只收 core 的**稳定码**，不收中文 `Display`（M686 的回退面之一）。
    #[test]
    fn the_generic_fallback_code_carries_a_neutral_reason() {
        let reason = failure_reason(&InstallError::new(InstallErrorKind::Cancelled, "用户取消"));
        assert_eq!(reason.code.as_deref(), Some(VERSION_LIST_FAILED_CODE));
        assert_eq!(
            reason.args,
            vec![("reason".to_string(), "install_cancelled".to_string())],
            "`{{reason}}` 是稳定码，不是 core 的中文原话"
        );
        assert!(
            reason.args.iter().all(|(_, value)| value.is_ascii()),
            "参数值必须语言中立"
        );
        assert!(reason.prose.contains("用户取消"));
    }

    /// 真拉一次必失败的清单地址：回来的必须是带码的 `Reason`，不是拼好的中文。
    #[test]
    fn a_failed_manifest_fetch_returns_a_keyed_reason() {
        let root = std::env::temp_dir().join(format!("ull-m686-manifest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let env = HostEnv::at_root(&root);
        let reason = fetch_with(&env, Some("http://127.0.0.1:1/manifest"))
            .expect_err("127.0.0.1:1 必须连不上");
        assert_eq!(
            reason.code.as_deref(),
            Some(VERSION_LIST_NETWORK_CODE),
            "连接被拒必须归到网络类别：{reason:?}"
        );
        assert!(reason.args.is_empty(), "类别码不带参数：{reason:?}");
        assert!(
            reason.prose.starts_with("拉取版本清单失败："),
            "prose 是旧中文整句（回退用）：{}",
            reason.prose
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// `handle.rs` 的两条出口（M686）：带码 ⇒ Toast 带 key（界面按语言现求）；无码 ⇒ 退回 prose。
    ///
    /// 这条钉的是「同一出口 `toast_keyed_reason`」：改前这里会拼一条 `args = ("reason", 中文)`。
    #[test]
    fn handle_pushes_a_keyed_toast_and_falls_back_to_prose() {
        let root = std::env::temp_dir().join(format!("ull-m686-handle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let mut host = crate::host::CoreHost::new(HostEnv::at_root(&root));
        let _ = crate::dto::Backend::drain_events(&mut host);

        let keyed = failure_reason(&InstallError::new(InstallErrorKind::Network, "网络挂了"));
        host.handle(HostTask::Versions(Err(keyed)));
        let no_code = Reason::prose("core 原话");
        host.handle(HostTask::Versions(Err(no_code)));

        let toasts: Vec<_> = crate::dto::Backend::drain_events(&mut host)
            .into_iter()
            .filter_map(|event| match event {
                crate::dto::AppEvent::Toast(toast) => Some(toast),
                _ => None,
            })
            .collect();
        assert_eq!(toasts.len(), 2, "两条失败各弹一条：{toasts:?}");
        assert_eq!(
            toasts[0].key.as_deref(),
            Some(VERSION_LIST_NETWORK_CODE),
            "有码的失败必须带稳定码"
        );
        assert!(
            toasts[0].args.is_empty(),
            "类别码不带参数（更没有中文）：{:?}",
            toasts[0].args
        );
        assert_eq!(toasts[1].key, None, "无码的旧形状退回 prose");
        assert_eq!(toasts[1].text, "core 原话");
        let _ = std::fs::remove_dir_all(&root);
    }
}
