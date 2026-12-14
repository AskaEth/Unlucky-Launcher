//! 设置页「下载」分组 + 下载调优的**宿主侧翻译**（M193）。
//!
//! ## 为什么单开一个文件
//!
//! 同 `host/settings_tests.rs` 的理由：`host/settings.rs` 正好顶在 400 行硬线上，而本轮要往这一组加
//! 「`download.gh_proxy` 三态行 + 并发硬上限说明 + 调优翻译」约 24 行。不拆就得砍 `settings.rs` 里
//! 那些**留着防复发**的论证注释（`parse_value` 的 P1-1 浮点键事故、`set_at` 的 M216/M498 落点论证）
//! ——那比多一个文件糟得多。搬出来还有一个附带好处：这一组是**唯一**要往 core 灌下载调优的一组，
//! 代码与它的守卫（`settings_tests.rs`）现在挨在一起。
//!
//! ## 谁在读 / 谁在写
//!
//! ```text
//! config/launcher.json   ←── store.set（`settings::set`，本模块只读）
//!   download.concurrency ─┐
//!   download.retry_limit ─┤
//!   download.gh_proxy ────┼─→ DownloadTuning（core 决定默认值与夹取）─→ shared::set_tuning
//!   download.throughput_floor_kib ─┤                                        （引擎重建时生效）
//!   download.stall_timeout_secs ───┤
//!   download.response_timeout_secs ┤
//!   download.proxy_mode ───────────┤   M295：代理两键进 RawTuning，
//!   download.proxy_url ────────────┤   三档翻译在 core 的 ProxySetting
//!   download.region ───────────────┤   M294：两个枚举键，走
//!   download.mirror_preference ────┘   `with_source_selection`（回落 = auto）
//! ```
//!
//! M292：后三个键（吞吐下限 / 无进展窗口 / 单次请求上界）只经 [`tuning_of`] 进引擎，**没有**对应的
//! 界面行——它们的说明与代价写在 `core::download::stall` 的模块头，界面行是另一个 mission 的事。
//!
//! **调优的同步点是显式的**：`host/engine.rs` 每次取引擎前、`dispatch.rs` 的 `SetSetting` 分支里，
//! 都调 [`apply_tuning`]（幂等：值没变就什么都不做）。它**不是**藏在某个读函数里的副作用——
//! 「读起来是纯读、实际改全局状态」正是本仓吃过亏的那类形状。

mod notes;

use unlucky_core::download::config::{
    DownloadTuning, GhProxyOverride, DEFAULT_MAX_ATTEMPTS_PER_SOURCE, DEFAULT_MAX_CONCURRENCY,
    MAX_CONCURRENCY,
};
use unlucky_core::download::shared;

use crate::dto::SettingRowView as Row;
use crate::dto::{SettingGroupView, SettingRowView};

use super::super::env::HostEnv;
use super::{flag, selected, text};

use notes::{applied_note, apply_note, gh_state_code, ladder, raw_text};

/// 并发数的推荐档位（`selected()` 找不到时回 0；手改出来的非档位值会被插进选项表，见 [`group`]）。
const CONCURRENCY_LADDER: [&str; 5] = ["4", "8", "16", "32", "64"];
/// 单源尝试次数的推荐档位（`0` 是旧版 GUI 提供过的档位，语义 = 只试一次，见 schema 描述）。
const RETRY_LADDER: [&str; 6] = ["0", "1", "2", "3", "5", "10"];

/// 下载（D7）：并发/重试/地区/镜像偏好/代理/GitHub 加速前缀。
///
/// ## M477：这一段的文案是**码 + 参数**，句子在目录里
///
/// 每行的标题 / 说明都是 `catalog/settings/download.rs` 里的一条模板（中英各一份），会说话的数字
/// 一律走 [`SettingRowView::arg`]：出厂值与引擎硬上限来自 core 的常量（`DEFAULT_MAX_CONCURRENCY`
/// / `MAX_CONCURRENCY` / `DEFAULT_MAX_ATTEMPTS_PER_SOURCE`），原值与生效值来自下面两处**现读**
/// （文件里的字节、core 翻译层的结论）。**目录里没有会说话的值**，所以「core 改了出厂值，界面还
/// 念旧数」这条路被堵死；反过来，「同一个 key 换一个值就换一句话」也就成了可断言的事
/// （`catalog/settings/download.rs` 的 `the_same_template_says_two_different_truths_...`）。
///
/// 构造器的 `label` / `description` 实参（prose）在这里一律传 `""`：迁移后的行只有 key + args
/// 那一条通道，prose 空着（契约 (a)，理由见 `dto::SettingRowView` 的文档与 M477 报告）。
///
/// ## P3-5：这两行显示的是**引擎生效值**，不是文件原值
///
/// `download.concurrency` / `download.retry_limit` 的生效判定在 core（[`DownloadTuning`]）：
/// 越界、负数、手改坏值一律**回落出厂值**（不夹到边界——「想 9999 给 64」仍然是界面说谎）。
/// 所以这一组必须画 [`tuning_of`] 的结论；文件里的原值只在**两者不一致**时作为一句解释出现
/// （「原值 9999 已按出厂 {factory} 生效」）。判定的两个输入都是**现读**的：文件原值取自
/// `doc().get(..)`（显式写过的值），生效值取自 core 的翻译层 —— 没有一个数字来自常量或参数。
pub(super) fn group(env: &HostEnv) -> SettingGroupView {
    let tuning = tuning_of(env);
    let concurrency = (tuning.max_concurrency as i64).to_string();
    let retry = i64::from(tuning.max_attempts_per_source).to_string();
    let concurrency_note = applied_note(
        raw_text(env, unlucky_core::download::config::KEY_CONCURRENCY),
        tuning.max_concurrency as i64,
        DEFAULT_MAX_CONCURRENCY as i64,
    );
    let retry_note = applied_note(
        raw_text(env, unlucky_core::download::config::KEY_RETRY_LIMIT),
        i64::from(tuning.max_attempts_per_source),
        i64::from(DEFAULT_MAX_ATTEMPTS_PER_SOURCE),
    );
    let concurrency_options = ladder(&CONCURRENCY_LADDER, &concurrency);
    let retry_options = ladder(&RETRY_LADDER, &retry);
    let concurrency_options: Vec<&str> = concurrency_options.iter().map(String::as_str).collect();
    let retry_options: Vec<&str> = retry_options.iter().map(String::as_str).collect();
    let regions = ["auto", "cn", "global"];
    let mirrors = ["auto", "official", "mirror"];
    let proxies = ["none", "system", "manual"];
    let region_value = text(env, "download.region");
    let mirror_value = text(env, "download.mirror_preference");
    let proxy_value = text(env, "download.proxy_mode");
    // M295 r1（复审 p2-2）：非法 / 本构建用不上的代理地址 ⇒ 引擎回落**直连**。这条提示是 GUI 侧
    // 唯一的可见面（CLI 打在 stderr）——没有它，用户以为流量在代理里、实际裸奔。
    // 判定与引擎同源（`ProxySetting::problem_detail` = `apply` 的同一个 `manual_proxy`）。
    // M477：它是**条件第二段**（`note_key`），不是拼在说明尾巴上的一句话——段落由渲染器分。
    // M480：这一段拿的是**码 + args**（`ProxyProblem`），不是 core 拼好的中文句子。`args["problem"]`
    // 是 core 的问题**码**（UI 做第二跳 → 目录模板 → 句子再填进 `{problem}`），地址走 `args["raw"]`。
    // presenter 不拆句子、不映射中文——只把 core 交的两样东西原样放进行里。
    let proxy_problem = tuning.proxy.problem_detail();
    let concurrency_row = SettingRowView::choice(
        unlucky_core::download::config::KEY_CONCURRENCY,
        "",
        "",
        &concurrency_options,
        selected(&concurrency_options, &concurrency),
    )
    .keyed(Row::CODE_CONCURRENCY_LABEL, Row::CODE_CONCURRENCY_HINT)
    .arg("factory", DEFAULT_MAX_CONCURRENCY.to_string())
    .arg("max", MAX_CONCURRENCY.to_string());
    let retry_row = SettingRowView::choice(
        unlucky_core::download::config::KEY_RETRY_LIMIT,
        "",
        "",
        &retry_options,
        selected(&retry_options, &retry),
    )
    .keyed(Row::CODE_RETRY_LABEL, Row::CODE_RETRY_HINT)
    .arg("factory", DEFAULT_MAX_ATTEMPTS_PER_SOURCE.to_string());
    let proxy_url_row = SettingRowView::text(
        "download.proxy_url",
        "",
        "",
        &text(env, "download.proxy_url"),
    )
    .keyed(Row::CODE_PROXY_URL_LABEL, Row::CODE_PROXY_URL_HINT);
    let proxy_url_row = match proxy_problem {
        // 码 + args 逐个透传：`problem` 那一格是**码**（不是句子），其余是 core 给的上屏文本。
        Some(problem) => {
            let mut row = proxy_url_row
                .note(Row::CODE_PROXY_FALLBACK)
                .arg("problem", problem.code());
            for (name, value) in problem.args() {
                row = row.arg(name, value);
            }
            row
        }
        None => proxy_url_row,
    };
    // M193：gh-proxy 三态。**留空与 off 是两件事**，描述里必须都写出来——用户最容易把
    // 「我还没决定」当成「我不要加速」，于是以为自己关掉了、实际还在套前缀。
    //
    // P3-5：末尾那半句是**引擎生效档位**（`tuning.gh_proxy` 的翻译结论），不是文件原文。
    let gh_proxy_row = SettingRowView::text(
        unlucky_core::download::config::KEY_GH_PROXY,
        "",
        "",
        &text(env, unlucky_core::download::config::KEY_GH_PROXY),
    )
    .keyed(Row::CODE_GH_PROXY_LABEL, Row::CODE_GH_PROXY_HINT)
    .arg("state", gh_state_code(&tuning.gh_proxy));
    let gh_proxy_row = match &tuning.gh_proxy {
        GhProxyOverride::Prefix(prefix) => gh_proxy_row.arg("prefix", prefix.clone()),
        GhProxyOverride::Builtin | GhProxyOverride::Off => gh_proxy_row,
    };
    // M697：启动预取开关（本组唯一的 Bool 行）。它不影响 `DownloadTuning`——只决定启动段
    // 发不发那一条清单 GET，所以不进 `tuning_of`。
    let prefetch_row = SettingRowView::toggle(
        unlucky_core::download::config::KEY_PREFETCH_VERSIONS,
        "",
        "",
        flag(
            env,
            unlucky_core::download::config::KEY_PREFETCH_VERSIONS,
            true,
        ),
    )
    .keyed(Row::CODE_PREFETCH_LABEL, Row::CODE_PREFETCH_HINT);
    // M735：CurseForge 用户自带 Key（掩码行）。这一行只读**有没有值**，值本身不进 DTO：
    // `flag` = 已配置，`value_text` 恒空——`SettingRowView` 会进 `CoreEvent::SettingsChanged`
    // → JSONL / 日志，明文一旦进来就再也收不回去。写回也不走 `AppCommand`（见 iced 侧
    // `pages/settings/download/secret.rs`）。
    let cf_key = unlucky_core::setting::keys::online::CURSEFORGE_API_KEY;
    let cf_key_configured = {
        let store = env.store();
        let doc = store.doc();
        doc.effective_str(cf_key)
            .is_some_and(|value| !value.trim().is_empty())
    };
    let cf_key_row = SettingRowView::secret(cf_key, "", "", cf_key_configured).keyed(
        Row::CODE_CF_KEY_LABEL,
        if cf_key_configured {
            Row::CODE_CF_KEY_SAVED
        } else {
            Row::CODE_CF_KEY_MISSING
        },
    );

    SettingGroupView::new("download", "")
        .keyed(Row::CODE_GROUP_TITLE)
        .with(apply_note(concurrency_row, concurrency_note))
        .with(apply_note(retry_row, retry_note))
        .with(
            SettingRowView::choice(
                "download.region",
                "",
                "",
                &regions,
                selected(
                    &regions,
                    if region_value.is_empty() {
                        "auto"
                    } else {
                        &region_value
                    },
                ),
            )
            .keyed(Row::CODE_REGION_LABEL, Row::CODE_REGION_HINT),
        )
        .with(
            SettingRowView::choice(
                "download.mirror_preference",
                "",
                "",
                &mirrors,
                selected(
                    &mirrors,
                    if mirror_value.is_empty() {
                        "auto"
                    } else {
                        &mirror_value
                    },
                ),
            )
            .keyed(Row::CODE_MIRROR_LABEL, Row::CODE_MIRROR_HINT),
        )
        .with(
            SettingRowView::choice(
                "download.proxy_mode",
                "",
                "",
                &proxies,
                selected(
                    &proxies,
                    if proxy_value.is_empty() {
                        "none"
                    } else {
                        &proxy_value
                    },
                ),
            )
            .keyed(Row::CODE_PROXY_MODE_LABEL, Row::CODE_PROXY_MODE_HINT),
        )
        // M295：这一行只在 manual 档生效；别的档下地址被**忽略**（值仍留在文件里），地址解析不了
        // 时引擎回落直连并说明原因——三件事都写进文案，否则「填了没生效」又得靠用户猜。
        .with(proxy_url_row)
        .with(gh_proxy_row)
        .with(prefetch_row)
        .with(cf_key_row)
        .with(
            SettingRowView::action(
                super::super::engine::DETECT_REGION_ACTION,
                "",
                "",
                "detect_region",
            )
            .keyed(Row::CODE_DETECT_REGION_LABEL, Row::CODE_DETECT_REGION_HINT),
        )
}

/// 从 `launcher.json` 读出下载调优（默认值与夹取口径在 core，本函数只做「取原始值」）。
///
/// M292：六个键一起读（并发 / 单源尝试 / gh-proxy / 吞吐下限 / 无进展窗口 / 单次请求上界），
/// 缺省与越界一律由 core 的 [`DownloadTuning::from_raw`] 回落——本函数不判断任何区间。
///
/// M294：另加两个「源选择」键（`download.region` / `download.mirror_preference`），它们是**枚举**
/// 而不是数字，走 [`DownloadTuning::with_source_selection`]（同一个翻译层，回落 = `auto`）。
/// 少了这一步，那两行 chip 就只是画着好看——本轮之前正是如此。
///
/// M295：代理两键（`download.proxy_mode` / `download.proxy_url`）进 [`unlucky_core::download::config::RawTuning`]（它们是字符串
/// 原文 + 一个开关，与 `gh_proxy` 同形），三档翻译与地址校验都在 core 的
/// `DownloadTuning::from_raw` / `ProxySetting`，**本函数不解释任何一个字**。
#[must_use]
pub(crate) fn tuning_of(env: &HostEnv) -> DownloadTuning {
    use unlucky_core::download::config::{
        RawTuning, KEY_CHUNK_STALL, KEY_CONCURRENCY, KEY_GH_PROXY, KEY_MIRROR_PREFERENCE,
        KEY_PROXY_MODE, KEY_PROXY_URL, KEY_REGION, KEY_RESPONSE_TIMEOUT, KEY_RETRY_LIMIT,
        KEY_THROUGHPUT_FLOOR,
    };
    let store = env.store();
    let doc = store.doc();
    let gh = doc
        .effective_str(KEY_GH_PROXY)
        .map(str::to_string)
        .unwrap_or_default();
    DownloadTuning::from_raw(RawTuning {
        concurrency: doc.effective_i64(KEY_CONCURRENCY),
        retry_limit: doc.effective_i64(KEY_RETRY_LIMIT),
        gh_proxy: Some(gh.as_str()),
        throughput_floor_kib: doc.effective_i64(KEY_THROUGHPUT_FLOOR),
        stall_timeout_secs: doc.effective_i64(KEY_CHUNK_STALL),
        response_timeout_secs: doc.effective_i64(KEY_RESPONSE_TIMEOUT),
        proxy_mode: doc.effective_str(KEY_PROXY_MODE),
        proxy_url: doc.effective_str(KEY_PROXY_URL),
    })
    .with_source_selection(
        doc.effective_str(KEY_REGION),
        doc.effective_str(KEY_MIRROR_PREFERENCE),
    )
}

/// 把当前设置灌进 core 的下载调优（按数据根），返回**是否真的变了**（变了就失效该根的引擎）。
///
/// 幂等：值没变时 `shared::set_tuning` 一行不动，所以「每次取引擎前都调」是安全的。
pub(crate) fn apply_tuning(env: &HostEnv) -> bool {
    shared::set_tuning(env.layout.cache(), tuning_of(env))
}

#[cfg(test)]
#[path = "download_tests.rs"]
mod tests;

#[cfg(test)]
mod keys_tests;
