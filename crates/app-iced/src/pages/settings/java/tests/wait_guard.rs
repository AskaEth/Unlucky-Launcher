//! 守门：`wait_until` 的**等待条件**必须单调（M515，M499 报过 / M501 复审又点到的那一类）。
//!
//! 缺陷形状（真出现过两处，都在 `tests/rescan.rs`）：
//!
//! ```ignore
//! wait_until("第一轮进作业", || queue::rounds().len() == 1);
//! ```
//!
//! **为什么「等于」不能当等待条件**：`wait_until` 是「轮询直到谓词为真」，而作业是在**另一条
//! 线程**上跑的 —— 它可能在等待方**第一次轮询之前**就跑了好几轮（线程被调度得比 `while` 的第一
//! 圈还早）。那一刻 `len()` 直接跳到 2，`== 1` **永远**不再成立 ⇒ 白等满 5 秒走超时分支，而且报
//! 出来的是「等超时了：第一轮进作业」这句**误导性**的话：作业明明跑了，被判据形式判成没跑。
//!
//! 判据形式表（`done` 是「等到了」这个谓词）：
//!
//! | 形式 | 单调？ | 为什么 |
//! |---|---|---|
//! | `len() >= N` / `!len().is_empty()` / `!flag` | ✅ | 一旦为真就不再变假（进度只会往前） |
//! | `len() == N` | ❌ | 进度可能**跳过** N（本类的正主） |
//! | `len() < N` / `len() <= N` | ❌ | 谓词会**先真后假**：真到那时已经越过去了 |
//!
//! **语义断言不在扫描范围**：等待结束之后那些 `assert_eq!(rounds.len(), 2)` /
//! 文档里的 `rounds.len() == 1` 是「第二轮跑没跑」的**判据**（`rescan.rs` 的
//! `a_request_with_no_scan_running_runs_exactly_once` 就靠它），改成 `>=` 就丢了判据。所以这条
//! 守门只扫 `wait_until(` 的**实参**，不扫其他任何地方。
//!
//! 为什么钉源码而不是加运行时用例：要复现得掐准「作业在首次轮询前跑完两轮」，靠线程调度几乎
//! 复现不出来（变异证明是**改源码**触发的，见下方用例文档）。

use std::path::{Path, PathBuf};

/// 调用点/定义共用的前缀：`wait_until(`。
const CALL: &str = "wait_until(";

/// 本 crate 根目录（编译期注入，换机器也成立）。
fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// 递归收集 `dir` 下的 `.rs` 文件（`src/**`）。
fn rust_files(dir: &Path, collected: &mut Vec<PathBuf>) {
    let entries =
        std::fs::read_dir(dir).unwrap_or_else(|error| panic!("读不动 {}：{error}", dir.display()));

    for entry in entries {
        let path = entry.expect("目录项读失败").path();
        if path.is_dir() {
            rust_files(&path, collected);
        } else if path.extension().is_some_and(|ext| ext == "rs")
            // 本文件自己引用了被禁的形式（上面那张表、下面的断言文案）⇒ 跳过，否则恒红。
            && path.file_name().is_none_or(|name| name != "wait_guard.rs")
        {
            collected.push(path);
        }
    }
}

fn sources() -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    rust_files(&manifest_dir().join("src"), &mut files);

    files
        .into_iter()
        .map(|path| {
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("读不动 {}：{error}", path.display()));
            (path, text)
        })
        .collect()
}

/// 配平 `text[open]` 这个左括号，返回括号内的原文；不配平（多半是散文或字面量）⇒ `None`。
///
/// 字符串字面量里成对的括号**不算**层级（`wait_until("…(…", || …)` 这种消息串不该把扫描带偏）。
fn inside_parens(text: &str, open: usize) -> Option<&str> {
    let mut depth = 0usize;
    let mut quoted = false;
    for (offset, ch) in text[open..].char_indices() {
        match ch {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return text.get(open + 1..open + offset);
                }
            }
            _ => {}
        }
    }
    None
}

/// 每个 `wait_until(` **调用点**的（起始行号，实参原文）；跳过 `fn wait_until(` 这条定义本身。
fn call_arguments(text: &str) -> Vec<(usize, String)> {
    let mut calls = Vec::new();
    for (start, _) in text.match_indices(CALL) {
        if text
            .get(..start)
            .is_some_and(|head| head.trim_end().ends_with("fn"))
        {
            continue;
        }
        let Some(arguments) = inside_parens(text, start + CALL.len() - 1) else {
            continue;
        };
        let line = text
            .get(..start)
            .map_or(0, |head| head.matches('\n').count())
            + 1;
        calls.push((line, arguments.to_string()));
    }
    calls
}

/// 谓词里的非单调比较（`==` / `<`）；`->`（返回类型）与 `::<`（泛型实参）不算比较。
fn non_monotonic(arguments: &str) -> Option<&'static str> {
    if arguments.contains("==") {
        return Some("==");
    }
    let mut previous = None;
    for ch in arguments.chars() {
        if ch == '<' && previous != Some(':') && previous != Some('-') {
            return Some("<");
        }
        if !ch.is_whitespace() {
            previous = Some(ch);
        }
    }
    None
}

/// **等待条件不许写成等于**：扫 `src/**` 里每个 `wait_until(` 的实参，出现 `==` / `<` 即红。
///
/// 抓得住：把等待条件从 `!x.is_empty()` / `>= N` 改回 `== N`（本类缺陷的原文）、或写成 `< N` /
/// `<= N`。
/// 抓不住：①`wait_until` 之外的轮询循环（本 crate 其他文件里的 `while … && Instant::now() <
/// deadline` 自己没有工具函数，各写一份；要覆盖得先把它们统一到同一个助手）；②别的 crate 里的
/// 同名助手（本守门只扫本 crate 的 `src/**`）。
///
/// 变异证明（真跑）：把 `rescan.rs` 的第一条等待条件改回 `rounds().len() == 1` ⇒ 本用例红，
/// 断言原文点名「…/rescan.rs:63 的实参里有 ==」；还原 `!rounds().is_empty()` ⇒ 绿。
#[test]
fn the_wait_conditions_are_monotonic() {
    let mut sites = 0usize;
    let mut offenders = Vec::new();

    for (path, text) in sources() {
        for (line, arguments) in call_arguments(&text) {
            sites += 1;
            if let Some(op) = non_monotonic(&arguments) {
                offenders.push(format!(
                    "{}:{line} 的实参里有 `{op}`：{arguments}",
                    path.display()
                ));
            }
        }
    }

    assert!(
        sites > 0,
        "一条 `wait_until(` 都没扫到：扫描逻辑坏了，这条门禁等于没跑"
    );
    assert!(
        offenders.is_empty(),
        "等待条件必须单调（`>= N` / `is_empty()` 取反 / `!flag`）：作业可能在**首次轮询之前**\
         就跑了好几轮，`== N` 会永不成立、白等满预算再报一句误导性的超时。\n{}",
        offenders.join("\n")
    );
}
