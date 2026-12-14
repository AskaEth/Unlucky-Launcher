//! M692：基线读写与导入绑定失败的 `code()` / `args()` 加法 API 的跨 crate 判据。
//!
//! 两处都只做加法：`Display` 的旧中文句一个字没动（CLI / 日志照旧），这里同时钉「码 + 参数」与
//! 「原文逐字」两件事。变异：把任一条 `CODE_*` 改错 ⇒ 对应断言点名红；把 `Display` 改一个字 ⇒
//! 原文断言红。

use std::path::PathBuf;

use unlucky_core::addon::import::baseline::{BaselineError, PackBaseline, BASELINE_SCHEMA};
use unlucky_core::addon::import::{ImportReport, RegisteredInstance};
use unlucky_core::game::install::pack_dir;
use unlucky_core::platform::layout::LauncherLayout;

fn temp_root(tag: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("ull-m692-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("temp root");
    root
}

/// 每条基线错误都带稳定码，`Display` 与改前逐字相同。
#[test]
fn baseline_errors_carry_codes_and_keep_the_old_sentence() {
    let root = temp_root("baseline-codes");
    let path = PackBaseline::path(&root);

    // 读失败（把基线路径做成目录：Windows / Unix 的 `read` 都会失败）。
    std::fs::create_dir_all(&path).expect("make dir");
    let error = PackBaseline::load(&root).expect_err("目录不是文件");
    assert_eq!(error.code(), BaselineError::CODE_READ_FAILED);
    assert_eq!(error.args()[0].0, "path");
    assert!(
        error
            .to_string()
            .starts_with(&format!("读 {} 失败：", path.display())),
        "{error}"
    );
    std::fs::remove_dir_all(&path).ok();

    // 不是 UTF-8。
    std::fs::create_dir_all(path.parent().expect("parent")).expect("parent");
    std::fs::write(&path, [0xFFu8, 0xFE]).expect("write");
    let error = PackBaseline::load(&root).expect_err("非 UTF-8");
    assert_eq!(error.code(), BaselineError::CODE_NOT_UTF8);
    assert!(
        error.to_string().contains("不是 UTF-8"),
        "{}",
        error.to_string()
    );

    // JSON 形状不符。
    std::fs::write(&path, b"not json").expect("write");
    let error = PackBaseline::load(&root).expect_err("坏 JSON");
    assert_eq!(error.code(), BaselineError::CODE_MALFORMED);
    assert!(
        error.to_string().contains("形状不符"),
        "{}",
        error.to_string()
    );

    // schema 比本进程新。
    std::fs::write(&path, br#"{"schemaVersion": 99}"#).expect("write");
    let error = PackBaseline::load(&root).expect_err("未来版本");
    assert_eq!(error.code(), BaselineError::CODE_FUTURE_SCHEMA);
    assert_eq!(
        error.args(),
        vec![
            ("path", path.display().to_string()),
            ("schema", "99".to_string()),
            ("supported", BASELINE_SCHEMA.to_string()),
        ]
    );
    assert_eq!(
        error.to_string(),
        format!(
            "{} 的 schemaVersion=99 比本进程（{BASELINE_SCHEMA}）新",
            path.display()
        )
    );

    std::fs::remove_dir_all(&root).ok();
}

/// 序列化那一支（纯理论路径）的码、参数与原文。
#[test]
fn baseline_serialize_error_carries_its_code_and_args() {
    let error = BaselineError::Serialize {
        error: "boom".to_string(),
    };
    assert_eq!(error.code(), BaselineError::CODE_SERIALIZE_FAILED);
    assert_eq!(error.args(), vec![("error", "boom".to_string())]);
    assert_eq!(error.to_string(), "基线序列化失败：boom");
    // 既有调用方（`prepare::write_baseline`）走 `PackError::io(impl Into<String>)`。
    assert_eq!(String::from(error), "基线序列化失败：boom");
}

/// 正常序列化仍然成功（码化没有改变可写路径）。
#[test]
fn baseline_still_serializes() {
    let mut baseline = PackBaseline::default();
    baseline.insert("mods/a.jar", "sha1");
    let bytes = baseline.to_bytes().expect("序列化");
    let back: PackBaseline = serde_json::from_slice(&bytes).expect("读回");
    assert_eq!(back.sha1("mods/a.jar"), Some("sha1"));
}

/// 「实例已登记但绑不上」带稳定码、`{target}` 参数与旧中文原句。
#[test]
fn binding_failure_carries_code_and_target() {
    let root = temp_root("bind-failure");
    let layout = LauncherLayout::new(root.join(".ULL"));
    let target = root.join("instances/Better MC");
    let mut report = ImportReport::empty(target.clone());
    report.registered = Some(RegisteredInstance {
        // 布局层挡 `../` 穿越 ⇒ 读实例设置必然失败，正好造出「档案在、绑不上」那一支。
        id: "../escape".to_string(),
        name: "Better MC".to_string(),
        version_id: "1.20.1".to_string(),
        created: true,
    });

    let failure = pack_dir::bind_created_instance_reason(&layout, &target, true, &report)
        .expect("自动绑定这一档必须试一次")
        .expect_err("非法 id 必须绑定失败");
    assert_eq!(failure.code(), pack_dir::BIND_FAILED_CODE);
    let args = failure.args();
    assert_eq!(args[0], ("target", target.display().to_string()));
    assert_eq!(args[1].0, "error");
    assert!(
        failure
            .to_string()
            .starts_with("实例已登记但没能绑到导入目录（"),
        "{failure}"
    );
    assert!(failure.to_string().contains(&target.display().to_string()));

    // 兼容壳（CLI 走它）逐字等于带码版本的 `Display`。
    let legacy = pack_dir::bind_created_instance(&layout, &target, true, &report)
        .expect("同一档")
        .expect_err("同一档");
    assert_eq!(legacy, failure.to_string());

    std::fs::remove_dir_all(&root).ok();
}
