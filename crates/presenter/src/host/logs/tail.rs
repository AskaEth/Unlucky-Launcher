//! 实时尾随器（从 `host/logs.rs` 搬出：那边加了 M462 的整份重读之后贴到 400 行）。
//!
//! M672：尾随器是**逐会话游标**（`BTreeMap<SessionId, Cursor>`），不是「同一时刻只跟一场」。
//! 每场一个 `{ path, offset }`，只读文件**新增的字节**，解析出完整的 JSON 行——半行留到下一拍，
//! 免得把一次写盘切成两截的 JSON 当成脏行丢掉。磁盘上的事件流是唯一真相：这里的偏移只是
//! 「已经送进正文到哪」，不是缓存。**不持持久文件句柄**：每拍 `open` 后即 drop（写侧
//! `SessionWriter` 的 append 句柄不受影响，读侧也不与归档/改名互斥）。
//!
//! ## 多路与页面（M672 产品裁决）
//!
//! 尾随是**能力层**：所有在跑会话各有一个游标，`poll_all` 每拍把每场的新行都交出去；页面
//! 一次只画一场（不做分栏，单页切换）。因此三条产品规则由上层实现，这里只提供能力：
//!
//! | 规则 | 落点 |
//! |---|---|
//! | 用户在看历史时新场不抢页；看实时时新场首批次可以接手 | `state/live.rs::append_live_lines` |
//! | 当前场收尾而另一场仍在跑：仅实时视图登记交接，由 app 派发 `OpenLogSession` | `state/log_view_handoff.rs::finish_log_session` + `take_log_handoff` |
//! | 「回到实时」多场可选时回最近启动的仍在跑场 | `state/log_view.rs::live_return` |
//!
//! ## 三种读法
//!
//! | 方法 | 读哪一段 | 谁用 |
//! |---|---|---|
//! | [`Tail::poll_all`] / [`Tail::poll_one`] | 各自 `offset` 之后的新增字节 | `host/logs/live_tail.rs::poll_tail` 与收尾前 drain |
//! | [`Tail::reread`] | 指定会话的**整份**（读后把偏移推到同一处） | `host/logs_load::open_session` |
//!
//! ## 失败面
//!
//! - **文件暂时不存在**：连续 [`MISSING_POLLS`] 拍打不开就丢游标（不许静默重试到永远）。
//! - **截断 / 重建**（`len < offset`）：把偏移重置为 0 重读，不许卡在旧偏移上什么也不读。
//! - **attach 幂等**：已存在则 no-op，保留 offset——「切回某场」不能把已读进度倒回去。
//! - **收尾早于启动**：`detach` / `poll_one` 对不存在的会话都是空操作。

use std::collections::BTreeMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use serde_json::Value;

use crate::dto::{LogLine, SessionId};

use super::line_of;

/// 文件连续打不开几拍后丢掉游标（约 3 × 600 ms）。
pub(super) const MISSING_POLLS: u8 = 3;

/// 一场会话的游标：路径 + 已送进正文的字节数 + 连续打不开的拍数。
#[derive(Debug, Clone)]
struct Cursor {
    path: PathBuf,
    offset: u64,
    missing: u8,
}

impl Cursor {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            offset: 0,
            missing: 0,
        }
    }
}

/// 一次读盘的结果（把「没新增」与「打不开」分开，后者要计数丢游标）。
enum Poll {
    Lines(Vec<LogLine>),
    NoNew,
    Missing,
}

/// 逐会话的实时尾随器。
#[derive(Debug, Default)]
pub struct Tail {
    cursors: BTreeMap<SessionId, Cursor>,
}

impl Tail {
    /// 开始尾随一个会话；**已存在则 no-op**（保留 offset，切回时不倒退）。
    pub fn attach(&mut self, session: &str, path: PathBuf) {
        self.cursors
            .entry(session.to_string())
            .or_insert_with(|| Cursor::new(path));
    }

    /// 停止尾随一个会话（不存在时是空操作）。
    pub fn detach(&mut self, session: &str) {
        self.cursors.remove(session);
    }

    /// 这个会话当前有没有游标。
    #[must_use]
    pub fn contains(&self, session: &str) -> bool {
        self.cursors.contains_key(session)
    }

    /// 单测用：这一场已送进正文的字节数（`None` = 没有游标）。
    #[cfg(test)]
    pub(crate) fn offset_of(&self, session: &str) -> Option<u64> {
        self.cursors.get(session).map(|cursor| cursor.offset)
    }

    /// 所有会话的新行（按会话 id 升序；没有新内容的会话不出现）。
    pub fn poll_all(&mut self) -> Vec<(SessionId, Vec<LogLine>)> {
        let sessions: Vec<SessionId> = self.cursors.keys().cloned().collect();
        sessions
            .into_iter()
            .filter_map(|session| self.poll_one(&session))
            .collect()
    }

    /// 某一会话的新行（返回 `(会话 id, 新行)`；没有新内容 / 没有游标返回 `None`）。
    pub fn poll_one(&mut self, session: &str) -> Option<(SessionId, Vec<LogLine>)> {
        let cursor = self.cursors.get_mut(session)?;
        match read_new(cursor) {
            Poll::Lines(lines) => Some((session.to_string(), lines)),
            Poll::NoNew => None,
            Poll::Missing => {
                cursor.missing = cursor.missing.saturating_add(1);
                let give_up = cursor.missing >= MISSING_POLLS;
                if give_up {
                    self.cursors.remove(session);
                }
                None
            }
        }
    }

    /// 从文件头整份重读指定会话（M462：「回到实时那一场」时正文要换成这一场**已有的行**）。
    ///
    /// 与 [`Self::poll_one`] 的两点差别都是要的：
    ///
    /// 1. 从 0 读到底（`offset` 不参与），随后把偏移推到「最后一个完整行」的边界上——下一拍
    ///    `poll_one` 只拿新增字节，不会把刚读过的行再追加一遍（否则正文里每行出现两次）。
    /// 2. **不靠偏移**，所以重复调用返回同一份内容：连点两下「回到实时」时第二下的整份重读
    ///    不会把正文清空（M462 判据③「重复点击不堆叠状态」）。
    ///
    /// 文件还不存在 / 一行都没写完 ⇒ `None`（调用方据此送一份空正文，下一拍尾随补上来）。
    pub fn reread(&mut self, session: &str) -> Option<Vec<LogLine>> {
        let cursor = self.cursors.get_mut(session)?;
        let text = std::fs::read_to_string(&cursor.path).ok()?;
        cursor.missing = 0;
        let complete = text.rfind('\n').map_or("", |last| &text[..=last]);
        cursor.offset = u64::try_from(complete.len()).unwrap_or(u64::MAX);
        Some(lines_of(complete))
    }
}

/// 读一个游标的新增完整行；截断时把偏移重置为 0。
fn read_new(cursor: &mut Cursor) -> Poll {
    let Ok(file) = std::fs::File::open(&cursor.path) else {
        return Poll::Missing;
    };
    cursor.missing = 0;
    let Ok(len) = file.metadata().map(|meta| meta.len()) else {
        return Poll::Missing;
    };
    // 文件被截断 / 重建：旧的 offset 已经没有意义，从头读而不是永远返回「没有新增」。
    if len < cursor.offset {
        cursor.offset = 0;
    }
    if len <= cursor.offset {
        return Poll::NoNew;
    }
    let mut file = file;
    if file.seek(SeekFrom::Start(cursor.offset)).is_err() {
        return Poll::Missing;
    }
    let mut buffer = String::new();
    if file.read_to_string(&mut buffer).is_err() {
        return Poll::Missing;
    }
    // 只吃到最后一个换行：半行留到下一拍（避免把 JSON 截断解析成脏行）。
    let Some(last_newline) = buffer.rfind('\n') else {
        return Poll::NoNew;
    };
    let complete = &buffer[..=last_newline];
    cursor.offset = cursor
        .offset
        .saturating_add(u64::try_from(complete.len()).unwrap_or(u64::MAX));
    Poll::Lines(lines_of(complete))
}

/// 一段 JSONL 文本 → 日志行（空行、截断的半行、解析不了的行一律跳过）。
///
/// 实时尾随的两种读法（[`Tail::poll_one`] 的增量与 [`Tail::reread`] 的整份）共用这一处，免得
/// 「增量读」与「整份读」对同一份字节给出两种结果。
fn lines_of(text: &str) -> Vec<LogLine> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|event| line_of(&event))
        .collect()
}
