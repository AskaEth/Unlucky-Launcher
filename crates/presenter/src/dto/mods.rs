//! 本地 Mod 列表与启停的 IPC 面（M224 · MODTOGGLE）。
//!
//! M218 的结论是这块要**新建三层**（core 读写目录 + presenter DTO + 实例详情页），且**不许**
//! 给内容页加第五个 `ContentKind`（会打断 4 处穷尽 match）。本文件是中间那层：
//!
//! | 方向 | 类型 |
//! |---|---|
//! | app → host | [`ModsCommand`]（列目录 / 启停一个文件） |
//! | host → app | [`ModListView`]（整份快照）或 [`ModFailureView`]（具名原因） |
//!
//! 视图形状住在 [`views`]（M707：本文件已 399 行，加码表前先拆）；路径对外一个字没变。
//!
//! ## 为什么不复用内容页的 `ContentInstallRequest`
//!
//! 那条通路是「远端 → 本地」，入口在内容页；启停是「本地 → 本地」，入口在实例详情页。
//! 把两者塞进一个 DTO 会让内容页为了一个它不画的字段多一次穷尽 match——正是 §3 点名要避免的。
//!
//! ## 文案纪律（M161）
//!
//! 本模块**不带人读散文**：失败给的是结构（[`ModFailureKind`] + [`ModFailureView::reason`]），
//! 由 app 层按 i18n key 现求。`detail` 是 OS 原文（`Access is denied.` 之类），**M679 起只进日志**
//! ——页内红字与 Toast 都读 `reason`（码 + 参数），主句必须能翻译。

use serde::{Deserialize, Serialize};

use crate::dto::{InstanceId, InstanceSummary};

mod views;

pub use views::{
    ModCopyView, ModDuplicateView, ModEntryView, ModFailureKind, ModFailureView, ModListView,
    ModPrerequisiteView, ModProblemView, ModSkipKind, ModSkipView,
};

/// app → host 的本地 Mod 指令。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModsCommand {
    /// 列某个实例的 `mods/`（进详情页时发、启停成功后 host 自己再发一次）。
    List(InstanceId),
    /// 启停一个文件（`file` 是**磁盘上的文件名**，含后缀）。
    SetEnabled {
        /// 实例 id
        id: InstanceId,
        /// 磁盘文件名（`sodium.jar.disabled`）
        file: String,
        /// 期望的启用状态
        enabled: bool,
    },
}

/// 实例 id 在快照里的最小定位结果（`None` = 实例已不在）。
#[must_use]
pub fn locate<'a>(instances: &'a [InstanceSummary], id: &str) -> Option<&'a InstanceSummary> {
    instances
        .iter()
        .find(|instance| instance.id == id || instance.name == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::InstanceRuntime;

    fn summary(id: &str, name: &str) -> InstanceSummary {
        InstanceSummary {
            id: id.to_string(),
            name: name.to_string(),
            mc_version: "1.20.1".to_string(),
            loader: crate::dto::LoaderInfo {
                kind: crate::dto::LoaderKind::Vanilla,
                version: String::new(),
            },
            last_played: None,
            runtime: InstanceRuntime::Idle,
            icon: None,
            isolation: "isolated".to_string(),
            version_id: "1.20.1".to_string(),
            version_present: true,
            launch: crate::dto::LaunchArgsView::default(),
            source: crate::dto::InstanceSource::Configured,
            root_path: std::path::PathBuf::from("/tmp/ull/.minecraft"),
        }
    }

    /// 快照计数与 IPC round-trip（AGENTS §6：跨界类型必须能序列化）。
    #[test]
    fn view_counts_and_round_trips() {
        let view = ModListView {
            instance: "inst".to_string(),
            dir: "/tmp/run/mods".to_string(),
            exists: true,
            entries: vec![
                ModEntryView {
                    file: "a.jar".to_string(),
                    name: "a.jar".to_string(),
                    enabled: true,
                    bytes: 10,
                    old: false,
                },
                ModEntryView {
                    file: "b.jar.disabled".to_string(),
                    name: "b.jar".to_string(),
                    enabled: false,
                    bytes: 20,
                    old: false,
                },
            ],
            skipped: Vec::new(),
            running: false,
            known: true,
            problems: ModProblemView::default(),
        };
        assert_eq!(view.enabled_count(), 1);
        assert_eq!(view.disabled_count(), 1);

        let text = serde_json::to_string(&view).expect("序列化");
        let back: ModListView = serde_json::from_str(&text).expect("反序列化");
        assert_eq!(back, view);

        let command = ModsCommand::SetEnabled {
            id: "inst".to_string(),
            file: "a.jar".to_string(),
            enabled: false,
        };
        let text = serde_json::to_string(&command).expect("序列化");
        assert_eq!(
            serde_json::from_str::<ModsCommand>(&text).expect("反序列化"),
            command
        );
    }

    /// M312：报告要能 round-trip，且「建议保留 / 属于哪一族」这两个查询在 DTO 上就成立
    /// （页面不做第二次判据）。
    #[test]
    fn problem_view_round_trips_and_answers_membership() {
        let problems = ModProblemView {
            duplicates: vec![ModDuplicateView {
                id: "sodium".to_string(),
                display: "Sodium".to_string(),
                keep: "sodium-0.5.11.jar".to_string(),
                keep_version: Some("0.5.11".to_string()),
                copies: vec![
                    ModCopyView {
                        file: "sodium-0.5.11.jar".to_string(),
                        version: Some("0.5.11".to_string()),
                        enabled: true,
                    },
                    ModCopyView {
                        file: "sodium-0.5.8.jar".to_string(),
                        version: Some("0.5.8".to_string()),
                        enabled: true,
                    },
                ],
            }],
            missing: vec![ModPrerequisiteView {
                id: "fabric-api".to_string(),
                range: Some(">=0.92".to_string()),
                installed_version: None,
                required_by: vec!["iris-1.7.0.jar".to_string()],
            }],
            unverifiable: Vec::new(),
            optional: Vec::new(),
            opaque: 0,
        };
        assert_eq!(problems.problem_count(), 2);
        assert!(!problems.is_clean());
        assert!(problems.is_kept("sodium-0.5.11.jar"));
        assert!(!problems.is_kept("sodium-0.5.8.jar"));
        assert_eq!(
            problems
                .duplicate_of("sodium-0.5.8.jar")
                .map(|group| group.id.as_str()),
            Some("sodium")
        );
        assert!(problems.duplicate_of("iris-1.7.0.jar").is_none());

        let text = serde_json::to_string(&problems).expect("序列化");
        let back: ModProblemView = serde_json::from_str(&text).expect("反序列化");
        assert_eq!(back, problems);

        // 老快照（没有 `problems` 这一段）反序列化回来是空报告，不是错误。
        let old = r#"{"instance":"i","dir":"","exists":true,"entries":[],"skipped":[],
            "running":false,"known":true}"#;
        let back: ModListView = serde_json::from_str(old).expect("老快照要能读回来");
        assert!(back.problems.is_clean());
        assert_eq!(back.problems.opaque, 0);
    }

    /// 定位：id 优先、名字兜底（与 `launch_target` 同口径）。
    #[test]
    fn locate_matches_by_id_then_name() {
        let instances = vec![summary("survival", "生存"), summary("other", "别的")];
        assert_eq!(
            locate(&instances, "survival").map(|entry| entry.name.as_str()),
            Some("生存")
        );
        assert_eq!(
            locate(&instances, "别的").map(|entry| entry.id.as_str()),
            Some("other")
        );
        assert!(locate(&instances, "gone").is_none());
    }
}
