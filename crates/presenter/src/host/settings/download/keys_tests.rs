//! 下载设置段的**键化**守门（M477）。
//!
//! 这一组守的是「presenter 交给界面的那一份行模型」：每行**带 key**、prose 里**零 CJK**、
//! 会说话的数字全部落在 `args` 里而不是模板里。句子本身不在这层（它在中英目录里，
//! 见 `crates/i18n/src/catalog/settings/download.rs` 的用例），界面怎么求那句话在
//! `crates/app-iced/src/pages/settings/download/keys_tests.rs`。
//!
//! ## 为什么「零 CJK」是一条硬断言
//!
//! 用户投诉的正是「切到英文界面，这一段整段还是中文」。中文从哪来？两条路：① UI 直接画
//! `label` / `description`（prose 通道）；② 某条模板漏翻 / 抄串。这条用例堵的是①：
//! 只要 presenter 的 prose 与 `options` 里出现汉字，英文界面的兜底通道就会漏中文——
//! 而现在 prose 落的是**稳定码**（`dto::SettingRowView` 的文档），所以「零 CJK」是可断言的。
//!
//! 抓得住：① 谁把某行的中文标签/说明写回 presenter（回归到 M477 之前）；
//! ② 谁给某行忘了挂 `label_key` / `description_key`（那段英文界面就会画码）；
//! ③ args 里冒出白名单外的键名（`SettingRowView::ARG_NAMES` 是两侧共享的那一份，见 dto 的文档）；
//! ④ `raw` 那类值被写成常量而不是现读。
//! 抓不住：目录里那两句英文翻得对不对（人看）；英文在 424 列里会不会撞版式（截图，
//! `DevDocs/artifacts/settingskey/`）。

use super::tests::{arg, env_with, note_code, row};
use super::*;
use crate::dto::SettingControl;
use std::collections::BTreeSet;
use unlucky_core::download::config::{DEFAULT_MAX_ATTEMPTS_PER_SOURCE, DEFAULT_MAX_CONCURRENCY};

/// 宽松 CJK 判据（汉字 / 全角标点；与 `i18n` 的 `bridge::is_cjk` 同一口径的测试副本）。
fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// 全组（含组标题）里每一处**上屏文本**的 CJK 检查。
///
/// 抓得住：prose 通道里漏中文（英文界面就会冒中文）；抓不住：目录里的译文（那是另一侧）。
#[test]
fn the_download_group_hands_the_ui_no_chinese_prose_at_all() {
    let (dir, env) = env_with(
        "keys-no-cjk",
        serde_json::json!({ "download": { "concurrency": 9999, "proxy_mode": "manual" } }),
    );
    let group = group(&env);

    assert_eq!(group.id, "download", "页面按这个 id 找组");
    assert_eq!(
        group.title_key.as_deref(),
        Some(SettingRowView::CODE_GROUP_TITLE),
        "组标题也要有 key（设置页今天画的是 `Group.name`，但契约里不许留一个中文字段）"
    );
    assert_no_cjk(&group.title, "组标题的 prose");

    for row in &group.rows {
        assert_no_cjk(&row.label, &format!("{} 的 label", row.key));
        assert_no_cjk(&row.description, &format!("{} 的 description", row.key));
        for option in &row.options {
            assert_no_cjk(option, &format!("{} 的选项", row.key));
        }
        // 每个模板参数都是上屏文本（`problem` 例外：它是 core 给的诊断原文，见报告「没验的部分」）。
        for (name, value) in &row.args {
            if name == "problem" {
                continue;
            }
            assert_no_cjk(value, &format!("{} 的 args[{name}]", row.key));
        }
    }

    std::fs::remove_dir_all(&dir).ok();
}

/// 每一行都**真的带了 key**（标题 + 说明），且 `options_keys` 与 `options` 的长度关系说得清。
///
/// 抓得住：漏挂 key 的行（英文界面会画一串稳定码）；也抓得住「有人给某行加了两条 key 却只挂一条」。
/// 抓不住：这些 key 在目录里存在吗——那是 `app-iced` 侧接线表那条用例的事（这边看不到目录）。
#[test]
fn every_row_in_the_download_group_carries_its_keys() {
    let (dir, env) = env_with("keys-present", serde_json::json!({}));
    let group = group(&env);

    assert_eq!(
        group.rows.len(),
        10,
        "本组 10 行（并发 / 重试 / 地区 / 镜像 / 代理模式 / 地址 / gh-proxy / M697 预取开关 / M735 CurseForge Key / 动作）"
    );
    for row in &group.rows {
        let label = row.label_key.as_deref().unwrap_or_default();
        let hint = row.description_key.as_deref().unwrap_or_default();
        assert!(
            label.starts_with("settings.download.") && hint.starts_with("settings.download."),
            "{} 的 key 不像本段的码：{label} / {hint}",
            row.key
        );
        // 契约 (a)：迁移后的行 prose 通道**空着**（不放码、也不放中文）。UI 的规则是「key 有则
        // 目录现求」，prose 只是给未迁移的段与老快照用的那条老路。
        assert!(
            row.label.is_empty() && row.description.is_empty(),
            "{} 的 prose 必须留空（否则英文界面的兜底通道会漏中文）：{:?} / {:?}",
            row.key,
            row.label,
            row.description
        );
        if let Some(note) = row.note_key.as_deref() {
            assert!(
                note.starts_with("settings.download."),
                "{} 的第二段也必须是本段的码：{note}",
                row.key
            );
        }
        // 本组的选项是**要写回 schema 的档位值**（`auto` / `8` / `off`），不是显示名 ⇒ 不翻译。
        assert!(
            row.options_keys.is_empty(),
            "本组没有需要翻译的选项（翻显示名要拆显示/写回两条路，不在本条范围）"
        );
    }

    std::fs::remove_dir_all(&dir).ok();
}

/// `args` 的键名必须落在 `SettingRowView::ARG_NAMES` 这张**共享白名单**里（模板占位符那侧也查它）。
///
/// 抓得住：presenter 发 `raww` 而模板收 `{raw}` 这类**静默错位**（那会让界面上留一个 `{raw}`）。
/// 抓不住：白名单以外「多了一个合法但没人用的 arg」（不致命，只是白填）。
#[test]
fn the_args_only_use_the_shared_names() {
    let (dir, env) = env_with(
        "keys-args",
        serde_json::json!({ "download": {
            "concurrency": 9999,
            "retry_limit": 0,
            "gh_proxy": "https://gh.example/",
            "proxy_mode": "manual",
            "proxy_url": "not a url",
        }}),
    );
    let group = group(&env);
    let allowed: BTreeSet<&str> = SettingRowView::ARG_NAMES.iter().copied().collect();

    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for row in &group.rows {
        for name in row.args.keys() {
            assert!(
                allowed.contains(name.as_str()),
                "{} 用了白名单外的参数名 `{name}`（目录里没有这个占位符）",
                row.key
            );
            seen.insert(name.as_str());
        }
    }
    // 这条 JSON 一次性触发了原值/生效值/前缀/回落四类参数，白名单里的名字应当大半都用上了。
    assert!(
        seen.contains("raw") && seen.contains("factory") && seen.contains("effective"),
        "没覆盖到三个核心参数：{seen:?}"
    );

    std::fs::remove_dir_all(&dir).ok();
}

/// **「同一个 key 换一个值就换一句话」在 presenter 这一侧的半边**：两组不同的值 ⇒ 两组不同的 args。
///
/// 完整的那句话由目录渲染（`i18n` 那条用例断「两个不同的 args ⇒ 两个不同的句子」）；这边断的是
/// 「值确实进了 args，而不是被拍平成一个常量」——两侧拼起来才是那条反证。
///
/// 抓得住：`raw` 从现读退化成常量（例如永远填 `9999`）；也抓得住「越界」与「retry = 0」被塞进
/// 同一个模板（前者按出厂生效、后者按生效值生效）。
/// 抓不住：模板里那两个数字的位置（句子在目录里）。
#[test]
fn two_different_file_values_hand_the_ui_two_different_sets_of_args() {
    let (first_dir, first_env) = env_with(
        "keys-args-a",
        serde_json::json!({ "download": { "concurrency": 9999 } }),
    );
    let (second_dir, second_env) = env_with(
        "keys-args-b",
        serde_json::json!({ "download": { "concurrency": "auto" } }),
    );
    let first = group(&first_env);
    let second = group(&second_env);
    let row_a = row(&first, unlucky_core::download::config::KEY_CONCURRENCY);
    let row_b = row(&second, unlucky_core::download::config::KEY_CONCURRENCY);

    assert_eq!(
        row_a.description_key, row_b.description_key,
        "说明模板是同一条（这正是「模板进目录」的意思）"
    );
    assert_eq!(row_a.note_key, row_b.note_key, "结论模板也是同一条");
    assert_eq!(arg(row_a, "raw"), "9999");
    assert_eq!(arg(row_b, "raw"), "auto");
    assert_ne!(
        row_a.args, row_b.args,
        "两份不同的文件必须交给界面**两套不同的值**，否则界面上就是同一句话"
    );
    assert_eq!(
        arg(row_a, "factory"),
        DEFAULT_MAX_CONCURRENCY.to_string(),
        "出厂值现取 core 的常量"
    );

    std::fs::remove_dir_all(&first_dir).ok();
    std::fs::remove_dir_all(&second_dir).ok();
}

/// 重试那两档：`retry_limit = 0` 落成「按**生效值** 1 生效」，出厂值 3 那档走另一条模板。
///
/// 抓得住：两条结论模板被合成一条（`0 → 1` 会被说成「按出厂 3 生效」，那是假话）。
#[test]
fn a_zero_retry_uses_the_effective_template_not_the_factory_one() {
    let (dir, env) = env_with(
        "keys-retry-zero",
        serde_json::json!({ "download": { "retry_limit": 0 } }),
    );
    let group_view = group(&env);
    let retry = row(&group_view, unlucky_core::download::config::KEY_RETRY_LIMIT);
    assert_eq!(
        note_code(retry),
        Some(SettingRowView::CODE_APPLIED_EFFECTIVE)
    );
    assert_eq!(arg(retry, "effective"), "1");
    assert_ne!(
        arg(retry, "effective"),
        DEFAULT_MAX_ATTEMPTS_PER_SOURCE.to_string(),
        "1 不是出厂值（出厂 3），措辞不许混"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// M697：预取开关行显示的是**文件里的值**（缺键 = 出厂 `true`）。
///
/// 变异证明：`group()` 里把 `flag(..)` 换成字面 `true` ⇒ 关闭那一格红；把键名换掉 ⇒ 两格都
/// 找不到行（`row()` 直接 panic）。
#[test]
fn the_prefetch_row_shows_the_configured_value() {
    let key = unlucky_core::download::config::KEY_PREFETCH_VERSIONS;
    let (on_dir, on_env) = env_with("prefetch-on", serde_json::json!({}));
    let (off_dir, off_env) = env_with(
        "prefetch-off",
        serde_json::json!({ "download": { "prefetch_versions": false } }),
    );

    assert!(row(&group(&on_env), key).flag, "缺键 = 出厂 true");
    assert!(!row(&group(&off_env), key).flag, "文件里写 false 要如实画");

    std::fs::remove_dir_all(&on_dir).ok();
    std::fs::remove_dir_all(&off_dir).ok();
}

/// M735：CurseForge API Key 行只交**状态**，明文一个字符都不进 DTO（事件 / 日志面因此看不到它）。
///
/// 抓得住：① presenter 把 `text(env, key)` 的返回值塞进 `value_text` / `args` / prose（快照会进
/// `CoreEvent::SettingsChanged` → JSONL / 日志）；② 状态没跟着文件走（已配置仍画「未配置」）；
/// ③ 行被改成别的控件（掩码输入必须走 `Secret`，写回才不会经过可序列化的 `AppCommand`）。
/// 抓不住：iced 页面有没有真的把这一行画成密码框（那在 `pages/settings/download` 的用例与截图里）。
#[test]
fn the_curseforge_key_row_carries_state_but_never_the_value() {
    let key = unlucky_core::setting::keys::online::CURSEFORGE_API_KEY;
    let (empty_dir, empty_env) = env_with("cf-key-empty", serde_json::json!({}));
    let empty = group(&empty_env);
    let absent = row(&empty, key);
    assert_eq!(absent.control, SettingControl::Secret);
    assert!(!absent.flag, "没写过 ⇒ 未配置");
    assert!(absent.value_text.is_empty(), "值那一格恒空");
    assert_eq!(
        absent.description_key.as_deref(),
        Some(SettingRowView::CODE_CF_KEY_MISSING)
    );

    // 一串**取证用**的假 Key（不进任何真实数据根；用例结束即删目录）。
    let secret = "cf-settings-secret-9876";
    let (set_dir, set_env) = env_with(
        "cf-key-set",
        serde_json::json!({ "online": { "curseforge": { "api_key": secret } } }),
    );
    let configured = group(&set_env);
    let present = row(&configured, key);
    assert_eq!(present.control, SettingControl::Secret);
    assert!(present.flag, "文件里有值 ⇒ 已配置");
    assert!(present.value_text.is_empty(), "值那一格恒空");
    assert_eq!(
        present.description_key.as_deref(),
        Some(SettingRowView::CODE_CF_KEY_SAVED)
    );

    // **设置值不会进日志**：整组快照的 Debug / JSON（= `SettingsChanged` 的载荷）里没有明文。
    let debug = format!("{configured:?}");
    assert!(!debug.contains(secret), "快照 Debug 里出现了 Key 明文");
    let json = serde_json::to_string(&configured).expect("快照可序列化");
    assert!(
        !json.contains(secret),
        "快照 JSON 里出现了 Key 明文：{json}"
    );
    for item in &configured.rows {
        assert!(!item.value_text.contains(secret));
        assert!(!item.args.values().any(|value| value.contains(secret)));
        assert!(!item.label.contains(secret) && !item.description.contains(secret));
    }

    std::fs::remove_dir_all(&empty_dir).ok();
    std::fs::remove_dir_all(&set_dir).ok();
}

/// 一处上屏文本里不许有 CJK。
fn assert_no_cjk(text: &str, where_: &str) {
    if let Some(ch) = text.chars().find(|ch| is_cjk(*ch)) {
        panic!("{where_} 里还有中文「{ch}」：{text}");
    }
}
