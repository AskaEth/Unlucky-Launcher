//! `reconcile` 的判据本体：登记、回滚、或（同一版本已经退过一次）停手。
//!
//! 从 `rollback.rs` 拆出（那边贴着 400 行硬线）：`rollback` 根只留公开入口
//! （`arm` / `reconcile` / `confirm`），判据顺序、阈值与三道闸全在这一份里，一字未改。
//! `reconcile_with` 经 `rollback` 的再导出仍是 `pub(crate)`，注入型用例的 `use` 路径不变。

use std::path::Path;

use crate::update::install::ReplacePolicy;
use crate::update::replace_io::ReplaceFs;
use crate::update::rollback_io::{
    clear_attempt, read_attempt, read_guard, roll_back_with, take_notice, write_attempt,
    write_guard, write_notice,
};

use super::types::{Action, Attempt, Notice, NoticeKind, Outcome, RollbackCause, Trial};
use super::TRIAL_DEADLINE_MS;

/// [`super::reconcile`] 的注入版：回滚那两步改名走调用方给的 [`ReplaceFs`]（与 `install::install_with`
/// 同一条形状——注入器只能改「这一次改名成不成功」，改不了判据与顺序）。
///
/// 判据与生产路径完全相同；`rollback_io` 里「第二步失败就把停车位挪回去」那条恢复路径只有靠它
/// 才可能被单测打到（真盘上没法确定性复现）。
#[must_use]
pub(crate) fn reconcile_with(
    fs: &dyn ReplaceFs,
    policy: ReplacePolicy,
    cache: &Path,
    current: &str,
    now_ms: u64,
) -> Outcome {
    // 一次性凭证先取走：不管下面走哪一支，它都只能被说一次。
    let carried = take_notice(cache);
    let Some(mut attempt) = read_attempt(cache) else {
        return done(Action::Nothing, carried, None);
    };

    // 标记不是给「我现在跑的这版」的（已经回滚过、用户手工换回旧版、或换了目标）：
    // 它已经没有任何判定价值，丢掉，一个文件都不搬。
    if attempt.to != current {
        clear_attempt(cache);
        return done(Action::Nothing, carried, None);
    }

    let Some(trial) = attempt.trial else {
        // 新版第一次启动：把窗口起点记下来，**绝不**在这一刻回滚（正在正常启动途中）。
        attempt.trial = Some(Trial {
            started_ms: now_ms,
            starts: 1,
        });
        write_attempt(cache, &attempt).ok();
        return done(Action::TrialRecorded, carried, None);
    };

    if now_ms.saturating_sub(trial.started_ms) < TRIAL_DEADLINE_MS {
        // 窗口内：又启动了一次，但仍然可能是「正常首次启动途中」——不回滚，只记账。
        attempt.trial = Some(Trial {
            starts: trial.starts.saturating_add(1),
            ..trial
        });
        write_attempt(cache, &attempt).ok();
        return done(Action::TrialRecorded, carried, None);
    }

    // 窗口过了还没进主界面。**停手判定放在这里而不是更早**：guard 要说的是「不再**动手回滚**」，
    // 不是「不再观察」——同一份构建重装一次仍然值得给它一个诚实的启动窗口。
    let cause = cause_of(&attempt);
    if read_guard(cache).as_deref() == Some(attempt.to.as_str()) {
        clear_attempt(cache);
        let notice = Notice {
            kind: NoticeKind::GaveUp,
            from: attempt.from.clone(),
            to: attempt.to.clone(),
            cause,
            detail: String::new(),
        };
        write_notice(cache, &notice);
        return done(Action::GaveUp, carried, Some(notice));
    }

    // 窗口过了还没进主界面：这一次启动就把它退回去。
    match roll_back_with(fs, &attempt, policy) {
        Ok(()) => {
            // 命门第一道：回滚之后**必须**清标记，否则下一次启动会拿同一份标记再判一次。
            clear_attempt(cache);
            // 命门第二道：把「这个 to 已经退过一次」钉住，同一版本再来就不再自动回滚。
            write_guard(cache, &attempt.to);
            let notice = Notice {
                kind: NoticeKind::RolledBack,
                from: attempt.from.clone(),
                to: attempt.to.clone(),
                cause,
                detail: String::new(),
            };
            // 命门第三道：留一份一次性凭证（回滚进程若当场死掉，下一次启动仍说得出来）。
            write_notice(cache, &notice);
            done(Action::RolledBack, carried, Some(notice))
        }
        Err(error) => {
            // 搬不动也要清标记：留着它只会让每次启动都重演一次失败。
            clear_attempt(cache);
            let notice = Notice {
                kind: NoticeKind::RollbackFailed,
                from: attempt.from.clone(),
                to: attempt.to.clone(),
                cause,
                detail: error.to_string(),
            };
            write_notice(cache, &notice);
            done(Action::RollbackFailed, carried, Some(notice))
        }
    }
}

/// 结论拼装：本次写的优先，其次才是上一次留下的一次性凭证（两者不会同时有）。
fn done(action: Action, carried: Option<Notice>, written: Option<Notice>) -> Outcome {
    Outcome {
        action,
        notice: written.or(carried),
    }
}

/// 回滚原因：注册过不止一次启动 ⇒ 崩；只启动过一次 ⇒ 挂住/被杀。
const fn cause_of(attempt: &Attempt) -> RollbackCause {
    match attempt.trial {
        Some(trial) if trial.starts >= 2 => RollbackCause::Crash,
        _ => RollbackCause::Timeout,
    }
}
