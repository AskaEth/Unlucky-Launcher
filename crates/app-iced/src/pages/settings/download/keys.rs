//! **稳定码 → 目录 `Key`** 的接线表（M477，设置页「下载与镜像」段）。
//!
//! ## 为什么需要这张表
//!
//! `unlucky_i18n::Key` 过不了事件边界（`i18n` 零依赖、不 derive `Serialize`），所以 presenter 交
//! 过来的只有**字符串稳定码**（`unlucky_presenter::dto::SettingRowView::CODE_*`）。这张表是那些
//! 码在 UI 侧唯一的落点——与 `app/view/toast/keys.rs`（M475）同一手法：一张显式表，而不是
//! 「拿变体名当协议」。
//!
//! ## 认不出会怎样：**画空，不是画码**
//!
//! [`of`] 返回 `None` ⇒ 调用方退回 `SettingRowView::label` / `description` 的 **prose**。
//!
//! - **未迁移的段 / 老快照**：prose 是真散文（老 JSONL 里根本没有 key 字段）⇒ 画那句 prose；
//! - **本段迁移后的行**：prose 是**空串**（presenter 契约 (a)）⇒ 那一格**画空**。
//!
//! 所以两种坏味道都不存在：这里**不画稳定码**（不给用户看 `settings.download.…`）、也**不画**
//! `⟪missing⟫`（那是缺译诊断的形状，不是兜底）。画空是契约 (a) 的**既定代价**，不是意外——
//! 它的后果比「画码」更难在界面上发现，所以不能让「漏接线 ⇒ 空白」这件事没人守（下一节）。
//!
//! ## 抓得住什么 / 抓不住什么
//!
//! - **抓得住**（`keys_tests.rs`）：表里每条码在两套语言里都能求出一句**非码**的文案；
//!   presenter 那 28 条 `CODE_*` 全在表里（同一条用例逐个常量查）；模板里的占位符全在
//!   `SettingRowView::ARG_NAMES` 那张**两侧共享**的白名单里（外加 UI 自己求的 `current`）；
//!   **迁移行认不出码时那一格是空的**（`an_unrecognised_code_on_a_migrated_row_paints_nothing`
//!   ——这条就是「漏接线」这个坏法的可见后果本身）。
//! - **抓不住**：presenter 明天**新增**一条码而忘了来这里加行。判据只有人能补：那条会画空（见上），
//!   没有编译器能替它报错（两侧没有共享的类型，这正是 `Key` 不 derive `Serialize` 的代价）；
//!   上面那条「画空」用例钉的是**结果**，不是「表一定跟 presenter 同步」——同步这件事靠
//!   `every_code_in_the_table_has_translations` 里那张手工清单，**加码时要人来加一行**。
//!
//! ## M480：代理问题那八条码来自 **core**，不是 presenter
//!
//! 设置页「HTTP 代理」那一行的第二段要说的原因（地址为空 / scheme 不支持 / 缺主机名 / 端口三类 /
//! 请求库拒收）原来由 core 拼成一句中文（`ProxySetting::problem`）。M480 起 core 交**码 + args**
//! （`ProxyProblem`），码就是本表最后八行那八个常量——presenter 只把它塞进 `args["problem"]` 透传。
//! 于是这一格是**两跳**：`note_key`（`settings.download.proxy_url.fallback`）→ 模板
//! `已回落到直连：{problem}`，`args["problem"]` 的码 → 第二跳 → 填进 `{problem}`。
//!
//! **任一跳认不出 ⇒ 那一格画空**（契约 (a)）：不画码、不画 `{problem}` 这种生占位符、也不退回
//! 中文 prose（本段迁移后的行 prose 本来就是空串）。主说明不受牵连——它只挂在第一跳上。

use std::collections::BTreeMap;

use unlucky_core::download::proxy::ProxyProblem;
use unlucky_i18n::{Catalog, Key};
use unlucky_presenter::dto::SettingRowView;

/// `{current}` 里的档位码 → 句子（`builder` 是 UI 自己求的第二跳）。
const GH_STATE_PREFIX: Key = Key::SettingsDownloadsGhPrefix;

/// `args` 里那一格装的是**码**而不是句子：代理问题的第二跳（M480）。
///
/// 名字与占位符同名、**层次不同**：`args["problem"]` 是 core 的 `ProxyProblem::code()`（如
/// `download.proxy.problem.port_not_number`），`{problem}` 才是那句话。presenter 只透传码，
/// 句子由这张表翻（`{current}` 与 `args["state"]` 是同一个手法）。
const PROBLEM_ARG: &str = "problem";

/// 全部接线：`(稳定码, 目录 key)`。顺序与 `dto::SettingRowView` 的 `CODE_*` 声明同序。
pub(super) const TABLE: &[(&str, Key)] = &[
    (
        SettingRowView::CODE_GROUP_TITLE,
        Key::SettingsDownloadsGroupTitle,
    ),
    (
        SettingRowView::CODE_CONCURRENCY_LABEL,
        Key::SettingsDownloadsConcurrencyLabel,
    ),
    (
        SettingRowView::CODE_CONCURRENCY_HINT,
        Key::SettingsDownloadsConcurrencyHint,
    ),
    (
        SettingRowView::CODE_RETRY_LABEL,
        Key::SettingsDownloadsRetryLabel,
    ),
    (
        SettingRowView::CODE_RETRY_HINT,
        Key::SettingsDownloadsRetryHint,
    ),
    (
        SettingRowView::CODE_REGION_LABEL,
        Key::SettingsDownloadsRegionLabel,
    ),
    (
        SettingRowView::CODE_REGION_HINT,
        Key::SettingsDownloadsRegionHint,
    ),
    (
        SettingRowView::CODE_MIRROR_LABEL,
        Key::SettingsDownloadsMirrorLabel,
    ),
    (
        SettingRowView::CODE_MIRROR_HINT,
        Key::SettingsDownloadsMirrorHint,
    ),
    (
        SettingRowView::CODE_PROXY_MODE_LABEL,
        Key::SettingsDownloadsProxyModeLabel,
    ),
    (
        SettingRowView::CODE_PROXY_MODE_HINT,
        Key::SettingsDownloadsProxyModeHint,
    ),
    (
        SettingRowView::CODE_PROXY_URL_LABEL,
        Key::SettingsDownloadsProxyUrlLabel,
    ),
    (
        SettingRowView::CODE_PROXY_URL_HINT,
        Key::SettingsDownloadsProxyUrlHint,
    ),
    (
        SettingRowView::CODE_PROXY_FALLBACK,
        Key::SettingsDownloadsProxyFallback,
    ),
    // M480：`{problem}` 的第二跳（core 的 `ProxyProblem::code()` → 下面八条）。
    // 码来自 **core**（`unlucky_core::download::proxy::ProxyProblem::CODE_*`），不是 presenter 的
    // `CODE_*`——presenter 只把它塞进 `args["problem"]` 透传，所以这一段的码数是 **8 + 28**
    // （M697 给 presenter 的两条：启动预取开关的标题/说明）。
    (
        ProxyProblem::CODE_ADDRESS_EMPTY,
        Key::SettingsDownloadsProxyProblemAddressEmpty,
    ),
    (
        ProxyProblem::CODE_SCHEME_UNSUPPORTED,
        Key::SettingsDownloadsProxyProblemSchemeUnsupported,
    ),
    (
        ProxyProblem::CODE_IPV6_UNCLOSED,
        Key::SettingsDownloadsProxyProblemIpv6Unclosed,
    ),
    (
        ProxyProblem::CODE_HOST_MISSING,
        Key::SettingsDownloadsProxyProblemHostMissing,
    ),
    (
        ProxyProblem::CODE_PORT_EMPTY,
        Key::SettingsDownloadsProxyProblemPortEmpty,
    ),
    (
        ProxyProblem::CODE_PORT_ZERO,
        Key::SettingsDownloadsProxyProblemPortZero,
    ),
    (
        ProxyProblem::CODE_PORT_NOT_NUMBER,
        Key::SettingsDownloadsProxyProblemPortNotNumber,
    ),
    (
        ProxyProblem::CODE_REJECTED,
        Key::SettingsDownloadsProxyProblemRejected,
    ),
    (
        SettingRowView::CODE_GH_PROXY_LABEL,
        Key::SettingsDownloadsGhProxyLabel,
    ),
    (
        SettingRowView::CODE_GH_PROXY_HINT,
        Key::SettingsDownloadsGhProxyHint,
    ),
    (
        SettingRowView::CODE_GH_STATE_BUILTIN,
        Key::SettingsDownloadsGhBuiltin,
    ),
    (
        SettingRowView::CODE_GH_STATE_OFF,
        Key::SettingsDownloadsGhOff,
    ),
    (
        SettingRowView::CODE_GH_STATE_PREFIX,
        Key::SettingsDownloadsGhPrefix,
    ),
    (
        SettingRowView::CODE_DETECT_REGION_LABEL,
        Key::SettingsDownloadsDetectRegionLabel,
    ),
    (
        SettingRowView::CODE_DETECT_REGION_HINT,
        Key::SettingsDownloadsDetectRegionHint,
    ),
    (
        SettingRowView::CODE_APPLIED_FACTORY,
        Key::SettingsDownloadsAppliedFactory,
    ),
    (
        SettingRowView::CODE_APPLIED_EFFECTIVE,
        Key::SettingsDownloadsAppliedEffective,
    ),
    // M697：启动预取版本清单（开关行；M697 的文案域挂在目录链尾，key 名仍在本组命名空间）。
    (
        SettingRowView::CODE_PREFETCH_LABEL,
        Key::SettingsDownloadsPrefetchLabel,
    ),
    (
        SettingRowView::CODE_PREFETCH_HINT,
        Key::SettingsDownloadsPrefetchHint,
    ),
    // M735：CurseForge API Key 行（标题 + 两档状态说明；值与按钮文案不在 presenter 的码表里）。
    (
        SettingRowView::CODE_CF_KEY_LABEL,
        Key::SettingsOnlineCfKeyLabel,
    ),
    (
        SettingRowView::CODE_CF_KEY_MISSING,
        Key::SettingsOnlineCfKeyMissing,
    ),
    (
        SettingRowView::CODE_CF_KEY_SAVED,
        Key::SettingsOnlineCfKeySaved,
    ),
];

/// 码 → 目录 key；表里没有就是 `None`（调用方退回 prose）。
pub(super) fn of(code: &str) -> Option<Key> {
    TABLE
        .iter()
        .find(|(name, _)| *name == code)
        .map(|(_, key)| *key)
}

/// 一行的**标题**（key 优先，认不出退回 prose）。
pub(super) fn label(catalog: Catalog, row: &SettingRowView) -> String {
    match render(catalog, row.label_key.as_deref(), &row.args) {
        Some(text) => text,
        None => row.label.clone(),
    }
}

/// 一行的**说明**：主模板 + （有 `note_key` 时）条件第二段，用换行分隔。
///
/// 「主模板」认不出就整段退回 prose——**迁移后的行 prose 是空串 ⇒ 整段画空**（契约 (a)），
/// 第二段也不会单独冒出来（它是配着主模板读的）。
///
/// **第二段自己认不出 ⇒ 只画空第二段**（主说明照旧）：M480 的那一格要两跳
/// （`note_key` → 模板，`args["problem"]` 是 core 的码 → 再一跳），任一跳失败就只剩主说明。
pub(super) fn description(catalog: Catalog, row: &SettingRowView) -> String {
    let Some(main) = render(catalog, row.description_key.as_deref(), &row.args) else {
        return row.description.clone();
    };
    match render(catalog, row.note_key.as_deref(), &row.args) {
        // M201 r1 视觉复审 P2-2 那条排版约定：结论**自成一段**（否则 424 列的说明会把最后一个
        // 「效」挤成孤字）。
        Some(note) => format!("{main}\n{note}"),
        None => main,
    }
}

/// 码 → **静态译文**，只给**没有占位符**的短句用（标题 / 档位 / 按钮文字）。
///
/// `Button::new` / `Switch::new` / `Chip::filter` 的签名是 `&'a str`（组件层），本地 `String` 借
/// 不进去；`Catalog::text` 返回的 `&'static str` 与当前语言同步，正好喂得进去。
///
/// 模板里**带花括号就不走这条路**（那时必须 `render`，否则按钮上会印出 `{factory}`）——判据写在
/// 函数里，不靠调用方自觉；认不出 / 带占位符一律退回 `prose`。
pub(super) fn static_label<'a>(catalog: Catalog, code: Option<&str>, prose: &'a str) -> &'a str {
    let Some(key) = code.and_then(of) else {
        return prose;
    };
    let text = catalog.text(key);
    if text.contains('{') {
        return prose;
    }
    text
}

/// `code + args` → 句子；码缺失或认不出就是 `None`。
///
/// 两跳都在这里：① `code`（行的 `label_key` / `description_key` / `note_key`）→ 目录 `Key`；
/// ② 模板要 `{problem}` 时，`args["problem"]` 那个 **core 的码**再跳一次 → 句子。
/// 任一跳认不出都返回 `None`（调用方「画空」——**不画码、也不留 `{problem}` 这种生占位符**）。
fn render(catalog: Catalog, code: Option<&str>, args: &BTreeMap<String, String>) -> Option<String> {
    let key = of(code?)?;
    // 先把值拷成一份自有表，再交给 `Catalog::render` 借一遍。`problem` 那一格**不直接当值用**
    // （它装的是码，不是句子）：先剔掉，模板真要它时再以渲染好的句子放回去。
    let mut owned: Vec<(String, String)> = args
        .iter()
        .filter(|(name, _)| name.as_str() != PROBLEM_ARG)
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    // 多出的那一条 `{current}` 是**两跳**（档位码 → 档位短句 → 整句），值本身来自 `args`。
    if let Some(current) = gh_current(catalog, args) {
        owned.push(("current".to_string(), current));
    }
    if catalog.text(key).contains("{problem}") {
        owned.push((PROBLEM_ARG.to_string(), problem_sentence(catalog, args)?));
    }
    let pairs: Vec<(&str, &str)> = owned
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    Some(catalog.render(key, &pairs))
}

/// `{problem}` 的第二跳（M480）：`args["problem"]` 是 core 的**问题码**（`ProxyProblem::code()`），
/// 经这张表翻成一句「代理地址用不了（{raw}）：…」；地址等其余参数原样喂过去。
///
/// 认不出那个码（core 新加了码而这里没接线）⇒ `None` ⇒ **那一格画空**（契约 (a)，`§L10N-E`）。
fn problem_sentence(catalog: Catalog, args: &BTreeMap<String, String>) -> Option<String> {
    let key = of(args.get(PROBLEM_ARG)?)?;
    let pairs: Vec<(&str, &str)> = args
        .iter()
        .filter(|(name, _)| name.as_str() != PROBLEM_ARG)
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    Some(catalog.render(key, &pairs))
}

/// `{current}`：`args["state"]` 是一个**档位码**（`SettingRowView::CODE_GH_STATE_BUILTIN` / `.._OFF` / `.._PREFIX` 之一），
/// 它自己也要经这张表翻成一句短话；覆盖档还得再填一次 `{prefix}`。
///
/// 认不出的档位码 ⇒ `None` ⇒ 整句里留着 `{current}`（缺参在截图上一眼可见，比静默变成空串好查）。
fn gh_current(catalog: Catalog, args: &BTreeMap<String, String>) -> Option<String> {
    let state = of(args.get("state")?)?;
    if state == GH_STATE_PREFIX {
        let prefix = args.get("prefix")?;
        return Some(catalog.render(state, &[("prefix", prefix.as_str())]));
    }
    Some(catalog.text(state).to_string())
}
