//! 崩溃分析提示词：事实头 + **日志尾部**，总字节硬上限 32 KiB（PlanDoc/15 §5.4）。
//!
//! 从 `crash_analysis.rs` 拆出来的唯一理由是 400 行硬线（AGENTS.md §3-1）。判据与行为一字未改：
//! 这里仍是 `build_prompt` 的唯一实现，调用点仍是 `App::start_crash_analysis`。
//!
//! ## 截断方向为什么是「保尾部」
//!
//! 崩溃栈、`Caused by` 链、最后一个 fatal 行都在**结尾**。从头截会把唯一有用的证据丢光。
//! 预算分配：头 ≤ `MAX_PROMPT_BYTES / 2`，其余全给尾部；尾部从最后一行往前累加，最早那一行
//! 按 UTF-8 边界**保尾**。
//!
//! ## 不读盘、不 join 整份日志
//!
//! 入参是 presenter 已经投影好的 `Logs`（实时尾随的缓冲）。这里只遍历尾部 ≤
//! [`PROMPT_TAIL_LINES`] 行，产出一份 ≤ 32 KiB 的串——不存在「先拼 20 万行再截」的中间物。

use unlucky_i18n::Lang;
use unlucky_presenter::dto::LaunchFinished;

use crate::pages;

/// 提示词总字节上限（PlanDoc/15 §5.4 的「建议 ≤32 KiB」，这里是**硬常量**）。
pub(in crate::app) const MAX_PROMPT_BYTES: usize = 32 * 1024;

/// 最多带多少行日志尾部（字节预算先到就先停）。
pub(super) const PROMPT_TAIL_LINES: usize = 200;

/// 构造给 agent 的崩溃上下文。**总字节数硬性 ≤ [`MAX_PROMPT_BYTES`]**。
pub(in crate::app) fn build_prompt(
    lang: Lang,
    finished: &LaunchFinished,
    logs: &pages::Logs,
) -> String {
    let mut header = String::new();
    match lang {
        Lang::ZhCn => {
            header.push_str("请分析这次 Minecraft 崩溃。下面的本地规则引擎没有给出确定结论。\n");
            header.push_str("只根据这些事实作答，不要修改设置、不要安装任何东西。\n\n");
        }
        Lang::En => {
            header.push_str(
                "Please analyze this Minecraft crash. The local rule engine could not reach a confident answer.\n",
            );
            header.push_str(
                "Use only the facts below. Do not change settings and do not install anything.\n\n",
            );
        }
    }
    header.push_str(&format!(
        "session: {}\ninstance_id: {}\ninstance_name: {}\noutcome: {:?}\nexit_code: {}\nuptime_ms: {}\nstartup_failure: {}\n",
        finished.session,
        finished.id,
        logs.instance.as_deref().unwrap_or("?"),
        finished.outcome,
        finished
            .exit_code
            .map_or_else(|| "?".to_string(), |code| code.to_string()),
        finished.uptime_ms,
        finished
            .failure
            .as_ref()
            .map_or("none".to_string(), |failure| format!("{failure:?}"))
    ));
    header.push_str("rule_findings:\n");
    if logs.findings.is_empty() {
        header.push_str("- none\n");
    } else {
        for finding in logs.findings.iter().take(8) {
            header.push_str(&format!(
                "- rule={} confidence={} severity={}\n",
                finding.rule,
                finding.confidence,
                finding.severity.slug()
            ));
        }
    }
    header.push_str("\nlog_tail (oldest first):\n");

    let header = cap_head(&header, MAX_PROMPT_BYTES / 2);
    let budget = MAX_PROMPT_BYTES.saturating_sub(header.len());
    let tail = log_tail(logs, budget);
    let mut prompt = header;
    prompt.push_str(&tail);
    debug_assert!(prompt.len() <= MAX_PROMPT_BYTES, "提示词超过硬上限");
    prompt
}

/// 日志尾部：从最后一行往前累加，超预算时把**最早那一行保尾部**。
fn log_tail(logs: &pages::Logs, budget: usize) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut used = 0usize;
    for line in logs.lines.iter().rev().take(PROMPT_TAIL_LINES) {
        let cost = line.text.len() + 3; // "- " + "\n"
        if used + cost > budget {
            let room = budget.saturating_sub(used + 3);
            if room > 0 {
                let piece = tail_within(&line.text, room);
                if !piece.is_empty() {
                    kept.push(piece);
                }
            }
            break;
        }
        kept.push(&line.text);
        used += cost;
    }
    let mut out = String::with_capacity(used);
    for text in kept.into_iter().rev() {
        out.push_str("- ");
        out.push_str(text);
        out.push('\n');
    }
    out
}

/// 头部的保护上限：绝不把 32 KiB 全花在事实表上（尾部才是崩溃栈）。
fn cap_head(text: &str, max: usize) -> String {
    const MARK: &str = "\n[truncated]\n";
    if text.len() <= max {
        return text.to_owned();
    }
    let room = max.saturating_sub(MARK.len());
    let mut end = room;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = text[..end].to_owned();
    out.push_str(MARK);
    out
}

/// 一段文本的**尾部** ≤ `max` 字节（按 UTF-8 边界）。
fn tail_within(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut start = text.len() - max;
    while start < text.len() && !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}
