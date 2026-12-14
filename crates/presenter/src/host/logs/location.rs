//! 会话日志的**落点**：新家 `logs/`、旧家 `data/agent/sessions/`，以及两者合并的读法（M188）。
//!
//! ## 为什么要搬
//!
//! 旧落点是 `<.ULL>/data/agent/sessions/game/`：目录名里的 `agent` 是历史遗留（它从来只装**游戏**
//! 会话，与 AI 无关），而 `data/` 分区是「可重建但优先保留」的状态数据。用户投诉原话是「我们的
//! 启动日志放在哪？…他找半天没找到崩溃日志」——把日志放在 `data/agent/…` 底下，找不着是必然的。
//!
//! 新落点 `<.ULL>/logs/game/`：与启动器自己的 `launcher.log` 同一个分区、同一个顶层目录，
//! 「打开日志文件夹」一次就能看见两者。
//!
//! ## 旧数据怎么办：**不搬**
//!
//! 搬动用户已有数据是不可逆动作（中途失败留半份会话、崩溃弹窗的会话关联会断），收益只是目录好看。
//! 所以旧目录**原样留着、继续被读**：本模块的 [`entries`] 是两个根的合并视图，同 id 以新根为准。
//! 「我们没动你的数据」这件事写进 [`note_location`] 的记录里，事后可查。

use std::path::{Path, PathBuf};

use unlucky_core::launch::session_index::{self, SessionIndexEntry};
use unlucky_core::platform::layout::GAME_LOG_DIR;

use crate::dto::{LogOutcome, LogSession, SessionId};

use super::{session_of, HostEnv};

/// 会话日志落点记录的文件名（`<logs>/session-log-location.json`，见 [`note_location`]）。
pub const SESSION_LOCATION_FILE: &str = "session-log-location.json";

/// 会话根（**新会话写在这里**：`logs/`；`launch::LauncherConfig` 在其下建 `game/`）。
pub fn root(env: &HostEnv) -> PathBuf {
    env.sessions_root()
}

/// 会话日志的**旧家**（`data/agent/sessions/`）：M188 起只读兼容。
///
/// 目录不存在时给 `None`——「兼容」不等于「凭空造一个旧目录出来」。
pub fn legacy_root(env: &HostEnv) -> Option<PathBuf> {
    let dir = env.legacy_sessions_root();
    dir.is_dir().then_some(dir)
}

/// 读会话要看的根，**新根在前**（同 id 撞车时新根赢）。
pub(super) fn roots(env: &HostEnv) -> Vec<PathBuf> {
    let mut roots = vec![root(env)];
    roots.extend(legacy_root(env));
    roots
}

/// 全部索引条目（两个根合并；同 id 以**先出现的**为准，即 `logs/` 那条）。
///
/// 为什么两个根都读：用户已有的会话在 `data/agent/sessions/` 下，M188 只改「新会话写到哪」，
/// 不改「旧会话还能不能看」——否则崩溃弹窗里的会话关联会突然断掉。
pub fn entries(env: &HostEnv) -> Vec<SessionIndexEntry> {
    let mut merged: Vec<SessionIndexEntry> = Vec::new();
    for dir in roots(env) {
        let index = session_index::index_path(&dir);
        for entry in session_index::read_all(&index).unwrap_or_default() {
            if merged
                .iter()
                .any(|item| item.session_id == entry.session_id)
            {
                continue;
            }
            merged.push(entry);
        }
    }
    merged.sort_by(|left, right| right.started_at.cmp(&left.started_at));
    merged
}

/// 会话列表（新→旧；`logs/` 与旧家合并）。
///
/// M608 / M671：「用户停止 / 外部结束」在**这一次建列表**时一次算好（`stopped::ending_of`，只对索引说是 `killed` 的
/// 那几场读一次事件流尾行），一次写进 [`LogSession::stopped`] 与
/// [`LogSession::terminated_externally`]。展示层（磁贴 / 日志页）不再读盘、也不再自己判——
/// 这正是 M587 那条「打开日志卡 UI」的纪律：判据落在扫描这一步，渲染只读结果。
///
/// 同一场永远不会被算第二次漂移：会话收尾后索引与事件流都不再变。
pub fn sessions(env: &HostEnv) -> Vec<LogSession> {
    entries(env)
        .iter()
        .map(|entry| {
            let (stopped, terminated_externally) = super::stopped::ending_of(env, entry);
            LogSession {
                stopped,
                terminated_externally,
                ..session_of(entry)
            }
        })
        .collect()
}

/// 会话列表 + **运行中的会话行**（M672）：运行中那些不在索引里，按启动表补在最前面。
///
/// `running` 是 `(会话 id, 实例显示名)`，按**启动顺序从旧到新**给；这里倒过来放（选择器
/// 新→旧），再把索引里的已收尾会话接在后面。运行中行的 `running = true`，`when` / 结局由
/// 展示层按「运行中」这一档处理（`logs_page` 不拿空时间/占位结局去拼 `实例 · 时间 · 结局`）。
///
/// **`running` 只在 host 这一处翻转**：`LaunchStarted` 之后它在 `launches` 里 ⇒ 行是 true；
/// `LaunchEnd` drain 之后它已被移除 ⇒ 下一次 `sessions_with_running` 只从索引取到它（false）。
pub fn sessions_with_running(env: &HostEnv, running: &[(SessionId, String)]) -> Vec<LogSession> {
    let mut rows: Vec<LogSession> = running
        .iter()
        .rev()
        .map(|(id, instance)| LogSession {
            id: id.clone(),
            instance: instance.clone(),
            when: String::new(),
            outcome: LogOutcome::Ok,
            stopped: false,
            terminated_externally: false,
            running: true,
            duration_secs: 0,
        })
        .collect();
    // 收尾与索引落盘之间的窄窗口：同一场可能同时出现在两边；运行中行优先（`with_running`
    // 同一条去重口径），别让选择器出现两条同 id。
    let live: Vec<&str> = running.iter().map(|(id, _)| id.as_str()).collect();
    rows.extend(
        sessions(env)
            .into_iter()
            .filter(|row| !live.contains(&row.id.as_str())),
    );
    rows
}

/// 会话日志「换了个家」的记录：迁了什么、什么时候、旧路径还在不在。
///
/// ```json
/// {"v":1,"at":"…","sessions_root":"<home>/logs","legacy_root":"<home>/data/agent/sessions",
///  "legacy_present":true,"legacy_files":3,"moved":0,"policy":"read-only-compat"}
/// ```
///
/// best-effort：写不进去就算了（日志目录不可写时不该让启动器起不来）。
///
/// 每次启动都重算这份记录，但**只有内容（除 `at` 外）变了才落盘**：两个根与旧文件计数
/// 都没变时，反复写同一份文件没有消费者，`at` 也不是「最近一次启动」的判据。
pub fn note_location(env: &HostEnv) -> Option<PathBuf> {
    let legacy = env.legacy_sessions_root();
    let legacy_present = legacy.is_dir();
    let legacy_files = std::fs::read_dir(legacy.join(GAME_LOG_DIR))
        .map(|items| items.filter_map(Result::ok).count())
        .unwrap_or(0);
    let body = serde_json::json!({
        "v": 1,
        "at": unlucky_core::launch::time::format_rfc3339_millis(unlucky_core::launch::time::now()),
        "sessions_root": root(env).display().to_string(),
        "legacy_root": legacy.display().to_string(),
        "legacy_present": legacy_present,
        "legacy_files": legacy_files,
        "moved": 0,
        "policy": "read-only-compat",
    });
    let path = env.logs_dir().join(SESSION_LOCATION_FILE);
    if receipt_is_current(&path, &body) {
        return Some(path);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok()?;
    }
    std::fs::write(&path, serde_json::to_vec_pretty(&body).ok()?).ok()?;
    Some(path)
}

/// 盘上那份记录是否已经描述了本次的落点（`at` 是时间戳，不参与比较）。
fn receipt_is_current(path: &Path, body: &serde_json::Value) -> bool {
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let Ok(mut previous) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return false;
    };
    let mut next = body.clone();
    for value in [&mut previous, &mut next] {
        if let Some(object) = value.as_object_mut() {
            object.remove("at");
        }
    }
    previous == next
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("ull-location-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("建临时数据根");
        root
    }

    /// 内容（除 `at` 外）没变时不重写：`at` 时间戳也保持上一次的值。
    ///
    /// 抓得住：删掉 [`receipt_is_current`] 的判断（每次都写）⇒ 第二次的 `at` 变了，本用例红。
    /// 抓不住：谁在读 `at`（产品代码 grep 无读者；外部支持流程不在单测可见范围）。
    #[test]
    fn an_unchanged_receipt_is_not_rewritten() {
        let root = temp_root("dedupe");
        let env = HostEnv::at_root(&root);
        let path = note_location(&env).expect("第一次写得出来");
        let first = std::fs::read(&path).expect("读第一份");

        std::thread::sleep(std::time::Duration::from_millis(5));
        let again = note_location(&env).expect("第二次也应返回路径");
        let second = std::fs::read(&again).expect("读第二份");

        assert_eq!(path, again);
        assert_eq!(first, second, "内容没变时不该重写（包括 at 时间戳）");
        std::fs::remove_dir_all(&root).ok();
    }

    /// 旧根里的文件数变了 ⇒ 记录必须更新（去重不能把真实变化也吞掉）。
    ///
    /// 抓得住：把 [`receipt_is_current`] 改成「文件存在就当相等」⇒ 本用例红在 `legacy_files == 1`。
    /// 抓不住：旧根里文件增删之外的字段变化（本用例只覆盖计数这一维）。
    #[test]
    fn a_changed_legacy_count_is_rewritten() {
        let root = temp_root("changed");
        let env = HostEnv::at_root(&root);
        let path = note_location(&env).expect("第一次写得出来");

        let legacy_game = env.legacy_sessions_root().join(GAME_LOG_DIR);
        std::fs::create_dir_all(&legacy_game).expect("建旧家目录");
        std::fs::write(legacy_game.join("a.jsonl"), "{}\n").expect("写旧文件");

        note_location(&env).expect("第二次写得出来");
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).expect("读记录")).expect("记录是 JSON");
        assert_eq!(value["legacy_present"], true);
        assert_eq!(value["legacy_files"], 1);
        std::fs::remove_dir_all(&root).ok();
    }
}
