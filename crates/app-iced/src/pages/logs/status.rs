//! 页头与选择器共用的**结局模板**（`实例 · 时间 · 结局`），外加可复制摘要的版本头。
//!
//! M608 从 `model.rs` 纯搬出（那边贴着 400 行硬线）。对外路径不变：`model::status_line` /
//! `model::SUMMARY_HEADER` 仍由 `model.rs` 重导出。

use unlucky_i18n::{Catalog, Key, Lang};

use super::model::Outcome;

/// 摘要行的版本头（改了格式就换代，别让旧 issue 里的摘要含义漂移）。
pub const SUMMARY_HEADER: &str = "ULL-LOGS v1";

/// 页头副标题：`{instance} · {when} · {outcome}`。
///
/// 结局文案走 [`Key::LaunchOutcomeNormal`] / [`Key::LaunchOutcomeCrash`] /
/// [`Key::LaunchOutcomeSilent`]（M608 起多一档 [`Key::LaunchOutcomeStopped`]，M671 起再多
/// [`Key::LaunchOutcomeExternallyTerminated`]）—— 就是
/// `unlucky_i18n::bridge` 文档里写了很久的那条「`LogOutcome` 三态 → 三 key 结构化出口」，
/// M95 r2 之前它们在 UI 侧**零调用点**（视觉复审 P2-2）。「已停止」不是第四个 `LogOutcome`，
/// 而是三值之外的一位（presenter 的 `LogSession::stopped`），所以它排在三 key 之后单独判。
///
/// 没有实例名或结局时返回 `None`（不知道是哪一场就别编），页头退回静态副标题。
#[must_use]
pub fn status_line(
    instance: Option<&str>,
    when: Option<&str>,
    outcome: Option<Outcome>,
    lang: Lang,
) -> Option<String> {
    let instance = instance?;
    let outcome = outcome?;
    let catalog = Catalog::of(lang);

    let outcome_key = match outcome {
        Outcome::Ok => Key::LaunchOutcomeNormal,
        Outcome::Crashed => Key::LaunchOutcomeCrash,
        Outcome::SilentFail => Key::LaunchOutcomeSilent,
        // M608：用户自己停的那一场说「已停止」，**不许**说「游戏崩溃」（与磁贴同一句）。
        Outcome::Stopped => Key::LaunchOutcomeStopped,
        // M671：被外部程序结束的那一场同理——「被外部结束」，不是「游戏崩溃」。
        Outcome::Terminated => Key::LaunchOutcomeExternallyTerminated,
    };

    Some(catalog.render(
        Key::LogsStatus,
        &[
            ("instance", instance),
            ("when", when.unwrap_or("—")),
            ("outcome", catalog.text(outcome_key)),
        ],
    ))
}
