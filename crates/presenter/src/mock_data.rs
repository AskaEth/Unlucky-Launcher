//! P0 假数据：实例 / 版本 / 日志 / 诊断 / 工具调用样例。
//!
//! 只被 [`crate::mock`] 与阶段 B 的 main.rs 使用；真实后端接入后整文件可删。

use std::collections::BTreeMap;

use crate::dto::{
    AncientKind, ChatMessage, ChatRole, Diagnosis, DiagnosisReport, DiagnosisSeverity,
    InstanceRuntime, InstanceSummary, LaunchArgsView, LoaderInfo, LoaderKind, LogLevel, LogLine,
    LogOutcome, LogSession, SessionId, ToolCallView, VersionCategory, VersionKind, VersionSummary,
};

/// P0 演示实例：覆盖空闲 / 失败（静默失败、**用户停止**）几种磁贴状态（运行中由启动脚本产生）。
pub fn mock_instances() -> Vec<InstanceSummary> {
    vec![
        InstanceSummary {
            id: "survival".to_string(),
            name: "生存整合包".to_string(),
            mc_version: "1.20.4".to_string(),
            loader: LoaderInfo {
                kind: LoaderKind::Fabric,
                version: "0.16.5".to_string(),
            },
            last_played: Some("2026-10-29T19:22:00Z".to_string()),
            runtime: InstanceRuntime::Idle,
            icon: None,
            isolation: "isolated".to_string(),
            version_id: "1.20.4".to_string(),
            version_present: true,
            launch: mock_launch(),
            source: crate::dto::InstanceSource::Configured,
            root_path: std::path::PathBuf::from(r"D:\ull\.minecraft"),
        },
        InstanceSummary {
            id: "vanilla-latest".to_string(),
            name: "原版最新".to_string(),
            mc_version: "1.21.9".to_string(),
            loader: LoaderInfo {
                kind: LoaderKind::Vanilla,
                version: String::new(),
            },
            last_played: Some("2026-10-28T21:03:00Z".to_string()),
            runtime: InstanceRuntime::Idle,
            icon: None,
            isolation: "isolated".to_string(),
            version_id: "1.21.9".to_string(),
            version_present: true,
            launch: mock_launch(),
            // 出图夹具：官方启动器的根（`name` 是快照给的名字，mock 不走 `display_name`）。
            source: crate::dto::InstanceSource::Official,
            root_path: std::path::PathBuf::from(r"C:\Users\Aska\AppData\Roaming\.minecraft"),
        },
        InstanceSummary {
            id: "ancient-1.7.10".to_string(),
            name: "远古 1.7.10".to_string(),
            mc_version: "1.7.10".to_string(),
            loader: LoaderInfo {
                kind: LoaderKind::Forge,
                version: "10.13.4.1614".to_string(),
            },
            last_played: None,
            runtime: InstanceRuntime::Idle,
            icon: None,
            isolation: "shared".to_string(),
            version_id: "1.7.10".to_string(),
            version_present: false,
            launch: mock_launch(),
            source: crate::dto::InstanceSource::Configured,
            root_path: std::path::PathBuf::from(r"D:\ull\.minecraft"),
        },
        InstanceSummary {
            id: "modded-dev".to_string(),
            name: "开发测试".to_string(),
            mc_version: "1.21.1".to_string(),
            loader: LoaderInfo {
                kind: LoaderKind::NeoForge,
                version: "21.1.72".to_string(),
            },
            last_played: Some("2026-10-27T12:40:00Z".to_string()),
            // 静默失败 = **起来过**但 exit 0 没真正跑起来（不是「进程起不来」，见复审 P1-1）。
            runtime: InstanceRuntime::Failed {
                cause: crate::dto::LaunchFailureCause::SilentFailure { exit_code: Some(0) },
            },
            icon: None,
            isolation: "isolated".to_string(),
            version_id: "1.21.1-neoforge-21.1.72".to_string(),
            version_present: true,
            launch: mock_launch(),
            source: crate::dto::InstanceSource::Extra,
            root_path: std::path::PathBuf::from(r"D:\HMCL\.minecraft"),
        },
        // M608 的取证条目：**用户自己点了停止**的那一档。它与上面那条静默失败长得一样
        // （`Failed`），文案与颜色却相反——磁贴写「已停止」、中性色，不写「崩溃」、不染红。
        // 出图开关：`ULL_INSTANCE_TILE=large`（磁贴 overline 才显示状态行）。
        InstanceSummary {
            id: "stopped-run".to_string(),
            name: "光影测试".to_string(),
            mc_version: "1.20.6".to_string(),
            loader: LoaderInfo {
                kind: LoaderKind::Fabric,
                version: "0.15.11".to_string(),
            },
            last_played: Some("2026-10-29T20:05:00Z".to_string()),
            runtime: InstanceRuntime::Failed {
                cause: crate::dto::LaunchFailureCause::Stopped { exit_code: Some(1) },
            },
            icon: None,
            isolation: "isolated".to_string(),
            version_id: "1.20.6-fabric-0.15.11".to_string(),
            version_present: true,
            launch: mock_launch(),
            source: crate::dto::InstanceSource::Configured,
            root_path: std::path::PathBuf::from(r"D:\ull\.minecraft"),
        },
    ]
}

/// P0 演示版本列表（含远古版三子类，验证分类侧栏与警示徽标）。
pub fn mock_versions() -> Vec<VersionSummary> {
    fn row(id: &str, kind: VersionKind, released: &str, installed: bool) -> VersionSummary {
        VersionSummary {
            id: id.to_string(),
            kind,
            released: released.to_string(),
            installed,
        }
    }
    vec![
        row("1.21.9", VersionKind::Release, "2026-09-20", false),
        row("1.21.8", VersionKind::Release, "2026-07-11", true),
        row("1.20.4", VersionKind::Release, "2023-12-07", true),
        row("1.21.9-pre3", VersionKind::Snapshot, "2026-09-01", false),
        row(
            "rd-132211",
            VersionKind::Ancient(AncientKind::Classic),
            "2009-05-13",
            false,
        ),
        row(
            "a1.2.6",
            VersionKind::Ancient(AncientKind::OldAlpha),
            "2010-08-11",
            false,
        ),
        row(
            "b1.7.3",
            VersionKind::Ancient(AncientKind::OldBeta),
            "2011-07-08",
            false,
        ),
    ]
}

/// 日志会话样例（✓ / ✗ / ⚠ 三种结局各一条，外加 M608 的「已停止」一条）。
pub fn mock_log_sessions() -> Vec<LogSession> {
    vec![
        // M608 的取证条目：**用户自己点了停止**的那一场。三值结局同样是 `Crashed`，
        // 名单靠 `stopped` 这一位说「已停止」——日志页选择器的那一行就是页头同一个模板。
        LogSession {
            id: "s-1029-2005".to_string(),
            instance: "光影测试".to_string(),
            when: "10-29 20:05".to_string(),
            outcome: LogOutcome::Crashed,
            stopped: true,
            terminated_externally: false,
            running: false,
            duration_secs: 511,
        },
        LogSession {
            id: "s-1029-1922".to_string(),
            instance: "生存整合包".to_string(),
            when: "10-29 19:22".to_string(),
            outcome: LogOutcome::Ok,
            stopped: false,
            terminated_externally: false,
            running: false,
            duration_secs: 3_780,
        },
        LogSession {
            id: "s-1029-1840".to_string(),
            instance: "开发测试".to_string(),
            when: "10-29 18:40".to_string(),
            outcome: LogOutcome::Crashed,
            stopped: false,
            terminated_externally: false,
            running: false,
            duration_secs: 62,
        },
        LogSession {
            id: "s-1029-1755".to_string(),
            instance: "原版最新".to_string(),
            when: "10-29 17:55".to_string(),
            outcome: LogOutcome::SilentFail,
            stopped: false,
            terminated_externally: false,
            running: false,
            duration_secs: 8,
        },
    ]
}

/// 日志行样例（含一条 ERROR 供高亮验证）。
pub fn mock_log_lines() -> Vec<LogLine> {
    fn line(text: &str, level: LogLevel) -> LogLine {
        LogLine {
            text: text.to_string(),
            level,
        }
    }
    vec![
        line(
            "[19:22:01] [main/INFO] Launching Minecraft 1.20.4",
            LogLevel::Info,
        ),
        line("[19:22:02] [main/INFO] Loading 42 mods", LogLevel::Info),
        line(
            "[19:22:03] [Render thread/WARN] GL vendor: unknown",
            LogLevel::Warn,
        ),
        line(
            "[19:22:05] [Render thread/ERROR] OpenGL 2.1 not supported",
            LogLevel::Error,
        ),
        line("[19:22:05] [main/INFO] Stopping!", LogLevel::Info),
    ]
}

/// 崩溃诊断样例（验证日志页诊断卡片 + 「让 AI 详解」入口）。
pub fn mock_diagnosis(session: SessionId) -> DiagnosisReport {
    DiagnosisReport {
        session,
        diagnosis: Diagnosis {
            rule: "graphics.opengl_not_supported".to_string(),
            cause_key: "diagnose.cause.graphics.opengl_not_supported".to_string(),
            severity: DiagnosisSeverity::Critical,
            confidence: 92,
            groups: BTreeMap::new(),
            system_text: None,
            fix: Some("graphics.set".to_string()),
        },
    }
}

/// 工具调用条目样例（AI 面板静态填充用）。
pub fn mock_tool_message() -> ChatMessage {
    ChatMessage {
        role: ChatRole::Tool,
        text: "读到 128 行，无 ERROR".to_string(),
        tool: Some(ToolCallView {
            name: "read_game_log".to_string(),
            ok: true,
            summary: "读到 128 行，无 ERROR".to_string(),
        }),
        streaming: false,
    }
}

/// 分类 → 该分类下的假版本（下载页切换分类时用）。
pub fn mock_versions_for(category: VersionCategory) -> Vec<VersionSummary> {
    mock_versions()
        .into_iter()
        .filter(|version| match category {
            VersionCategory::Release => version.kind == VersionKind::Release,
            VersionCategory::Snapshot => version.kind == VersionKind::Snapshot,
            VersionCategory::Ancient(kind) => version.kind == VersionKind::Ancient(kind),
            VersionCategory::Modpack | VersionCategory::Mod => false,
        })
        .collect()
}

/// 演示用的启动参数视图（M157）：一条真实形状的实例（有 JVM 参数、Vulkan、门槛放行）。
fn mock_launch() -> LaunchArgsView {
    LaunchArgsView {
        instance_id: "survival".to_string(),
        jvm_args: "-XX:+UseG1GC".to_string(),
        game_args: String::new(),
        memory_mb: Some(4096),
        memory_effective_mb: 4096,
        java_path: String::new(),
        java_effective: "C:/Java/temurin-21/bin/java.exe".to_string(),
        graphics_backend: "vulkan".to_string(),
        graphics_backend_effective: "vulkan".to_string(),
        graphics_backend_allowed: true,
        mc_version: "26.2-snapshot-2".to_string(),
        graphics_backend_min_version: "26.2-snapshot-2".to_string(),
        graphics_backend_options: vec![
            "default".to_string(),
            "opengl".to_string(),
            "vulkan".to_string(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use crate::dto::{AncientKind, VersionCategory, VersionKind};
    use crate::mock_data::{mock_instances, mock_versions_for};

    /// 磁贴状态要有覆盖：空闲 / 失败，且失败里**静默失败与用户停止各一条**（M608——两者形状
    /// 一样（`Failed`），文案与颜色相反，演示数据缺一条就没法出对照图）。
    #[test]
    fn mock_instances_cover_the_tile_states() {
        use crate::dto::{InstanceRuntime, LaunchFailureCause};

        let instances = mock_instances();
        assert_eq!(instances.len(), 5);
        let failed = |want: LaunchFailureCause| {
            instances.iter().any(|instance| match &instance.runtime {
                InstanceRuntime::Failed { cause } => *cause == want,
                _ => false,
            })
        };
        assert!(failed(LaunchFailureCause::SilentFailure {
            exit_code: Some(0)
        }));
        assert!(failed(LaunchFailureCause::Stopped { exit_code: Some(1) }));
    }

    #[test]
    fn versions_are_filtered_by_category() {
        let release = mock_versions_for(VersionCategory::Release);
        assert!(release
            .iter()
            .all(|version| version.kind == VersionKind::Release));
        assert_eq!(release.len(), 3);

        let classic = mock_versions_for(VersionCategory::Ancient(AncientKind::Classic));
        assert_eq!(classic.len(), 1);
        assert_eq!(classic[0].id, "rd-132211");

        assert!(mock_versions_for(VersionCategory::Mod).is_empty());
    }
}
