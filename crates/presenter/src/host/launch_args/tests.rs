//! `host/launch_args.rs` 的测试（M690 从主文件搬出守 400 行硬线；纯搬移，无行为变化）。
//!
//! 含 M157 的读写 / 回落 / 门槛用例，以及 M690 的 `AppCommand::SetInstanceLaunchArgs` → Toast
//! 端到端（失败 Toast 必须是 `key + args`，不是 `text_only` 中文原文）。

use super::*;

fn env() -> (HostEnv, tempdir::Dir) {
    let dir = tempdir::Dir::new("ull-launch-args");
    let env = HostEnv::at_root(&dir.path);
    std::fs::create_dir_all(env.layout.config()).expect("config 目录");
    (env, dir)
}

/// 最小的 tempdir（与本 crate 其它 host 测试同款：不引第三方 tempfile）。
mod tempdir {
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    pub struct Dir {
        pub path: PathBuf,
    }

    impl Dir {
        pub fn new(tag: &str) -> Self {
            // 每个用例一个目录：同一进程里跑多个用例时，只用 PID 命名会互相 `remove_dir_all`
            // （并行跑就是「系统找不到指定的路径」——M157 r2 实测）。
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("{tag}-{}-{seq}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("建临时目录");
            Self { path }
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(Path::new(&self.path));
        }
    }
}

fn write_version(env: &HostEnv, id: &str, json: &str) {
    let path = env.game.version_json(id);
    std::fs::create_dir_all(path.parent().expect("版本目录")).expect("版本目录");
    std::fs::write(&path, json).expect("写版本 JSON");
}

/// 26.2-snapshot-2 的库表里带 `lwjgl-vulkan`（与 `research/05-mc-vulkan.md` 一致）。
const VULKAN_VERSION: &str = r#"{
        "id": "26.2-snapshot-2",
        "libraries": [{"name": "org.lwjgl:lwjgl-vulkan:3.4.3"}]
    }"#;

#[test]
fn gate_uses_core_capability_and_version_threshold() {
    let (env, _dir) = env();
    write_version(&env, "26.2-snapshot-2", VULKAN_VERSION);
    let (allowed, mc) = backend_gate(&env.game, "26.2-snapshot-2");
    assert!(allowed, "26.2-snapshot-2 应当放行");
    assert_eq!(mc, "26.2-snapshot-2");

    // 26.1：版本不够（即使库表里硬塞了 vulkan 也不放行——精确门限优先）。
    write_version(&env, "26.1", VULKAN_VERSION);
    let (allowed, mc) = backend_gate(&env.game, "26.1");
    assert!(!allowed, "26.1 不该放行");
    assert_eq!(mc, "26.1");

    // 没有版本 JSON：能力位全假 ⇒ 不放行（不 panic）。
    let (allowed, _) = backend_gate(&env.game, "1.20.4");
    assert!(!allowed);
}

#[test]
fn write_then_read_round_trips_through_the_instance_file() {
    let (env, _dir) = env();
    let patch = LaunchArgsPatch {
        jvm_args: Some("  -XX:+UseG1GC  ".to_string()),
        game_args: Some("--fullscreen".to_string()),
        memory_mb: Some("6144".to_string()),
        java_path: Some("D:/jdk21/bin/java.exe".to_string()),
        graphics_backend: Some("vulkan".to_string()),
    };
    apply(&env, "inst-1", "1.20.4", &patch).expect("写回");
    let config = read_instance_config(&env.layout, "inst-1")
        .expect("读回")
        .expect("文件应存在");
    assert_eq!(config.launch.jvm_args.as_deref(), Some("-XX:+UseG1GC"));
    assert_eq!(config.launch.memory_mb, Some(6144));
    assert_eq!(
        config.launch.graphics_backend,
        Some(GraphicsBackend::Vulkan)
    );
    assert_eq!(config.version_id, "1.20.4");

    // 清空 = 跟随：`default` 与空串都把键抹掉。
    let clear = LaunchArgsPatch {
        jvm_args: Some(String::new()),
        game_args: Some("   ".to_string()),
        memory_mb: Some(String::new()),
        java_path: Some(String::new()),
        graphics_backend: Some("default".to_string()),
    };
    apply(&env, "inst-1", "1.20.4", &clear).expect("清空");
    let config = read_instance_config(&env.layout, "inst-1")
        .expect("读回")
        .expect("文件应存在");
    assert!(
        config.launch.is_empty(),
        "清空之后 launch 段应为空：{:?}",
        config.launch
    );
    let raw = config.to_json_string().expect("序列化");
    assert!(!raw.contains("\"launch\""), "空段不落盘：{raw}");
}

#[test]
fn invalid_values_are_rejected_not_silently_dropped() {
    let (env, _dir) = env();
    let bad_backend = LaunchArgsPatch::backend("vulkan2");
    let error = apply(&env, "inst-1", "1.20.4", &bad_backend).expect_err("未知后端要报错");
    assert_eq!(
        error.code.as_deref(),
        Some(crate::dto::LAUNCH_ARGS_BACKEND_UNKNOWN_CODE)
    );
    assert_eq!(error.args[0], ("text".to_string(), "vulkan2".to_string()));
    assert!(error.prose.contains("vulkan2"), "{}", error.prose);

    let bad_memory = LaunchArgsPatch {
        memory_mb: Some("999999".to_string()),
        ..LaunchArgsPatch::default()
    };
    let error = apply(&env, "inst-1", "1.20.4", &bad_memory).expect_err("越界内存要报错");
    assert_eq!(
        error.code.as_deref(),
        Some(crate::dto::LAUNCH_ARGS_MEMORY_OUT_OF_RANGE_CODE)
    );
    assert_eq!(error.args[0], ("min".to_string(), "256".to_string()));

    let not_a_number = LaunchArgsPatch {
        memory_mb: Some("4g".to_string()),
        ..LaunchArgsPatch::default()
    };
    let error = apply(&env, "inst-1", "1.20.4", &not_a_number).expect_err("非整数要报错");
    assert_eq!(
        error.code.as_deref(),
        Some(crate::dto::LAUNCH_ARGS_MEMORY_NOT_INTEGER_CODE)
    );

    // 失败的写入不许留下半截文件。
    assert!(read_instance_config(&env.layout, "inst-1")
        .expect("读")
        .is_none());
}

#[test]
fn view_reports_instance_layer_and_effective_values_apart() {
    let (env, _dir) = env();
    write_version(&env, "26.2-snapshot-2", VULKAN_VERSION);
    // 只填图形后端：其余各项都是「跟随」，生效值要给得出来。
    apply(
        &env,
        "inst-1",
        "26.2-snapshot-2",
        &LaunchArgsPatch::backend("vulkan"),
    )
    .expect("写回");
    let view = view(&env, &env.game, "inst-1", "26.2-snapshot-2");
    assert_eq!(view.graphics_backend, "vulkan");
    assert_eq!(view.graphics_backend_effective, "vulkan");
    assert!(view.graphics_backend_allowed);
    assert_eq!(view.instance_id, "inst-1");
    assert_eq!(view.memory_mb, None);
    assert_eq!(
        view.memory_effective_mb,
        unlucky_core::game::launch_overrides::DEFAULT_MAX_MEMORY_MB
    );
    assert_eq!(view.graphics_backend_options.len(), 3);
}

mod dispatch_tests {
    //! M690：`AppCommand::SetInstanceLaunchArgs` → Toast 的**端到端**（命令进、事件出），
    //! 断言失败 Toast 是 `key + args` 而不是把 core 的中文原文塞进 `text_only`。

    use unlucky_core::game::install::instance::write_profiles;
    use unlucky_core::game::{InstanceProfile, ProfileId, ProfileList};

    use crate::dto::{AppCommand, AppEvent, Backend, LaunchArgsPatch};
    use crate::toast::ToastKind;

    use crate::host::env::HostEnv;
    use crate::host::CoreHost;

    fn env_with_profile(tag: &str) -> (HostEnv, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("ull-m690-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".ULL/config")).expect("config 目录");
        let env = HostEnv::at_root(&root);
        let mut list = ProfileList::default();
        list.profiles.push(InstanceProfile {
            id: ProfileId::new("inst-1"),
            name: "One".to_string(),
            version_id: "1.20.4".to_string(),
            ..InstanceProfile::default()
        });
        write_profiles(&env.layout, &list).expect("写档案");
        (env, root)
    }

    #[test]
    fn a_bad_launch_args_command_emits_a_keyed_error_toast() {
        let (env, root) = env_with_profile("toast");
        let mut host = CoreHost::new(env);
        host.dispatch(AppCommand::SetInstanceLaunchArgs {
            id: "inst-1".to_string(),
            patch: LaunchArgsPatch {
                memory_mb: Some("4g".to_string()),
                ..LaunchArgsPatch::default()
            },
        });
        let events = host.drain_events();
        let toast = events
            .iter()
            .find_map(|event| match event {
                AppEvent::Toast(toast) if toast.kind == ToastKind::Error => Some(toast),
                _ => None,
            })
            .expect("校验失败必须回一条 Error Toast");
        assert_eq!(
            toast.key.as_deref(),
            Some(crate::dto::LAUNCH_ARGS_MEMORY_NOT_INTEGER_CODE),
            "失败 Toast 必须带稳定码（改前是 text_only 中文原文）"
        );
        assert_eq!(toast.args, vec![("text".to_string(), "4g".to_string())]);
        assert!(
            !toast
                .text
                .contains(crate::dto::LAUNCH_ARGS_MEMORY_NOT_INTEGER_CODE),
            "text 是 prose 兜底，不是码：{}",
            toast.text
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
