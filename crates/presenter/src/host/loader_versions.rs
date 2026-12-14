//! 加载器版本清单（下载页「安装选项」的版本下拉，M105）。
//!
//! ## 为什么要有这一支
//!
//! core 早就有现成能力：[`unlucky_core::addon::loader::LoaderSource::loader_versions`] 按
//! `(加载器, 原版版本)` 给出**官方那份**可用版本表（Fabric/Quilt 走 fabric meta 的 loader 列表，
//! Forge/NeoForge 走 maven 的 `maven-metadata.xml` 再按 `matches_mc` 过滤）。
//! 缺的从来不是能力，是 presenter 到 UI 的那一跳——于是用户在下载页只能装原版，
//! 「自己有的能力不接出来」是 M105 要收的口子。
//!
//! ## 一次查询只回答一个问题
//!
//! 事件里带 `(kind, mc_version)` 原样回传，`state.rs` 拿它当缓存键：**切原版版本 = 换键**，
//! 于是 A 版本的 Fabric 列表不可能挂到 B 版本下面（这条是 M105 复审明确要求的）。
//! 取不到（网络/该组合官方没有版本）走 `Err(Reason)`：M686 起失败类别进稳定码、参数只剩 ASCII
//! 数据，页面据此**禁掉确认**并给具名错误，绝不静默显示成空列表。

use unlucky_core::addon::loader::{
    LoaderError, LoaderErrorKind, LoaderKind as CoreLoaderKind, LoaderSource,
};
use unlucky_core::download::blocking::block_on;

use crate::dto::{
    versions_reason, LoaderKind, Reason, LOADER_UNKNOWN_REASON, LOADER_VERSIONS_CONTENT_CODE,
    LOADER_VERSIONS_IO_CODE, LOADER_VERSIONS_NETWORK_CODE, LOADER_VERSIONS_NOT_FOUND_CODE,
    LOADER_VERSIONS_NO_GAME_VERSION_CODE, LOADER_VERSIONS_UNSUPPORTED_CODE,
};
use crate::toast::LOADER_VERSIONS_FAILED_CODE;

use super::env::HostEnv;
use super::job::{spawn, HostTask, JobSender};

/// 拉一份加载器版本列表（网络在后台线程里，UI 不卡）。
pub fn spawn_list(env: HostEnv, tx: JobSender, kind: LoaderKind, mc_version: String) {
    spawn("loader-versions", move || {
        let result = fetch(&env, kind, &mc_version);
        let _ = tx.send(HostTask::LoaderVersions {
            kind,
            mc_version,
            result,
        });
    });
}

/// 同步拉取（后台线程里跑）：DTO 的加载器词表 → core 的加载器词表 → 官方清单。
///
/// 原版（`Vanilla`）没有「加载器版本」这回事，直接给空列表而不是报错：调用方（页面）
/// 在选了原版时根本不画这个下拉，这里是防守。
///
/// M686：失败是 [`Reason`]——**失败类别进码**（一条码一条模板），参数只剩 ASCII 数据
/// （`{kind}` 品牌名 / `{version}` 原版版本号）；core / presenter 的中文原话只进 `prose`。
pub fn fetch(env: &HostEnv, kind: LoaderKind, mc_version: &str) -> Result<Vec<String>, Reason> {
    if kind == LoaderKind::Vanilla {
        return Ok(Vec::new());
    }
    let Some(core_kind) = CoreLoaderKind::parse(kind.as_str()) else {
        // DTO 的 7 个 id 都在 core 的 parse 词表里，走到这里说明两侧词表破了。不新增码：
        // 兜底模板 + ASCII 参数，`{reason}` 收机器串（**不是**中文原话）。
        return Err(versions_reason(
            LOADER_VERSIONS_FAILED_CODE,
            format!("未知加载器 `{}`", kind.as_str()),
            vec![
                ("kind", kind.ascii_label().to_string()),
                ("reason", LOADER_UNKNOWN_REASON.to_string()),
            ],
        ));
    };
    let label = kind.ascii_label();
    if mc_version.trim().is_empty() {
        return Err(versions_reason(
            LOADER_VERSIONS_NO_GAME_VERSION_CODE,
            "没有选择原版版本".to_string(),
            Vec::new(),
        ));
    }
    let engine = super::engine::engine(env);
    let meta_cache = env.layout.meta_cache();
    let mc_version = mc_version.trim();
    block_on(async {
        LoaderSource::new(&engine, &meta_cache)
            .loader_versions(core_kind, mc_version)
            .await
    })
    .map_err(|error| failure_reason(&error, label, mc_version))
}

/// `LoaderError` → 上屏的 [`Reason`]（M686）。
///
/// 类别 → 码；`{kind}` 是所有类别共有的 ASCII 参数，`NotFound` 再带 `{version}`（用户数据）。
/// `prose` 落 core 的原话（与改前 `{reason}` 的值**逐字相同**），认不出码时画它；句子前缀
/// 「取不到 {kind} 的加载器版本：」住在目录模板里，presenter 不复制一份中文。
fn failure_reason(error: &LoaderError, label: &str, mc_version: &str) -> Reason {
    let (code, args) = match error.kind() {
        LoaderErrorKind::Network => (
            LOADER_VERSIONS_NETWORK_CODE,
            vec![("kind", label.to_string())],
        ),
        LoaderErrorKind::Metadata => (
            LOADER_VERSIONS_CONTENT_CODE,
            vec![("kind", label.to_string())],
        ),
        LoaderErrorKind::NotFound => (
            LOADER_VERSIONS_NOT_FOUND_CODE,
            vec![
                ("kind", label.to_string()),
                ("version", mc_version.to_string()),
            ],
        ),
        LoaderErrorKind::Io => (LOADER_VERSIONS_IO_CODE, vec![("kind", label.to_string())]),
        LoaderErrorKind::Unsupported => (
            LOADER_VERSIONS_UNSUPPORTED_CODE,
            vec![("kind", label.to_string())],
        ),
    };
    versions_reason(code, error.to_string(), args)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::dto::{AppEvent, CoreEvent};
    use crate::state::AppState;

    /// **缓存键必须是 `(加载器, 原版版本)`**（M105 的硬要求，复审点名的那条）。
    ///
    /// 现场：在 1.20.1 上查过 Fabric 的列表，接着点 1.21.9；键里若没有原版版本，1.21.9 会直接
    /// 显示 1.20.1 那份列表 —— 用户选了个「1.21.9 上不存在」的加载器版本，直到点安装才失败。
    #[test]
    fn cache_is_keyed_per_loader_and_minecraft_version() {
        let mut state = AppState::new();
        state.apply(AppEvent::Core(CoreEvent::LoaderVersions {
            kind: LoaderKind::Fabric,
            mc_version: "1.20.1".to_string(),
            result: Ok(vec!["0.16.5".to_string()]),
        }));
        assert!(state
            .loader_versions_for(LoaderKind::Fabric, "1.20.1")
            .is_some());
        assert!(state
            .loader_versions_for(LoaderKind::Fabric, "1.21.9")
            .is_none());
        assert!(state
            .loader_versions_for(LoaderKind::Quilt, "1.20.1")
            .is_none());

        // 失败也是「查过了」：页面据此显示具名原因并禁掉确认，不再无限重试
        state.apply(AppEvent::Core(CoreEvent::LoaderVersions {
            kind: LoaderKind::Quilt,
            mc_version: "1.20.1".to_string(),
            result: Err("network down".to_string()),
        }));
        assert!(state
            .loader_versions_for(LoaderKind::Quilt, "1.20.1")
            .is_some());
    }

    /// 原版没有加载器版本：给空表而不是报错（页面不画这个下拉，防守而已）。
    #[test]
    fn vanilla_has_no_loader_versions() {
        let dir = std::env::temp_dir().join(format!("ull-loader-versions-{}", std::process::id()));
        let env = HostEnv::at_root(&dir);
        assert_eq!(fetch(&env, LoaderKind::Vanilla, "1.20.1"), Ok(Vec::new()));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// 空版本号在联网前就被拒（不做无意义的请求，也给出结构化原因）。
    #[test]
    fn empty_mc_version_is_rejected_before_network() {
        let dir = std::env::temp_dir().join(format!("ull-loader-empty-{}", std::process::id()));
        let env = HostEnv::at_root(&dir);
        let reason = fetch(&env, LoaderKind::Fabric, " ").unwrap_err();
        assert_eq!(
            reason.code.as_deref(),
            Some(LOADER_VERSIONS_NO_GAME_VERSION_CODE)
        );
        assert!(reason.args.is_empty());
        assert_eq!(reason.prose, "没有选择原版版本");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// 失败类别 → 码 + ASCII 参数（`{kind}` 品牌名；`NotFound` 另带 `{version}`）。
    #[test]
    fn loader_failure_categories_carry_ascii_args() {
        let cases = [
            (
                LoaderError::new(LoaderErrorKind::Network, "网络挂了"),
                LOADER_VERSIONS_NETWORK_CODE,
            ),
            (
                LoaderError::new(LoaderErrorKind::Metadata, "元数据坏了"),
                LOADER_VERSIONS_CONTENT_CODE,
            ),
            (
                LoaderError::new(LoaderErrorKind::NotFound, "没有适配"),
                LOADER_VERSIONS_NOT_FOUND_CODE,
            ),
            (
                LoaderError::new(LoaderErrorKind::Io, "写盘失败"),
                LOADER_VERSIONS_IO_CODE,
            ),
            (
                LoaderError::new(LoaderErrorKind::Unsupported, "走不通"),
                LOADER_VERSIONS_UNSUPPORTED_CODE,
            ),
        ];
        for (error, expected) in cases {
            let reason = failure_reason(&error, "Fabric", "1.21.9");
            assert_eq!(
                reason.code.as_deref(),
                Some(expected),
                "{:?} 的码不对",
                error.kind()
            );
            assert!(
                reason.args.iter().all(|(_, value)| value.is_ascii()),
                "参数必须语言中立：{:?}",
                reason.args
            );
            assert_eq!(reason.args[0], ("kind".to_string(), "Fabric".to_string()));
            if error.kind() == LoaderErrorKind::NotFound {
                assert_eq!(
                    reason.args[1],
                    ("version".to_string(), "1.21.9".to_string())
                );
            } else {
                assert_eq!(reason.args.len(), 1, "只有 NotFound 带 {{version}}");
            }
            assert!(
                reason.prose == error.to_string(),
                "prose 落 core 原话（与改前 `{{reason}}` 的值逐字相同）：{}",
                reason.prose
            );
        }
    }
}
