//! M690：core 侧新增的 `code()` / `args()` 加法 API 的跨 crate 判据。
//!
//! 三处（打开目录 / 启动参数校验 / 组装告警）都只做加法：`Display` 的旧中文句一个字没动，
//! 所以这里同时钉「码 + 参数」与「原文逐字」两件事。

use std::path::PathBuf;

use unlucky_core::game::launch_overrides::{
    GraphicsBackend, LaunchOverrides, LaunchOverridesError, LaunchOverridesPatch,
};
use unlucky_core::launch::args_table::AssemblyWarning;
use unlucky_core::platform::opener::OpenError;

#[test]
fn opener_codes_are_stable_and_ascii() {
    let missing = OpenError::DirectoryMissing {
        path: PathBuf::from("D:/ULL/saves"),
        error: std::io::Error::from(std::io::ErrorKind::NotFound),
    };
    assert_eq!(missing.code(), "platform.open_dir.missing");
    assert_eq!(missing.args()[0].0, "path");
    assert!(missing
        .to_string()
        .starts_with("找不到目录（D:/ULL/saves）"));

    let not_dir = OpenError::NotADirectory {
        path: PathBuf::from("D:/ULL/saves.zip"),
    };
    assert_eq!(not_dir.code(), "platform.open_dir.not_a_directory");
    assert_eq!(
        not_dir.args(),
        vec![("path", "D:/ULL/saves.zip".to_string())]
    );
    assert_eq!(not_dir.to_string(), "不是目录（D:/ULL/saves.zip）");
}

#[test]
fn launch_args_errors_carry_codes_and_args() {
    let error = LaunchOverrides::default()
        .patched(&LaunchOverridesPatch {
            memory_mb: Some("4g".to_string()),
            ..LaunchOverridesPatch::default()
        })
        .expect_err("非整数要报错");
    assert_eq!(error.code(), LaunchOverridesError::CODE_MEMORY_NOT_INTEGER);
    assert_eq!(error.args(), &[("text", "4g".to_string())]);
    assert_eq!(error.to_string(), "内存需要是整数（MiB），收到 `4g`");

    let error = LaunchOverrides::default()
        .patched(&LaunchOverridesPatch::backend("metal"))
        .expect_err("未知后端要报错");
    assert_eq!(error.code(), LaunchOverridesError::CODE_BACKEND_UNKNOWN);
    assert_eq!(
        error.args()[1],
        ("options", "default / opengl / vulkan".to_string())
    );

    // `default` 仍是「清空回跟随」，不是一条错误。
    let cleared = LaunchOverrides {
        graphics_backend: Some(GraphicsBackend::Vulkan),
        ..LaunchOverrides::default()
    }
    .patched(&LaunchOverridesPatch::backend("default"))
    .expect("default 必须放行");
    assert!(cleared.graphics_backend.is_none());
}

#[test]
fn assembly_warnings_carry_codes_and_args_without_changing_display() {
    let checks = [
        (
            AssemblyWarning::Log4jConfigMissing,
            "launch.warning.log4j_missing",
            0,
        ),
        (
            AssemblyWarning::ProxyJvmArgsSkipped,
            "launch.warning.proxy_jvm_args_skipped",
            0,
        ),
        (
            AssemblyWarning::MemoryMinIgnored {
                min_mb: 8192,
                max_mb: 4096,
            },
            "launch.warning.memory_min_ignored",
            2,
        ),
        (
            AssemblyWarning::QuickPlayDegraded {
                address: "example.invalid".to_string(),
            },
            "launch.warning.quick_play_degraded",
            1,
        ),
        (
            AssemblyWarning::QuickPlayAddressInvalid {
                address: "not an address".to_string(),
            },
            "launch.warning.quick_play_address_invalid",
            1,
        ),
        (
            AssemblyWarning::QuickPlayUnsupported {
                version: "1.20.1".to_string(),
            },
            "launch.warning.quick_play_unsupported",
            1,
        ),
        (
            AssemblyWarning::GraphicsBackendSkipped {
                version: "1.20.1".to_string(),
            },
            "launch.warning.graphics_backend_skipped",
            1,
        ),
    ];
    for (warning, code, arg_count) in checks {
        assert_eq!(warning.code(), code);
        assert_eq!(warning.args().len(), arg_count, "{code}");
        assert!(warning.code().is_ascii());
        assert!(!warning.to_string().is_empty(), "Display 仍是旧中文句");
    }
    assert_eq!(
        AssemblyWarning::MemoryMinIgnored {
            min_mb: 8192,
            max_mb: 4096
        }
        .to_string(),
        "-Xms8192m 大于 -Xmx4096m，已忽略 -Xms"
    );
}
