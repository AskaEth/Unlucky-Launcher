//! 「原值 ≠ 生效值」的结论句：档位候选表、原值现读、模板码 + 数（M477）。

use unlucky_core::download::config::GhProxyOverride;

use crate::dto::SettingRowView;
use crate::dto::SettingRowView as Row;

use super::super::super::env::HostEnv;

/// 推荐档位 + 「当前值不在档位里就把它插进去」（否则这一行会把 2 显示成 4 —— 又一个假值）。
pub(super) fn ladder(ladder: &[&str], current: &str) -> Vec<String> {
    let mut options: Vec<String> = ladder.iter().map(|item| (*item).to_string()).collect();
    if !current.is_empty() && !options.iter().any(|option| option == current) {
        options.push(current.to_string());
        options.sort_by_key(|option| option.parse::<i64>().unwrap_or(i64::MAX));
    }
    options
}

/// 文件里**显式写过**的原值，转成**上屏文本**（`None` = 文件没写这个键）。
///
/// 与 `super::super::int` 的区别：那个走 `effective()`（文件值 → schema 默认值），本函数只问文件本身。
/// 「原值 X 已按出厂 N 生效」这句话的两个数必须现读（一个来自文件、一个来自 core 的翻译层），
/// **不许**拿常量或请求参数冒充——那是 U1 明令禁止的假证据。
///
/// ## 为什么返回字符串而不是 `i64`（r1 代码复审 p2）
///
/// 手改文件可以把一个整数键写成 `"auto"` / `8.5` / `true`：`document::load` 对坏值只记
/// `LoadProblem`、原样留在 `values` 里，所以 `doc().get(key)` 真的能拿到 `Some(String("auto"))`。
/// 早先这里用 `Value::as_i64`，非整数一律 `None` ⇒ 行上画着生效值 8，却**不告诉用户他写的
/// `auto` 被忽略了**——「设置项说假话」的最后一个洞。改成上屏文本后，越界整数（`9999` / `-4`）、
/// 非整数 JSON（`8.5`）、别的类型（`true`）、字符串（`auto`）**都能进那句提示**；
/// 数字 `to_string()` 出来仍是 `9999`，所以旧断言与旧措辞一字未变。
pub(super) fn raw_text(env: &HostEnv, key: &str) -> Option<String> {
    use serde_json::Value;
    let store = env.store();
    match store.doc().get(key)? {
        // `null` 等于「没写」：`effective()` 也是这么当的（`filter(|value| !value.is_null())`）。
        Value::Null => None,
        // 字符串照原文上屏（不要 serde 的引号）：用户写的是 `auto`，提示里就该是 `auto`。
        Value::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

/// 文件原值 ≠ 生效值时的那一句：**码 + 数**（句子在目录里，数在这里现算）。
///
/// ## 为什么返回结构体而不是 `String`
///
/// M477 之前这里直接 `format!("原值 {raw} 已按出厂 {factory} 生效")` —— 一句中文，英文界面照抄。
/// 现在只回三样东西：目录里的模板码、两个数（原值上屏文本 / 第二个数）、以及第二个数该填哪个
/// 占位符（`factory` 还是 `effective`）。**句子不在这层生成**。
///
/// ## 为什么原来是「说明 + `\n` + 结论」而现在不是
///
/// 那段排版（M201 r1 视觉复审 P2-2：结论独占一行，否则 424 列的说明会把最后一个「效」挤成孤字）
/// 保留了——只不过分段改由 `note_key` 承担：UI 渲染完两条模板后用同一处换行拼起来，
/// 与原先的 `format!("{base}\n{note}")` 逐字节一致。两份文案分开，是因为它们的**变化原因不同**
/// （静态说明跟着产品改，结论跟着文件内容变）。
pub(super) struct AppliedNote {
    /// 目录里的模板码（`Row::CODE_APPLIED_FACTORY` 或 `Row::CODE_APPLIED_EFFECTIVE`）
    code: &'static str,
    /// 文件里写的原值（**上屏文本**，见 [`raw_text`]）
    raw: String,
    /// 模板第二个数的占位符名（`factory` / `effective`）
    slot: &'static str,
    /// 那个数（core 的结论）
    number: i64,
}

impl AppliedNote {
    /// 把结论挂到行上（`args` 与被替换的 prose 同时写）。
    fn apply(self, row: SettingRowView) -> SettingRowView {
        row.note(self.code)
            .arg("raw", self.raw)
            .arg(self.slot, self.number.to_string())
    }
}

/// 文件原值 ≠ 生效值时的结论；`None` = 没什么可说的（没写过，或写的就是生效值）。
///
/// `raw` 是**上屏文本**（见 [`raw_text`]），`effective` / `factory` 是 core 翻译层的结论。
pub(super) fn applied_note(
    raw: Option<String>,
    effective: i64,
    factory: i64,
) -> Option<AppliedNote> {
    let raw = raw?;
    // 比的是「上屏文本」：文件写 `8`、生效也是 8 ⇒ 没什么可说的（`8.0` 会照实提示，因为那是一次
    // 类型不一致的坏值）。
    if raw == effective.to_string() {
        return None;
    }
    Some(if effective == factory {
        AppliedNote {
            code: Row::CODE_APPLIED_FACTORY,
            raw,
            slot: "factory",
            number: factory,
        }
    } else {
        AppliedNote {
            code: Row::CODE_APPLIED_EFFECTIVE,
            raw,
            slot: "effective",
            number: effective,
        }
    })
}

/// 有结论就挂上，没有就原样交回（链式写法里少一层 `match`）。
pub(super) fn apply_note(row: SettingRowView, note: Option<AppliedNote>) -> SettingRowView {
    match note {
        Some(note) => note.apply(row),
        None => row,
    }
}

/// gh-proxy 三档 → **档位码**（句子在目录里：`SettingsDownloadsGhBuiltin` / `..Off` / `..Prefix`）。
///
/// 交给 UI 的是 `Row::CODE_GH_STATE_BUILTIN` 这类稳定码本身，于是「码 → `Key`」只需要**一张**
/// 接线表（与标题/说明共用），不用为档位再发明一套短码。
pub(super) fn gh_state_code(state: &GhProxyOverride) -> &'static str {
    match state {
        GhProxyOverride::Builtin => Row::CODE_GH_STATE_BUILTIN,
        GhProxyOverride::Off => Row::CODE_GH_STATE_OFF,
        GhProxyOverride::Prefix(_) => Row::CODE_GH_STATE_PREFIX,
    }
}
