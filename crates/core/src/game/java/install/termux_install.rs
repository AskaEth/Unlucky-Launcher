//! `install` 的 Termux 分支：JDK 由系统包管理器装进 `$PREFIX`，不是可下载的归档。
//!
//! 单独成模块有两个理由：`.deb` 这条路与归档链**没有共用步骤**（不查版本元数据、不下载、
//! 不解压、不校验 sha256），留在 `install()` 里只能是一段嵌在中间的 if；而 `install.rs`
//! 贴着 400 行红线（拆分前 456 行，见 `guards.yml` 的 `file-size`）。

use super::super::error::{JavaError, JavaErrorKind};
use super::super::extract;
use super::super::location::JavaInstallRoot;
use super::super::probe::{self, JavaOrigin};
use super::super::release::{JdkArchive, JdkRelease};
use super::super::source::ChainLog;
use super::super::termux::{self, Installed, TermuxError};
use super::super::vendor::JdkVendor;
use super::InstalledJdk;

/// Termux 分支的结果。
pub(super) enum Outcome {
    /// 系统包装成了，`install` 直接返回它（装箱只为让枚举别撑到 392 字节，
    /// 这条路一次安装才走一次）。
    Done(Box<InstalledJdk>),
    /// 不该走这条分支，或者走了但失败（原因已进 `chain` 与 `reasons`）——把 chain 还给调用方，
    /// 由它继续跑归档回退链。
    Skipped(ChainLog),
}

/// 尝试走 Termux 系统包。
///
/// 语义（D23「`--vendor` 钉死一家、不自动降级」）：
/// - `pinned = Some(Termux)`：只走这条，失败直接冒泡；
/// - `pinned = None`：Termux 上先试系统包，失败记一条降级原因后继续归档链；
/// - 其它平台：`Ok(Skipped(chain))`，一个字节都不动。
///
/// # Errors
///
/// 只有「钉死 termux」且失败时才返回错误；其余失败一律降级成 `reasons` 里的一行。
pub(super) async fn attempt(
    pinned: Option<JdkVendor>,
    major: u32,
    location: &JavaInstallRoot,
    chain: ChainLog,
    reasons: &mut Vec<String>,
) -> Result<Outcome, JavaError> {
    let available = termux::available();
    attempt_with(
        pinned,
        major,
        location,
        chain,
        reasons,
        available,
        termux::install,
    )
    .await
}

/// [`attempt`] 的可注入版本：宿主判定与安装器由调用方给，用例因此离线可跑。
async fn attempt_with<F, Fut>(
    pinned: Option<JdkVendor>,
    major: u32,
    location: &JavaInstallRoot,
    chain: ChainLog,
    reasons: &mut Vec<String>,
    available: bool,
    install: F,
) -> Result<Outcome, JavaError>
where
    F: FnOnce(u32) -> Fut,
    Fut: std::future::Future<Output = Result<Installed, TermuxError>>,
{
    let wanted = match pinned {
        Some(JdkVendor::Termux) => true,
        Some(_) => false,
        None => available,
    };
    if !wanted {
        return Ok(Outcome::Skipped(chain));
    }
    if !available {
        return Err(
            JavaError::new(JavaErrorKind::Unsupported, "termux 源只在 Termux 里可用")
                .with_hint("普通 Linux/Windows 用 --vendor temurin|oracle|microsoft|zulu"),
        );
    }
    let mut chain = chain;
    match install(major).await.map_err(JavaError::from) {
        Ok(installed) => {
            let home = installed.home;
            let reused = installed.reused;
            let mut runtime = probe::probe(&extract::java_binary(&home), JavaOrigin::Managed);
            runtime.vendor = Some(JdkVendor::Termux.id().to_string());
            let version = runtime.version.clone().unwrap_or_else(|| major.to_string());
            let release = JdkRelease {
                vendor: JdkVendor::Termux,
                major,
                version,
                semver: None,
                release_name: format!("Termux openjdk-{major}"),
                archive: JdkArchive {
                    name: format!("openjdk-{major}.deb"),
                    url: String::new(),
                    sha256: String::new(),
                    size: 0,
                },
            };
            chain.hit(JdkVendor::Termux, format!("命中 {}", release.summary()));
            Ok(Outcome::Done(Box::new(InstalledJdk {
                major: release.major,
                vendor: JdkVendor::Termux,
                release,
                root: home,
                mode: location.mode,
                archive: std::path::PathBuf::new(),
                runtime,
                downloaded: if reused {
                    None
                } else {
                    Some("termux".to_string())
                },
                bytes: 0,
                files: 0,
                extracted: false,
                chain,
            })))
        }
        Err(error) => {
            if pinned == Some(JdkVendor::Termux) {
                return Err(error);
            }
            chain.failed(JdkVendor::Termux, error.message().to_string());
            reasons.push(format!("termux：{}", error.message()));
            Ok(Outcome::Skipped(chain))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::source::{AttemptOutcome, ChainLog};
    use super::super::termux::{Installed, TermuxError, TermuxErrorKind};
    use super::attempt_with;
    use crate::game::java::error::JavaError;
    use crate::game::java::location::JavaInstallRoot;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ull-termux-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }

    /// 真实构造点：系统包装成时 `chain.hit` 的 outcome 必须是 `Hit`。
    ///
    /// 变异证明：把 `chain.hit(...)` 改成 `chain.failed(...)` ⇒ 本用例红。
    #[tokio::test]
    async fn a_successful_system_package_records_hit() {
        let dir = temp_dir("hit");
        let location = JavaInstallRoot::custom(dir.join("java-managed"));
        let home = dir.join("jdk-17");
        std::fs::create_dir_all(&home).expect("建假 JDK 根");
        let stub_home = home.clone();
        let mut reasons = Vec::new();

        let outcome = attempt_with(
            None,
            17,
            &location,
            ChainLog::new(),
            &mut reasons,
            true,
            move |_| async move {
                Ok(Installed {
                    home: stub_home,
                    reused: false,
                })
            },
        )
        .await
        .expect("系统包装成时必须返回 Done");

        let super::Outcome::Done(installed) = outcome else {
            panic!("应命中 Termux 系统包");
        };
        assert_eq!(installed.chain.attempts()[0].outcome(), AttemptOutcome::Hit);
        assert_eq!(installed.chain.attempts()[0].code(), "java_attempt_hit");
        assert!(reasons.is_empty(), "命中不该留下降级原因");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 真实构造点：`chain.failed` 的 outcome 必须是 `Failed`，且文本/提示逐字不变。
    ///
    /// 变异证明：把 `chain.failed(...)` 改成 `chain.skip(...)` ⇒ 本用例 red；
    /// 把 `map_err(JavaError::from)` 换成另一句提示 ⇒ hint 断言 red。
    #[tokio::test]
    async fn a_failed_system_package_records_failed_and_keeps_the_text() {
        let dir = temp_dir("fail");
        let location = JavaInstallRoot::custom(dir.join("java-managed"));
        let message = "Termux 包安装失败（试过 4 个镜像）：x";
        let hint = "确认 apt 可用、磁盘空间足够，或手动 `pkg install openjdk-<major>`";
        let error = TermuxError::new(TermuxErrorKind::Install, message).with_hint(hint);
        let stub = error.clone();
        let mut reasons = Vec::new();

        let outcome = attempt_with(
            None,
            17,
            &location,
            ChainLog::new(),
            &mut reasons,
            true,
            move |_| async move { Err(stub) },
        )
        .await
        .expect("未钉死时失败只降级，不冒泡");

        let super::Outcome::Skipped(chain) = outcome else {
            panic!("系统包失败后应把 chain 还给归档链");
        };
        assert_eq!(chain.attempts()[0].outcome(), AttemptOutcome::Failed);
        assert_eq!(chain.attempts()[0].code(), "java_attempt_failed");
        assert_eq!(
            chain.attempts()[0].detail,
            message,
            "chain.failed 文本必须逐字等于旧 JavaError::message"
        );
        assert_eq!(reasons, vec![format!("termux：{message}")]);

        let java = JavaError::from(error);
        assert_eq!(java.message(), message);
        assert_eq!(java.hint(), Some(hint), "hint 必须原样带过去");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
