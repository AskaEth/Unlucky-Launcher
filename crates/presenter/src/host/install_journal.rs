//! 安装 / 存档 / 模组 / 导入已有版本过程的可回溯日志（`.ULL/logs/`，一轮一行）。
//!
//! 起因（M45）：Forge/NeoForge 装失败时，GUI 只有一行 Toast，processor 的 stderr 尾部
//! 与「哪一步挂了」在面板一关就没了。这里把安装过程按行追加到 `.ULL/logs/`
//! （与 `auth.jsonl` 同一分区），失败文案里带上日志路径，用户能自己回看。
//!
//! M736：同一形状扩到 saves / mods / adopt。四个域各写自己的文件（`install.log` /
//! `saves.log` / `mods.log` / `adopt.log`），行格式统一为 `name: message [kind]`：
//! `name` 是涉及的文件 / 世界 / 版本，`kind` 是失败大类（ASCII 变体名），`message` 是
//! 稳定码 + 参数 + `|` 后的 core 原文。**只进日志，不上屏**。
//!
//! 三条纪律（与 auth 日志同源）：
//! 1. **只追加**，不轮转、不截断（体积由「一行一条、只记诊断字段」控制）；
//! 2. **只记诊断字段**：阶段、processor 坐标、退出码、已脱敏的 stderr 尾部（core 侧脱敏）；
//! 3. **写盘尽力而为**：开不了文件就静默跳过，绝不让日志失败连累安装。

use std::io::Write;
use std::path::{Path, PathBuf};

use unlucky_core::launch::time;

use crate::dto::Reason;

use super::env::HostEnv;

/// 安装日志文件名（在 `.ULL/logs/` 下）。
pub const INSTALL_LOG_FILE: &str = "install.log";
/// 存档读写失败日志文件名。
pub const SAVES_LOG_FILE: &str = "saves.log";
/// 模组启停失败日志文件名。
pub const MODS_LOG_FILE: &str = "mods.log";
/// 导入已有版本失败日志文件名。
pub const ADOPT_LOG_FILE: &str = "adopt.log";

/// 一轮安装的日志句柄（`Clone` 很便宜：只有一个路径）。
#[derive(Debug, Clone)]
pub struct Journal {
    path: PathBuf,
}

impl Journal {
    /// 按数据根打开安装日志（`logs/` 不存在就补建；建不出来只是没有日志）。
    pub fn open(env: &HostEnv) -> Self {
        Self::open_named(env, INSTALL_LOG_FILE)
    }

    /// 按数据根打开指定文件（saves / mods / adopt 用各自的文件名）。
    pub fn open_named(env: &HostEnv, file: &str) -> Self {
        let dir = env.layout.logs();
        let _ = std::fs::create_dir_all(&dir);
        Self {
            path: dir.join(file),
        }
    }

    /// 日志路径（失败文案里给用户看）。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 追加一行（自动补 RFC3339 时间戳；写失败静默）。
    pub fn line(&self, text: &str) {
        let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
        else {
            return;
        };
        let _ = writeln!(
            file,
            "[{}] {text}",
            time::format_rfc3339_millis(time::now())
        );
    }
}

/// 失败细节的共用行：`name: message [kind]`。
///
/// install 的 `journal_report()` 与 saves / mods / adopt 的失败出口都走这一条，于是四个域的
/// 日志能被同一把 grep 读。`message` 为空时落 `(no detail)`——空行等于没落点。
#[must_use]
pub fn detail_line(name: &str, message: &str, kind: &str) -> String {
    let message = if message.is_empty() {
        "(no detail)"
    } else {
        message
    };
    format!("{name}: {message} [{kind}]")
}

/// 把一次失败写进指定日志文件（日志开不出来就静默）。
///
/// `reason` 有码时落 `code name=value … | prose`；只有原文时落原文本身。
pub fn log_failure(
    env: &HostEnv,
    file: &str,
    name: &str,
    kind: &str,
    reason: Option<&Reason>,
    detail: &str,
) {
    let message = reason.map_or_else(|| detail.to_string(), reason_message);
    Journal::open_named(env, file).line(&detail_line(name, &message, kind));
}

/// [`Reason`] → 日志里的那一段：码 + `name=value` 参数 + `|` 原文。
///
/// 与 `dto::install_reasons::log_line` 同口径；没有码时不造 `<no-code>` 前缀。
fn reason_message(reason: &Reason) -> String {
    let Some(code) = reason.code.as_deref() else {
        return reason.prose.clone();
    };
    let mut line = code.to_string();
    for (name, value) in &reason.args {
        line.push(' ');
        line.push_str(name);
        line.push('=');
        line.push_str(value);
    }
    if !reason.prose.is_empty() && reason.prose != code {
        line.push_str(" | ");
        line.push_str(&reason.prose);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_are_appended_with_a_timestamp() {
        let root = std::env::temp_dir().join(format!("ull-install-journal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let env = HostEnv::at_root(&root);
        let journal = Journal::open(&env);
        journal.line("第一行");
        journal.line("第二行");
        let text = std::fs::read_to_string(journal.path()).expect("日志存在");
        assert!(text.contains("第一行") && text.contains("第二行"), "{text}");
        assert_eq!(text.lines().count(), 2);
        assert!(text.starts_with("[2"), "带时间戳：{text}");
        assert_eq!(journal.path(), env.layout.logs().join(INSTALL_LOG_FILE));
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn named_journals_share_the_shape_and_keep_the_code_and_prose() {
        let root = std::env::temp_dir().join(format!("ull-detail-journal-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let env = HostEnv::at_root(&root);
        let reason = Reason::keyed(
            "saves.write.not_found",
            "world Missing is not there",
            vec![("dir".to_string(), "Missing".to_string())],
        );
        log_failure(
            &env,
            SAVES_LOG_FILE,
            "Missing",
            "WriteMissing",
            Some(&reason),
            "",
        );
        log_failure(&env, MODS_LOG_FILE, "a.jar", "NotFound", None, "missing");
        let saves =
            std::fs::read_to_string(env.layout.logs().join(SAVES_LOG_FILE)).expect("saves 日志");
        assert!(
            saves.contains("Missing: saves.write.not_found dir=Missing | world Missing is not there [WriteMissing]"),
            "{saves}"
        );
        let mods =
            std::fs::read_to_string(env.layout.logs().join(MODS_LOG_FILE)).expect("mods 日志");
        assert!(mods.contains("a.jar: missing [NotFound]"), "{mods}");
        assert_eq!(
            detail_line("x", "", "Kind"),
            "x: (no detail) [Kind]",
            "空细节也要留下可 grep 的落点"
        );
        std::fs::remove_dir_all(&root).ok();
    }
}
