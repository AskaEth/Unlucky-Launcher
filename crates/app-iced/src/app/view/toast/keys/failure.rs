//! `Reason` → 上屏文字的**唯一**入口，以及「缺 reason 时回退 detail + diag」的那条判据。
//!
//! 从 `keys.rs` 拆出（M691：那边正好 400 行，`FailureDomain::Content` 一行都塞不进）。
//! **纯搬移 + 一个新域**：`render_reason` / `failure_detail` / 既有三个域的行为逐字未变，
//! 只新增 [`FailureDomain::Content`]（内容页检索 / 详情失败）。

use unlucky_i18n::Catalog;
use unlucky_presenter::dto::Reason;

/// `Reason` → 上屏文字的**唯一**入口（Toast 覆盖层与页面内红字共用）。
///
/// M679：`ModFailureView` / `SavesFailureView` 里的失败也是同一段 `Reason`，页内红字必须画成
/// 与 Toast **逐字相同**的那一句。所以「码 → 目录 `Key`」只走本模块这一条接线路：普通码查
/// [`super::TABLE`] 与各域子表；唯一的例外是 `launch.watchdog`，由 `key_of` 按 `args.reason`
/// 在三条 Key 间选（startup / shutdown / 通用回退）。**页面不许复制码表、也不许自己拼 prose**
/// （`pages/instances/{mods,saves}` 只准调本函数）。
///
/// 画法契约与 `dto::reason` 一致：码在表里 ⇒ 目录现求；认不出 ⇒ 画 `prose`；`prose` 也空 ⇒
/// 画码本身（能 grep 的稳定串，不是空白）。
pub(crate) fn render_reason(catalog: Catalog, reason: &Reason) -> String {
    let Some(code) = reason.code.as_deref() else {
        return if reason.prose.is_empty() {
            String::new()
        } else {
            reason.prose.clone()
        };
    };
    let Some(key) = super::launch_failure::key_of(code, &reason.args) else {
        // 新码还没接线 / core 加了第 N+1 条码：退回画原文，同时把码写进日志——否则「界面上
        // 为什么还是中文」只能猜。空白比原文更糟，所以这里绝不吞成空串。
        eprintln!("[i18n] unknown failure code: {code}; falling back to prose");
        return if reason.prose.is_empty() {
            code.to_string()
        } else {
            reason.prose.clone()
        };
    };
    let args: Vec<(&str, &str)> = reason
        .args
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    catalog.render(key, &args)
}

/// 失败视图的域（只用于 [`failure_detail`] 的 diag 前缀，**不是界面文案**）。
///
/// 为什么是枚举而不是字符串：页面源码有一条「不许写死英文字面量」的守卫
/// （`pages/instances/tests/i18n.rs`），诊断标签不该为了那一行去开白名单。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FailureDomain {
    /// MODS 区。
    Mods,
    /// SAVES 区。
    Saves,
    /// 实例页启动失败状态行 / 启动失败 Toast（M681）。
    Launch,
    /// 内容页检索 / 详情失败（M691）。
    Content,
    /// 整合包导入的告警 / 致命失败（M692）。
    Import,
}

impl FailureDomain {
    fn tag(self) -> &'static str {
        match self {
            Self::Mods => "mods",
            Self::Saves => "saves",
            Self::Launch => "launch",
            Self::Content => "content",
            Self::Import => "pack.import",
        }
    }
}

/// 失败括号里那句「为什么」：**优先读 `reason`**（页内红字与 Toast 共用 [`render_reason`]）。
///
/// M679 起 MODS / SAVES 页内红字用它；M681 起实例页的启动失败状态行与启动失败 Toast 也用它；
/// M691 起内容页的检索 / 详情失败同样走这里。`detail` 不再上屏。老快照 / 还没接线的路径
/// `reason` 是 `None`，退回 `detail` 并留一行 diag——不静默空白，也不悄悄把两种来源混着画。
pub(crate) fn failure_detail(
    reason: Option<&Reason>,
    detail: &str,
    domain: FailureDomain,
    catalog: Catalog,
) -> Option<String> {
    if let Some(reason) = reason {
        let rendered = render_reason(catalog, reason);
        return (!rendered.is_empty()).then_some(rendered);
    }
    if detail.is_empty() {
        return None;
    }
    eprintln!(
        "[{}] failure has no reason; falling back to detail: {detail}",
        domain.tag()
    );
    Some(detail.to_string())
}
