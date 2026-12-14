//! M678：复制失败的**稳定码 + 参数**（从 `tests_duplicate.rs` 单列，守 400 行）。
//!
//! | 用例 | 抓得住 |
//! |---|---|
//! | `a_missing_version_manifest_carries_its_own_code_and_path` | 复制自己的句子 + `{path}` 参数 |
//! | `a_missing_version_dir_propagates_the_gate_code_without_a_prefix` | 闸门码直接透传（不再套「版本目录不可用…：」） |
//! | `a_failed_copy_receipt_is_a_keyed_reason_code` | 命令回执带 `key`（界面按目录现求），不是 text_only |

use crate::dto::{
    AppCommand, AppEvent, Backend, DUPLICATE_DISCOVERED_CODE, DUPLICATE_MANIFEST_MISSING_CODE,
    GATE_DIR_MISSING_CODE, INSTANCE_REASON_CODES,
};
use crate::toast::ToastKind;

use super::duplicate::{duplicate, no_injection};
use super::tests::{env_with_profile, temp_root};
use super::CoreHost;

// ------------------------------------------------------------ ⑧ M678：复制失败的稳定码

/// 版本清单缺失：走复制自己的句子（`instance.duplicate.manifest_missing`），参数带展示路径。
#[test]
fn a_missing_version_manifest_carries_its_own_code_and_path() {
    let root = temp_root("dup-manifest-missing");
    let env = env_with_profile(&root, "orig", true);
    let manifest = root.join(".minecraft/versions/1.20.1/1.20.1.json");
    std::fs::remove_file(&manifest).expect("删清单");
    let mut pass = no_injection;

    let failure = duplicate(&env, "orig", &mut pass).expect_err("清单不在必须取消复制");
    assert_eq!(
        failure.primary.code.as_deref(),
        Some(DUPLICATE_MANIFEST_MISSING_CODE)
    );
    let path = failure
        .primary
        .args
        .iter()
        .find(|(name, _)| name == "path")
        .expect("要有 {path}");
    assert!(path.1.ends_with("1.20.1.json"), "参数是展示路径：{path:?}");
}

/// 闸门失败直接透传 `GateError` 的码 + 参数（M678：不再套「版本目录不可用，已取消复制：」）。
#[test]
fn a_missing_version_dir_propagates_the_gate_code_without_a_prefix() {
    let root = temp_root("dup-gate-missing");
    let env = env_with_profile(&root, "orig", false);
    // 父目录在、目标版本目录不在 ⇒ 闸门的 `Missing`（`dir_missing`），不是父目录不可用。
    std::fs::create_dir_all(root.join(".minecraft/versions")).expect("versions");
    let mut pass = no_injection;

    let failure = duplicate(&env, "orig", &mut pass).expect_err("版本目录不在必须取消复制");
    assert_eq!(
        failure.primary.code.as_deref(),
        Some(GATE_DIR_MISSING_CODE),
        "外层中文前缀已删除：闸门自己的码直接上屏"
    );
    assert!(
        failure.primary.args.iter().any(|(name, _)| name == "path"),
        "闸门的参数原样透传：{:?}",
        failure.primary.args
    );
    assert!(failure.rollback.is_none(), "闸门在动盘之前，没有回滚");
}

/// **端到端**：命令失败的回执走 `key` 通道（由目录按语言现求），不是把稳定码当原文透传。
///
/// 渲染成中文的那一半在 app-iced（presenter 不依赖 i18n），见
/// `app/view/toast/gate_render.rs::a_duplicate_failure_is_drawn_as_chinese_not_the_stable_code`。
#[test]
fn a_failed_copy_receipt_is_a_keyed_reason_code() {
    let root = temp_root("dup-e2e-keyed");
    let env = env_with_profile(&root, "orig", true);
    let mut host = CoreHost::new(env);
    host.dispatch(AppCommand::DuplicateInstance(
        "ext-0123456789abcdef".to_string(),
    ));
    let events = host.drain_events();
    let toast = events
        .iter()
        .find_map(|event| match event {
            AppEvent::Toast(toast) if toast.kind == ToastKind::Error => Some(toast),
            _ => None,
        })
        .expect("复制失败必须有 Error 回执");
    assert_eq!(
        toast.key.as_deref(),
        Some(DUPLICATE_DISCOVERED_CODE),
        "回执带稳定码（key），界面按目录现求"
    );
    assert!(
        INSTANCE_REASON_CODES.contains(&DUPLICATE_DISCOVERED_CODE),
        "码必须登记在实例码表里（否则接线表 / 守卫夹具两处都会漏）"
    );
    assert!(toast.args.is_empty(), "这句没有参数");
}
