//! 用系统默认浏览器打开授权 URL（授权码流唯一需要宿主做的事）。
//!
//! core 只负责拼授权 URL 与等本地回调（`core::auth::microsoft::authcode`）；
//! 「谁来打开浏览器」是宿主的决定：GUI 走这里，CLI/无浏览器场景仍用设备码流。
//!
//! 平台差异收在 [`launcher`] 一处，不往业务代码里散写 `cfg` 补丁（`AGENTS.md` §7）。
//!
//! ## M679：失败改给 `Reason`（码 + 参数）
//!
//! 两句中文搬到 `crates/i18n/src/catalog/toast.rs` 链尾（码表见 `dto::host_reasons`）。
//! **码已备、UI 还没取用**：唯一消费点 `host::accounts::login` 把失败塞进
//! `DeviceLoginView::browser_waiting` 的 `message`（诊断字段，`app-iced` 今天不渲染它），
//! 所以这里只取 `prose` 保持原有可见文字零变化。接线（「打开浏览器失败对用户可见」）另行
//! file finding / 排期，别把这一条当成已闭环。

use std::process::Command;

use crate::dto::{host_reason, Reason, OPEN_URL_INVALID_CODE, OPEN_URL_LAUNCH_FAILED_CODE};

/// URL 的 scheme 闸门（[`open_url`] 的第一步）：只接受 http/https。
///
/// 单独出来是给 UI 侧用例用的：它判「拒绝」时**不会拉起进程**——`open_url` 在单测里真跑
/// 会开一个浏览器窗口，而 CI 与开发机都不该有那个副作用。
///
/// # Errors
///
/// 不是 http/https ⇒ [`OPEN_URL_INVALID_CODE`]（`{url}`）。
pub fn validate_url(url: &str) -> Result<(), Reason> {
    if url.starts_with("https://") || url.starts_with("http://") {
        return Ok(());
    }
    Err(host_reason(
        OPEN_URL_INVALID_CODE,
        vec![("url", url.to_string())],
    ))
}

/// 拉起系统默认浏览器打开 `url`（只接受 http/https）。
///
/// 不等待浏览器退出：用户可能在浏览器里停留几分钟，宿主只关心「有没有拉起来」。
///
/// # Errors
///
/// URL 不是 http/https ⇒ [`OPEN_URL_INVALID_CODE`]（`{url}`）；进程拉不起来 ⇒
/// [`OPEN_URL_LAUNCH_FAILED_CODE`]（`{program}` / `{error}`）。
pub fn open_url(url: &str) -> Result<(), Reason> {
    validate_url(url)?;
    let (program, args) = launcher(url);
    Command::new(program)
        .args(args)
        .spawn()
        .map(|_child| ())
        .map_err(|error| {
            host_reason(
                OPEN_URL_LAUNCH_FAILED_CODE,
                vec![
                    ("program", program.to_string()),
                    ("error", error.to_string()),
                ],
            )
        })
}

#[cfg(target_os = "windows")]
fn launcher(url: &str) -> (&'static str, Vec<String>) {
    // `rundll32` 不用 shell，URL 里的 `&` 不会被当成命令分隔符（`cmd /C start` 会）。
    (
        "rundll32",
        vec!["url.dll,FileProtocolHandler".to_string(), url.to_string()],
    )
}

#[cfg(target_os = "macos")]
fn launcher(url: &str) -> (&'static str, Vec<String>) {
    ("open", vec![url.to_string()])
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn launcher(url: &str) -> (&'static str, Vec<String>) {
    ("xdg-open", vec![url.to_string()])
}

#[cfg(test)]
mod tests {
    use super::{launcher, open_url, validate_url};
    use crate::dto::OPEN_URL_INVALID_CODE;

    #[test]
    fn rejects_non_http_urls() {
        assert!(open_url("javascript:alert(1)").is_err());
        assert!(open_url("").is_err());
        // 合法 URL 只验命令形态，不在单测里真去拉浏览器。
        let (program, args) = launcher("http://localhost:1234/auth?code=a&state=b");
        assert!(!program.is_empty());
        assert!(args
            .iter()
            .any(|arg| arg.contains("http://localhost:1234/auth")));
    }

    /// M725：scheme 闸门是 `open_url` 的第一步，UI 用例靠它验「非法 URL 被拒」而不拉起进程。
    #[test]
    fn the_scheme_gate_accepts_only_http_and_https() {
        assert!(validate_url("http://example.invalid/").is_ok());
        assert!(validate_url("https://example.invalid/").is_ok());
        for bad in [
            "",
            "javascript:alert(1)",
            "file:///C:/x",
            "modrinth.com/mod/sodium",
        ] {
            let reason = validate_url(bad).expect_err(bad);
            assert_eq!(reason.code.as_deref(), Some(OPEN_URL_INVALID_CODE));
            assert_eq!(reason.args, vec![("url".to_string(), bad.to_string())]);
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_uses_the_file_protocol_handler() {
        let (program, args) = launcher("https://example.invalid/");
        assert_eq!(program, "rundll32");
        assert_eq!(args[0], "url.dll,FileProtocolHandler");
        assert_eq!(args[1], "https://example.invalid/");
    }
}
