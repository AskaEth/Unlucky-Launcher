//! M676：`GateError` / `RemoveProfileError` 的**稳定码 + 参数**判据。
//!
//! 中文句子的逐字渲染在 app-iced（`view/toast/gate_render.rs`）——presenter 不依赖 i18n。这里只
//! 断言两件这里能负责的事：
//!
//! 1. 每个构造点给出的码是预期的那条（漏改 / 改错码当场红）；
//! 2. `args` 的名字与目录模板逐字相同，值是该构造点手里的原文（路径 / io 错误 / id）。
//!
//! **没覆盖到的构造点**（运行环境造不出来，不是没映射）：`GATE_METADATA_FAILED_CODE` 只在
//! `symlink_metadata` 返回非 `NotFound` 错误时走到；本机（Windows）没有稳定的方式造这种错误。
//! 它的映射在 `gates.rs::gated_new_child` 里，逐行可见。

use crate::dto::{
    DELETE_PROFILES_READ_FAILED_AFTER_DIR_CODE, DELETE_PROFILES_READ_FAILED_CODE,
    DELETE_PROFILES_WRITE_FAILED_AFTER_DIR_CODE, DELETE_PROFILES_WRITE_FAILED_CODE,
    GATE_ALREADY_EXISTS_CODE, GATE_BAD_SEGMENT_CODE, GATE_DIR_MISSING_CODE,
    GATE_NOT_DIRECTORY_CODE, GATE_NOT_IN_SNAPSHOT_CODE, GATE_PARENT_UNAVAILABLE_CODE,
    GATE_PROFILES_UNREADABLE_COPY_CODE, GATE_PROFILES_UNREADABLE_DELETE_CODE, GATE_STALE_CODE,
    GATE_SYMLINK_CODE, INSTANCE_PATH_MISSING_CODE,
};

use super::gates::{
    find_instance, game_of_instance, gated_child, gated_new_child, instance_in_snapshot, GateError,
};
use super::sharing::{profiles_or_refuse, profiles_or_refuse_for, remove_profile, ProfilesAction};
use super::tests::{env_with_one_profile, make_dir_link, temp_root};

fn code_of(result: Result<impl std::fmt::Debug, GateError>) -> &'static str {
    match result {
        Err(error) => error.code(),
        Ok(value) => panic!("应当失败，实际成功：{value:?}"),
    }
}

fn args_of(result: Result<impl std::fmt::Debug, GateError>) -> Vec<(String, String)> {
    match result {
        Err(error) => error.args(),
        Ok(value) => panic!("应当失败，实际成功：{value:?}"),
    }
}

#[test]
fn a_bad_segment_carries_the_debug_quoted_name() {
    let root = temp_root("reason-segment");
    let versions = root.join("versions");
    std::fs::create_dir_all(&versions).expect("versions");

    let result = gated_child(&versions, "../escape");
    assert_eq!(code_of(result), GATE_BAD_SEGMENT_CODE);
    let args = args_of(gated_child(&versions, "../escape"));
    assert_eq!(
        args,
        vec![("name".to_string(), "\"../escape\"".to_string())],
        "参数要与改前的 `{{name:?}}` 逐字一致（自带引号）"
    );
}

#[test]
fn a_missing_parent_and_a_missing_target_use_different_codes() {
    let root = temp_root("reason-missing");
    let missing_parent = root.join("no-such-parent");
    match gated_child(&missing_parent, "x") {
        Err(error) => {
            assert_eq!(error.code(), GATE_PARENT_UNAVAILABLE_CODE);
            assert!(
                matches!(&error, GateError::Missing(_)),
                "父目录不存在算 Missing"
            );
            let args = error.args();
            assert_eq!(args[0].0, "path");
            assert_eq!(args[1].0, "reason");
        }
        Ok(value) => panic!("父目录不存在必须失败：{value:?}"),
    }

    let versions = root.join("versions");
    std::fs::create_dir_all(&versions).expect("versions");
    match gated_child(&versions, "absent") {
        Err(error) => {
            assert_eq!(error.code(), GATE_DIR_MISSING_CODE);
            assert!(matches!(&error, GateError::Missing(_)));
            let args = error.args();
            assert!(args[0].1.ends_with("absent"), "参数要带目标路径：{args:?}");
        }
        Ok(value) => panic!("目标不存在必须失败：{value:?}"),
    }
}

/// M730：父路径只有不可见字符 ⇒ 清洗后为空 ⇒ 换缺参码，且 `prose` 仍是原码。
#[test]
fn an_invisible_parent_path_switches_to_the_missing_path_code() {
    let error = gated_child(std::path::Path::new("\u{202e}"), "x")
        .expect_err("只有不可见字符的父路径必须失败");
    assert_eq!(error.code(), INSTANCE_PATH_MISSING_CODE);
    assert!(
        error.args().is_empty(),
        "缺参码不再输出 path：{:?}",
        error.args()
    );
    let reason = error.reason();
    assert_eq!(
        reason.code.as_deref(),
        Some(INSTANCE_PATH_MISSING_CODE),
        "code 与 reason.code 同源"
    );
    assert_eq!(reason.prose, GATE_PARENT_UNAVAILABLE_CODE, "prose 仍是原码");
}

#[test]
fn a_symlinked_target_is_refused_with_its_own_code() {
    let root = temp_root("reason-link");
    let versions = root.join("versions");
    let outside = root.join("outside/1.20.1");
    std::fs::create_dir_all(&versions).expect("versions");
    std::fs::create_dir_all(&outside).expect("outside");
    if make_dir_link(&outside, &versions.join("1.20.1")).is_err() {
        eprintln!("跳过符号链接码：这台机器不允许创建目录符号链接（需要开发者模式 / 管理员）");
        return;
    }
    let result = gated_child(&versions, "1.20.1");
    assert_eq!(code_of(result), GATE_SYMLINK_CODE);
    let args = args_of(gated_child(&versions, "1.20.1"));
    assert_eq!(args[0].0, "path");
    assert!(args[0].1.ends_with("1.20.1"), "参数要带链接路径：{args:?}");
}

#[test]
fn a_file_where_a_directory_belongs_is_refused_with_its_own_code() {
    let root = temp_root("reason-file");
    let versions = root.join("versions");
    std::fs::create_dir_all(&versions).expect("versions");
    std::fs::write(versions.join("1.20.1"), "not a directory").expect("文件");

    let result = gated_child(&versions, "1.20.1");
    assert_eq!(code_of(result), GATE_NOT_DIRECTORY_CODE);
    let args = args_of(gated_child(&versions, "1.20.1"));
    assert_eq!(args[0].0, "path");
}

#[test]
fn a_pending_copy_target_that_already_exists_is_refused() {
    let root = temp_root("reason-exists");
    let versions = root.join("versions");
    std::fs::create_dir_all(versions.join("1.20.1-copy")).expect("versions");

    let result = gated_new_child(&versions, "1.20.1-copy");
    assert_eq!(code_of(result), GATE_ALREADY_EXISTS_CODE);
    let args = args_of(gated_new_child(&versions, "1.20.1-copy"));
    assert_eq!(args[0].0, "path");
}

#[test]
fn snapshot_misses_are_stale_or_not_in_snapshot() {
    let root = temp_root("reason-snapshot");
    let env = env_with_one_profile(&root, "here");
    let snapshot = super::super::game::instances(&env);

    match instance_in_snapshot(&env, &snapshot, "gone") {
        Err(error) => {
            assert_eq!(error.code(), GATE_STALE_CODE);
            assert!(matches!(&error, GateError::Stale(_)));
            assert_eq!(error.args(), vec![("id".to_string(), "gone".to_string())]);
        }
        Ok(value) => panic!("快照非空且没有这条 ⇒ 必须 Stale：{value:?}"),
    }

    // 空快照退回全根扫描；扫描也找不到 ⇒ `find_instance` 的那条码。
    let empty: &[crate::dto::InstanceSummary] = &[];
    match instance_in_snapshot(&env, empty, "gone") {
        Err(error) => assert_eq!(error.code(), GATE_NOT_IN_SNAPSHOT_CODE),
        Ok(value) => panic!("全根扫描也找不到 ⇒ 必须失败：{value:?}"),
    }
    assert_eq!(
        code_of(find_instance(&env, "gone")),
        GATE_NOT_IN_SNAPSHOT_CODE
    );
}

/// **M679**：`game_of_instance` 的复核失败**透传** `Scan::locate` 的三段，不套外层前缀。
///
/// 中文逐字（「实例 `demo` 已不在实例清单里…」）由 app-iced 的
/// `view/toast/host_render.rs::a_refusal_is_drawn_as_chinese_not_the_stable_code` 对**同一个码**
/// 钉住；这里钉的是「透传的确实是那一个码 + 那一个参数」（presenter 不依赖 i18n，渲染不了中文）。
#[test]
fn a_stale_recheck_reason_is_passed_through_not_wrapped() {
    let root = temp_root("reason-locate-passthrough");
    let env = env_with_one_profile(&root, "demo");
    let snapshot = super::super::game::instances(&env);
    let tile = snapshot
        .iter()
        .find(|instance| instance.id == "demo")
        .cloned()
        .expect("夹具里必须有这条档案");
    // 快照之后盘面变了：档案被删（列表过期）
    std::fs::remove_file(root.join(".ULL/config/profiles.json")).expect("删档案清单");

    let error = game_of_instance(&env, &tile).expect_err("盘上没了 ⇒ 必须拒绝");
    assert!(
        matches!(error, GateError::StaleReason(_)),
        "复核失败要走透传变体（Stale 语义 + 原始 Reason）：{error:?}"
    );
    assert_eq!(error.code(), crate::dto::LAUNCH_INSTANCE_GONE_CODE);
    assert_eq!(
        error.args(),
        vec![("name".to_string(), "One".to_string())],
        "定位信息（实例名，不是 id）必须原样透传"
    );
    let reason = error.reason();
    assert_eq!(
        reason.code.as_deref(),
        Some(crate::dto::LAUNCH_INSTANCE_GONE_CODE)
    );
    assert!(
        !reason.args.iter().any(|(name, _)| name == "reason"),
        "不许再套一层 `{{reason}}` 外壳：{}",
        reason.args.len()
    );
}

#[test]
fn profiles_read_failures_carry_the_action_specific_code() {
    let root = temp_root("reason-profiles");
    let env = env_with_one_profile(&root, "broken");
    std::fs::write(root.join(".ULL/config/profiles.json"), b"not json").expect("破坏清单");

    match profiles_or_refuse(&env) {
        Err(error) => {
            assert_eq!(error.code(), GATE_PROFILES_UNREADABLE_DELETE_CODE);
            let args = error.args();
            assert_eq!(args[0].0, "reason");
            assert!(!args[0].1.is_empty(), "要带 core 的语言中立原因");
        }
        Ok(_) => panic!("坏清单必须拒绝"),
    }

    match profiles_or_refuse_for(&env, ProfilesAction::Copy) {
        Err(error) => assert_eq!(error.code(), GATE_PROFILES_UNREADABLE_COPY_CODE),
        Ok(_) => panic!("坏清单必须拒绝（复制）"),
    }
}

#[test]
fn remove_profile_read_failures_have_plain_and_after_dir_forms() {
    let root = temp_root("reason-remove");
    let env = env_with_one_profile(&root, "broken");
    std::fs::write(root.join(".ULL/config/profiles.json"), b"not json").expect("破坏清单");

    let failure = remove_profile(&env, "broken").expect_err("坏清单必须失败");
    let plain = failure.reason();
    assert_eq!(
        plain.code.as_deref(),
        Some(DELETE_PROFILES_READ_FAILED_CODE)
    );
    assert_eq!(plain.args[0].0, "reason");
    let after = failure.reason_after_dir_removal();
    assert_eq!(
        after.code.as_deref(),
        Some(DELETE_PROFILES_READ_FAILED_AFTER_DIR_CODE)
    );
    assert_eq!(after.args[0].0, "reason");
}

#[test]
fn remove_profile_write_failures_have_plain_and_after_dir_forms() {
    // 写失败运行环境不易造（原子写在只读 / ACL 上的行为因平台而异）；这里直接验两档码的选择。
    let failure = super::sharing::RemoveProfileError::Write(Some("disk full".to_string()));
    assert_eq!(
        failure.reason().code.as_deref(),
        Some(DELETE_PROFILES_WRITE_FAILED_CODE)
    );
    assert_eq!(
        failure.reason_after_dir_removal().code.as_deref(),
        Some(DELETE_PROFILES_WRITE_FAILED_AFTER_DIR_CODE)
    );
}

#[test]
fn a_failure_reason_keeps_code_and_args_and_uses_the_code_as_prose_fallback() {
    let root = temp_root("reason-dto");
    let versions = root.join("versions");
    std::fs::create_dir_all(&versions).expect("versions");

    let error = gated_child(&versions, "..").expect_err("必须拒绝");
    let reason = error.reason();
    assert_eq!(reason.code.as_deref(), Some(GATE_BAD_SEGMENT_CODE));
    assert_eq!(reason.prose, GATE_BAD_SEGMENT_CODE, "兜底 prose 落码本身");
    assert_eq!(
        reason.args,
        vec![("name".to_string(), "\"..\"".to_string())]
    );
}
