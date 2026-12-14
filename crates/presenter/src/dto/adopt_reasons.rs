//! K8：导入已有版本失败的**稳定码 → 模板参数**（core 的 `AdoptProblem` / `AdoptError` 已给）。
//!
//! 与 K6b / K7 同一条口径：码本身不在 presenter 重新定义，[`ADOPT_PROBLEM_CODES`] /
//! [`ADOPT_ERROR_CODES`] 直接引用 core 的 `ALL_CODES`——core 拒绝某条码时这里编译失败，
//! 不会漂成两套。
//!
//! 25 条码只带语言中立参数（白名单 `version` / `path` / `dir` / `name` / `count`）。`path` /
//! `dir` / `version` / `name` 是用户数据（用户机器上的路径、别的启动器的版本 id、用户起的
//! 展示名可以是中文）；`count` 是诊断参数。`prose` 是 core 的中文原文，只在码认不出时上屏。
//!
//! M717 追加两条显式 id 导入码（`adopt_import_id_conflict` / `adopt_import_root_not_discovered`），
//! 模板无占位符、`args()` 为空——集合仍从 [`AdoptError::ALL_CODES`] 派生，这里不另抄一份清单。

use unlucky_core::game::adopt::{AdoptError, AdoptProblem};

use crate::dto::Reason;

/// 候选不合格的问题码（12 条变体码 + M711 的缺参码）。
pub const ADOPT_PROBLEM_CODES: &[&str] = AdoptProblem::ALL_CODES;

/// 整次调用失败的 14 条码（13 条变体码 + M711 缺参码）。
pub const ADOPT_ERROR_CODES: &[&str] = AdoptError::ALL_CODES;

/// [`AdoptProblem`] → [`Reason`]（`effective_code()` / `Display` / `args()` 原样透传）。
///
/// `effective_code()` 在用户数据清洗后为空时把码换成 `adopt.problem.path_missing`——那条模板
/// 不含占位符，于是不会把 `{path}` 漏上屏。
#[must_use]
pub fn problem_reason(problem: &AdoptProblem) -> Reason {
    Reason::keyed(
        problem.effective_code(),
        problem.to_string(),
        pairs(problem.args()),
    )
}

/// [`AdoptError`] → [`Reason`]（`effective_code()` / `Display` / `args()` 原样透传）。
#[must_use]
pub fn error_reason(error: &AdoptError) -> Reason {
    Reason::keyed(
        error.effective_code(),
        error.to_string(),
        pairs(error.args()),
    )
}

/// core 的 `(&'static str, String)` 参数 → [`Reason`] 的 `(String, String)`。
fn pairs(args: Vec<(&'static str, String)>) -> Vec<(String, String)> {
    args.into_iter()
        .map(|(name, value)| (name.to_string(), value))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn the_code_lists_are_unique_and_cover_core() {
        let mut all: Vec<&str> = ADOPT_PROBLEM_CODES
            .iter()
            .chain(ADOPT_ERROR_CODES)
            .copied()
            .collect();
        let total = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), total, "码表之间有重复项");
        assert_eq!(
            ADOPT_PROBLEM_CODES.len(),
            13,
            "AdoptProblem 十二变体 + 缺参码"
        );
        assert_eq!(ADOPT_ERROR_CODES.len(), 14, "AdoptError 十三变体 + 缺参码");
    }

    #[test]
    fn a_problem_keeps_its_user_data_path_argument() {
        let problem = AdoptProblem::ManifestMissing {
            version_id: "樱落怡然客户端".to_owned(),
            path: PathBuf::from("D:/游戏/versions/樱落怡然客户端/樱落怡然客户端.json"),
        };
        let reason = problem_reason(&problem);
        assert_eq!(reason.code.as_deref(), Some("manifest_missing"));
        assert_eq!(reason.prose, problem.to_string());
        assert!(
            reason
                .args
                .iter()
                .any(|(name, value)| name == "path" && value.contains("游戏")),
            "用户路径必须原样透传：{:?}",
            reason.args
        );
    }
}
