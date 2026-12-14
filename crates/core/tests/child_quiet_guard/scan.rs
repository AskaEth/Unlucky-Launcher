//! 从 `child_quiet_guard.rs` 分出的扫描器（每条判据的说明写在各自函数的文档注释里）。

use std::fs;
use std::path::{Path, PathBuf};

/// 「这一行看起来是代码」：非空，且不是以 `/`（`//`、`/*`）或 `*`（`*/`、续行）开头。
pub(super) fn looks_like_code(line: &str) -> bool {
    let trimmed = line.trim();
    !trimmed.is_empty() && !trimmed.starts_with(['/', '*'])
}

/// `crates/`（`CARGO_MANIFEST_DIR` 的上一级）。守卫的射程就是它，不多不少。
pub(super) fn crates_root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let crates = manifest.parent().expect("`crates/core` 没有上一级");
    crates.to_path_buf()
}

pub(super) fn read_source(root: &Path, rel: &str) -> String {
    fs::read_to_string(root.join(rel))
        .unwrap_or_else(|error| panic!("读不到 crates/{rel}：{error}"))
}

pub(super) fn rust_files(root: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        let entries =
            fs::read_dir(dir).unwrap_or_else(|error| panic!("读不到 {}：{error}", dir.display()));
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let rel = path.strip_prefix(root).expect("strip_prefix 失败");
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }

    let mut files = Vec::new();
    walk(root, root, &mut files);
    files.sort();
    files
}

/// 去掉注释后的可见行（行号保留，报错能指到原文件）。
///
/// **`/*` 只在行首才算块注释开头**（M213 复审 P1-1）：本仓库的文档注释与字符串里到处是 glob
/// （`/usr/lib/jvm/*`、`"mods/*.jar"`），行中认 `/*` 会让 `in_block` 一去不回，把该文件从那
/// 里到 EOF 全吞掉。代价是行中开始的跨行块注释之后那几行会被当成代码（方向：误报）。
pub(super) fn code_lines(text: &str) -> Vec<(usize, &str)> {
    let mut visible: Vec<(usize, &str)> = Vec::new();
    let mut in_block = false;
    for (index, raw) in text.lines().enumerate() {
        let number = index + 1;
        let trimmed = raw.trim_start();
        if in_block {
            // 块内只认 `*/`：它后面剩的残段可能是代码（`*/ let x = 1;`）。
            if let Some(end) = trimmed.find("*/") {
                in_block = false;
                push_tail(&mut visible, number, &trimmed[end + 2..]);
            }
            continue;
        }
        if trimmed.starts_with("//") {
            continue;
        }
        if trimmed.starts_with("/*") {
            match trimmed.find("*/") {
                Some(end) => push_tail(&mut visible, number, &trimmed[end + 2..]),
                None => in_block = true,
            }
            continue;
        }
        visible.push((number, raw));
    }
    visible
}

/// 块注释收尾后的残段：不是空、也不是新的一条整行注释，才算可见代码。
pub(super) fn push_tail<'a>(visible: &mut Vec<(usize, &'a str)>, number: usize, tail: &'a str) {
    let tail = tail.trim_start();
    if !tail.is_empty() && !tail.starts_with("//") {
        visible.push((number, tail));
    }
}

/// 本文件里由 `std::process::Command` 导出的别名（`use ... Command as X;` / `type X = …Command;`）。
pub(super) fn command_aliases(text: &str) -> Vec<String> {
    let mut aliases = Vec::new();
    for (_, line) in code_lines(text) {
        // `use std::process::Command as Spawn;` / `use std::process::{Command as Spawn};`
        if let Some(at) = line.find("Command as ") {
            let ident: String = line[at + "Command as ".len()..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !ident.is_empty() {
                aliases.push(ident);
            }
            continue;
        }
        // `type Cmd = std::process::Command;` —— 别名在 `=` 的**左边**。
        let trimmed = line.trim_start();
        if trimmed.starts_with("type ") && line.ends_with("Command;") {
            if let Some(ident) = trimmed
                .split_whitespace()
                .find(|word| *word != "type" && !word.contains('='))
            {
                aliases.push(ident.to_string());
            }
        }
    }
    aliases
}

pub(super) fn is_spawn_site(line: &str, aliases: &[String]) -> bool {
    line.contains("Command::new(")
        || aliases
            .iter()
            .any(|alias| line.contains(&format!("{alias}::new(")))
}
