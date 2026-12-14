//! 依赖计划的**句子码段**：两档失败清单 / 收口摘要 → 逐句 [`Reason`]，外加一段日志用的
//! **语言中立**诊断串。
//!
//! 从 `plan.rs` 拆出（M683：这四个函数要产多行码段，父文件会越 400 行硬线；拆法与 `labels` /
//! `remembered` 同一条）。
//!
//! ## 为什么 `detail` 不再拼中文
//!
//! M683 把 22 句安装摘要搬进 i18n 目录（`dto::content_reasons` 的对照表）。presenter 这一侧只留
//! **码 + 参数**：`reasons` 给界面逐句 `render_reason`，`detail` 给日志 / 老事件回退——它不是
//! 第二份译文，而是 `code arg=value …` 的机器串（语言中立、能 grep）。这样：
//!
//! - 中文只有一份（目录里的模板），不会与 presenter 的拼法漂；
//! - CJK 源码基线只减不增（搬走的字面量不再出现在 `crates/presenter/src`）；
//! - 老事件（没有 `reason`）回退画 `detail` 时至少是稳定码，不是空白。
//!
//! 只有**没有码**的本地失败（取消 / 找不到实例等）仍由调用方给中文 `detail`——那条路不在本
//! 文件，也没有对应的目录条目。

use unlucky_core::addon::online::{DependencyFailure, DependencyPlan, FailureKind, PlannedNode};

use crate::dto::{
    content_install_reason, ContentFailureKind, Reason, CONTENT_INSTALL_ALREADY_INSTALLED_CODE,
    CONTENT_INSTALL_DEPENDENCY_LINE_CODE, CONTENT_INSTALL_DESCRIBE_CODE,
    CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE, CONTENT_INSTALL_FILE_CODE,
    CONTENT_INSTALL_INCOMPATIBLE_CODE, CONTENT_INSTALL_INSTALLED_CODE,
    CONTENT_INSTALL_INSTALLED_WITH_DEPS_CODE, CONTENT_INSTALL_NOTHING_CODE,
    CONTENT_INSTALL_RETRY_ONLY_CODE, CONTENT_INSTALL_SKIPPED_CODE,
    CONTENT_INSTALL_SKIPPED_PRESENT_CODE, CONTENT_INSTALL_TRUNCATED_CODE,
    CONTENT_INSTALL_UNREACHABLE_CODE, CONTENT_INSTALL_UNRESOLVED_ITEM_CODE,
    CONTENT_INSTALL_UNRESOLVED_NOTE_CODE, CONTENT_INSTALL_VERSION_MISSING_CODE,
};

/// 一段话的两份产物：`detail`（日志 / 回退的机器串）与 `reasons`（界面逐句画）。
pub(in crate::host::addon) struct InstallLines {
    /// `code arg=value …` 逐行拼起来（语言中立；不是界面文案）。
    pub(in crate::host::addon) detail: String,
    /// 同一段话逐句的稳定码段。
    pub(in crate::host::addon) reasons: Vec<Reason>,
}

/// 一组码段 → [`InstallLines`]（`detail` 由码段机械导出，不另拼句子）。
fn lines(reasons: Vec<Reason>) -> InstallLines {
    InstallLines {
        detail: reasons
            .iter()
            .map(debug_line)
            .collect::<Vec<_>>()
            .join("\n"),
        reasons,
    }
}

/// 一条码段的日志形状（`content.install.incompatible count=1`）。
///
/// 参数值可能含中文（core 的 `{message}` / 用户路径），那是**运行时数据**，不是本文件的字面量。
fn debug_line(reason: &Reason) -> String {
    let code = reason.code.as_deref().unwrap_or("<no-code>");
    if reason.args.is_empty() {
        code.to_string()
    } else {
        let args = reason
            .args
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join(" ");
        format!("{code} {args}")
    }
}

/// 失败清单（两档各起一段，各自的条数分开数）。
pub(super) fn report(plan: &DependencyPlan, installed: usize) -> InstallLines {
    let mut reasons: Vec<Reason> = Vec::new();
    let incompatible: Vec<Reason> = plan
        .failures_of(FailureKind::Incompatible)
        .map(describe)
        .collect();
    let unreachable: Vec<Reason> = plan
        .failures_of(FailureKind::Unreachable)
        .map(describe)
        .collect();
    if !incompatible.is_empty() {
        let count = incompatible.len().to_string();
        reasons.push(content_install_reason(
            CONTENT_INSTALL_INCOMPATIBLE_CODE,
            vec![("count", count)],
        ));
        reasons.extend(incompatible);
    }
    if !unreachable.is_empty() {
        let count = unreachable.len().to_string();
        reasons.push(content_install_reason(
            CONTENT_INSTALL_UNREACHABLE_CODE,
            vec![("count", count)],
        ));
        reasons.extend(unreachable);
    }
    if installed > 0 {
        reasons.push(content_install_reason(
            CONTENT_INSTALL_ALREADY_INSTALLED_CODE,
            vec![("count", installed.to_string())],
        ));
    }
    if !plan.skipped.is_empty() {
        let count = plan.skipped.len().to_string();
        reasons.push(content_install_reason(
            CONTENT_INSTALL_SKIPPED_PRESENT_CODE,
            vec![("count", count)],
        ));
    }
    reasons.extend(unresolved_notes(plan));
    if !plan.truncated.is_empty() {
        reasons.push(content_install_reason(
            CONTENT_INSTALL_TRUNCATED_CODE,
            vec![("items", plan.truncated.join(", "))],
        ));
    }
    // 可重试名单：只列失败项（重试时也只重解这些，不重下已装好的）
    let retry = plan.retry_request().roots;
    if !retry.is_empty() {
        reasons.push(content_install_reason(
            CONTENT_INSTALL_RETRY_ONLY_CODE,
            vec![
                ("count", retry.len().to_string()),
                ("items", retry.join(", ")),
            ],
        ));
    }
    lines(reasons)
}

/// 单条失败 → 码段。
fn describe(failure: &DependencyFailure) -> Reason {
    if failure.required_by.is_empty() {
        content_install_reason(
            CONTENT_INSTALL_DESCRIBE_CODE,
            vec![
                ("project", failure.requested_as.clone()),
                ("message", failure.message.clone()),
            ],
        )
    } else {
        content_install_reason(
            CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE,
            vec![
                ("project", failure.requested_as.clone()),
                ("message", failure.message.clone()),
                ("required_by", failure.required_by.join(", ")),
            ],
        )
    }
}

/// 「有 required 但没有项目 id」那一档的码段（总数 + 逐条；空计划 ⇒ 空）。
fn unresolved_notes(plan: &DependencyPlan) -> Vec<Reason> {
    if plan.unresolved_required.is_empty() {
        return Vec::new();
    }
    let mut reasons = vec![content_install_reason(
        CONTENT_INSTALL_UNRESOLVED_NOTE_CODE,
        vec![("count", plan.unresolved_required.len().to_string())],
    )];
    for item in &plan.unresolved_required {
        match item.version_id.clone().or_else(|| item.file_name.clone()) {
            Some(what) => reasons.push(content_install_reason(
                CONTENT_INSTALL_UNRESOLVED_ITEM_CODE,
                vec![("what", what), ("parent", item.parent.clone())],
            )),
            None => reasons.push(content_install_reason(
                CONTENT_INSTALL_VERSION_MISSING_CODE,
                vec![("parent", item.parent.clone())],
            )),
        }
    }
    reasons
}

/// 全部装成之后的落盘描述（含跳过与前置的条数、「为什么装」的父项目）。
///
/// `installed` 是**真落盘**的那些（下载失败的不在里面），所以条数与文件名都从它来，
/// 不从 `plan.nodes` 来——否则「装成了 N 个」会把下载失败的也数进去。
pub(in crate::host::addon) fn summary(
    plan: &DependencyPlan,
    installed: &[PlannedNode],
) -> InstallLines {
    if installed.is_empty() && plan.skipped.is_empty() && plan.unresolved_required.is_empty() {
        return lines(vec![content_install_reason(
            CONTENT_INSTALL_NOTHING_CODE,
            Vec::new(),
        )]);
    }
    let mut reasons: Vec<Reason> = Vec::new();
    if !installed.is_empty() {
        let dependencies = installed.iter().filter(|node| !node.is_root()).count();
        let count = installed.len().to_string();
        if dependencies == 0 {
            reasons.push(content_install_reason(
                CONTENT_INSTALL_INSTALLED_CODE,
                vec![("count", count)],
            ));
        } else {
            reasons.push(content_install_reason(
                CONTENT_INSTALL_INSTALLED_WITH_DEPS_CODE,
                vec![("count", count), ("dependencies", dependencies.to_string())],
            ));
        }
        // 落盘的每个文件各一句（M683 r1：根文件名也要出现，按安装顺序）：
        // 根 ⇒ `装了 {file}`；前置 ⇒ `{file}（前置，被 … 要求）`。
        for node in installed {
            if node.is_root() {
                reasons.push(content_install_reason(
                    CONTENT_INSTALL_FILE_CODE,
                    vec![("file", node.file.filename.clone())],
                ));
            } else {
                reasons.push(content_install_reason(
                    CONTENT_INSTALL_DEPENDENCY_LINE_CODE,
                    vec![
                        ("file", node.file.filename.clone()),
                        ("required_by", node.required_by.join(", ")),
                    ],
                ));
            }
        }
    }
    if !plan.skipped.is_empty() {
        reasons.push(content_install_reason(
            CONTENT_INSTALL_SKIPPED_CODE,
            vec![
                ("count", plan.skipped.len().to_string()),
                (
                    "names",
                    plan.skipped
                        .iter()
                        .map(|node| node.file_name.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                ),
            ],
        ));
    }
    reasons.extend(unresolved_notes(plan));
    if !plan.truncated.is_empty() {
        reasons.push(content_install_reason(
            CONTENT_INSTALL_TRUNCATED_CODE,
            vec![("items", plan.truncated.join(", "))],
        ));
    }
    lines(reasons)
}

/// Toast 要画的那**一句**：按大类从多行里挑主句（认不出就退回第一句）。
///
/// 整体大类是「用户接下来该做什么」：不兼容 ⇒ 换版本/加载器；其它（离线 / 查无此项 / 站点错）
/// ⇒ 先看网络 / 项目是否存在。所以主句与 `overall_kind` 同一套判据，不再另写一张表。
pub(super) fn primary_reason(kind: ContentFailureKind, reasons: &[Reason]) -> Option<Reason> {
    let wanted = if kind.is_incompatible() {
        CONTENT_INSTALL_INCOMPATIBLE_CODE
    } else {
        CONTENT_INSTALL_UNREACHABLE_CODE
    };
    reasons
        .iter()
        .find(|reason| reason.code.as_deref() == Some(wanted))
        .or_else(|| reasons.first())
        .cloned()
}
