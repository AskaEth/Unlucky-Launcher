//! 会话「是不是**用户自己点了停止**」的唯一派生点（M608）。
//!
//! 从 `host/logs.rs` 拆出（那边贴着 400 行硬线）。对外由 `logs::location::sessions`
//! 一次调用填好两位。判据、代价与退回行为见 [`ending_of`] 的文档。

use std::path::Path;

use serde_json::Value;
use unlucky_core::launch::session_index::SessionIndexEntry;

use super::{event_path, HostEnv};

/// 这一场是怎么结束的：`(是不是用户停止, 是不是被外部结束)`（M608 / M671 的唯一派生点）。
///
/// ## 判据
///
/// 索引里没有这一位（`SessionIndexEntry` 是 core 写的，M608 的 scope 不含它），但它有
/// `exit_type`：用户停止 / 外部强杀 ⇒ core 的 `ExitAnalysis` 都落 `ExitType::Killed`。两者在
/// 进程侧同形，「是不是我们发的」靠启动器自己的登记（`kill_registry` / `stop()`）判断，而那一格
/// **没有落盘**。能落盘的是会话尾行的 `session_end.payload.reason`：`LaunchSession::finish` 按
/// `killed`（含 `kill_registry` 那一路，即 presenter 的 `tree_kill`）写 `"killed"`，否则写 `"exit"`。
///
/// | 情形 | `exit_type` | `session_end.reason` | 两位 |
/// |---|---|---|---|
/// | 用户点停止 / `tree_kill` 兜底 | `killed` | `killed` | `(true, false)` |
/// | 外部强杀（D10，M671） | `killed` | `exit` | `(false, true)` |
/// | 真崩溃 | `application_error` | `exit` | `(false, false)` |
/// | 正常退出 | `normal` | `exit` | `(false, false)` |
///
/// ## 代价（谁在乎：M587 的「打开日志 3747ms」）
///
/// `exit_type != "killed"` 的会话**一次盘都不读**（绝大多数）；只有「可能被我们杀过」的那几场
/// 读一次文件尾（4 KiB）。这个函数只在**建会话列表**时跑（`sessions`：启动、每场收尾、手动刷新），
/// 渲染路径只读算好的 [`crate::dto::LogSession::stopped`] —— 不在任何一帧里读盘。
///
/// **一次读盘、两位一起派生**（M671）：两者都要求索引 `exit_type == "killed"`，再按尾行的
/// `session_end.payload.reason` 分开——`"killed"` = 用户停止 / `tree_kill`；`"exit"` = 外部强杀
/// （D10 命中者）；读不出来 ⇒ 两位都 `false`（按崩溃显示）。调用方
/// （[`super::location::sessions`]）用它一次填好 [`crate::dto::LogSession`] 的两格。
pub(super) fn ending_of(env: &HostEnv, entry: &SessionIndexEntry) -> (bool, bool) {
    if entry.exit_type.as_deref() != Some("killed") {
        return (false, false);
    }
    match end_reason(&event_path(env, entry)).as_deref() {
        Some("killed") => (true, false),
        Some("exit") => (false, true),
        _ => (false, false),
    }
}

/// 事件流**尾行**里 `session_end` 的 `reason`（`killed` / `exit` / …）。
///
/// 只读文件尾 `TAIL_BYTES`（4 KiB）：`session_end` 是 [`SessionWriter`] 写的最后一条事件
/// （`core::launch::session`），一行不到 200 字节。文件被截断 / 没有这一条 ⇒ `None`
/// （调用方按「推不出来」处理，别在这里猜）。
///
/// [`SessionWriter`]: unlucky_core::launch::session::SessionWriter
fn end_reason(path: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};

    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let from = len.saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    text.lines().rev().find_map(|line| {
        let event: Value = serde_json::from_str(line.trim()).ok()?;
        if event.get("kind").and_then(Value::as_str) != Some("session_end") {
            return None;
        }
        event
            .pointer("/payload/reason")
            .and_then(Value::as_str)
            .map(str::to_string)
    })
}

/// 读文件尾的字节数：`session_end` 是最后一行，200 字节够；留 4 KiB 容忍最后一行前面还有
/// 十几行日志尾巴（被 kill 的会话常常正在疯狂吐 stdout）。
const TAIL_BYTES: u64 = 4 * 1024;
