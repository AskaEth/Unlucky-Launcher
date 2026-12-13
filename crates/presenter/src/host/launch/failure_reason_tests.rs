//! M681：**真实失败路径**填了 `LaunchFailureView.reason`（不是只补 `reason: None`）。
//!
//! 覆盖两条能稳定复现的真实路径：
//! - `identity::resolve`（账户不存在）→ `launch.failure.account_not_found`；
//! - `launch::build_request_with`（版本 JSON 缺失）→ `launch.failure.manifest_read`。
//!
//! spawn 的两条构造点是 `Launcher::spawn` / `session.finish()` 的失败出口，要起真进程才能走到；
//! 它们与这里同形（`LaunchFailureView::with_reason` + `launch_failure_reason`），由源码 diff 审计，
//! 不在本文件重复造进程。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use unlucky_core::game::java::{JavaRequirement, RequirementSource};
use unlucky_core::launch::request::JavaSelection;
use unlucky_core::setting::error::io_reason;

use crate::dto::{
    LaunchFailureStage, LAUNCH_FAILURE_ACCOUNT_NOT_FOUND_CODE, LAUNCH_FAILURE_MANIFEST_READ_CODE,
};

use super::super::identity;
use super::super::HostEnv;
use super::{build_request_with, JavaPick, LaunchTarget};

/// 一次性临时根（同 `super::tests::TempDir`：不引第三方 tempfile）。
struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ull-launch-reason-{tag}-{}-{seq}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("建临时目录");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 装配一处不读盘、不探测的 Java（manifest 读取失败发生在 Java 之后，这里只需要一个能放进去的值）。
fn fake_java() -> JavaPick {
    JavaPick {
        selection: JavaSelection::new(PathBuf::from("java"), 17, 64),
        summary: String::new(),
        required: JavaRequirement::new(8, None, RequirementSource::Table),
        mismatch: None,
        probed_major: Some(17),
    }
}

fn target(version_id: &str) -> LaunchTarget {
    LaunchTarget {
        id: "inst-1".to_string(),
        name: "demo".to_string(),
        version_id: version_id.to_string(),
        account: None,
    }
}

#[test]
fn a_missing_account_carries_the_stable_code_and_the_key() {
    let dir = TempDir::new("identity");
    let env = HostEnv::at_root(dir.path());

    let failure = identity::resolve(&env, Some("ghost")).expect_err("账户不存在必须失败");

    assert_eq!(failure.stage, LaunchFailureStage::Identity);
    let reason = failure.reason.expect("真实身份失败必须填 reason");
    assert_eq!(
        reason.code.as_deref(),
        Some(LAUNCH_FAILURE_ACCOUNT_NOT_FOUND_CODE)
    );
    assert_eq!(
        reason.args,
        vec![("key".to_string(), "ghost".to_string())],
        "定位参数（用户输入的账户 key）一个都不能丢"
    );
    assert!(
        failure.detail.contains("找不到账户 `ghost`"),
        "detail 保留改前原文（日志 / 崩溃报告取证）：{}",
        failure.detail
    );
}

#[test]
fn a_missing_version_manifest_carries_the_stable_code_and_the_path() {
    let dir = TempDir::new("manifest");
    let env = HostEnv::at_root(dir.path());
    std::fs::create_dir_all(env.layout.config()).expect("config 目录");

    let failure = build_request_with(&env, &target("1.20.1"), fake_java())
        .expect_err("版本 JSON 不存在必须失败");

    assert_eq!(failure.stage, LaunchFailureStage::VersionManifest);
    let reason = failure.reason.expect("真实装配失败必须填 reason");
    assert_eq!(
        reason.code.as_deref(),
        Some(LAUNCH_FAILURE_MANIFEST_READ_CODE)
    );
    let path = reason
        .args
        .iter()
        .find(|(name, _)| name == "path")
        .map(|(_, value)| value.as_str())
        .expect("必须带 {path}");
    assert!(path.ends_with("1.20.1.json"), "{path}");
    let error = reason
        .args
        .iter()
        .find(|(name, _)| name == "error")
        .map(|(_, value)| value.as_str())
        .expect("必须带 {error}");
    // P2-1：`{error}` 必须是 `io_reason` 的**语言中立**产物，不是 `io::Error::Display`。
    // 中文 Windows 上同一个 OS 错误的 Display 是「系统找不到指定的文件。 (os error 2)」；
    // 旧写法会把这一句塞进 En 模板。这里从参数里取回 errno，再用同一个 OS 错误构造期望值，
    // Windows 的 2 / 3（文件 / 路径找不到）都能对，旧写法当场红。
    let os_code: i32 = error
        .rsplit_once("os error ")
        .and_then(|(_, tail)| tail.trim_end_matches(')').parse().ok())
        .unwrap_or_else(|| panic!("{{error}} 不是 io_reason 形态：{error}"));
    let source = std::io::Error::from_raw_os_error(os_code);
    assert_eq!(
        error,
        io_reason(&source),
        "{{error}} 必须走 io_reason：{error}"
    );
    assert_ne!(
        error,
        source.to_string(),
        "{{error}} 不许是本地化的 io::Error::Display：{error}"
    );
    assert!(
        failure.detail.contains("："),
        "detail 保留改前的「路径：错误」形状：{}",
        failure.detail
    );
}
