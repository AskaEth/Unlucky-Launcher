//! M186 / M191 / M683：依赖计划的**失败清单与收口摘要**（从 `tests.rs` 拆出：那边加完逐句
//! 码段断言已 475 行，越过 400 行硬线）。
//!
//! 这组用例钉三件事：
//! 1. 两档失败（不兼容 / 取不到）各自成句、各自的条数；
//! 2. 每条句子的**稳定码 + 参数**（M683 起界面只读码段，`detail` 是日志用的机器串）；
//! 3. 可重试名单 / 已装入 / 跳过 / 不可解析前置都进了同一段码。

use super::super::plan::{failure_of_plan, summary};
use super::{failure, node, plan};
use crate::dto::{
    ContentFailureKind, CONTENT_INSTALL_ALREADY_INSTALLED_CODE,
    CONTENT_INSTALL_DEPENDENCY_LINE_CODE, CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE,
    CONTENT_INSTALL_FILE_CODE, CONTENT_INSTALL_INCOMPATIBLE_CODE, CONTENT_INSTALL_INSTALLED_CODE,
    CONTENT_INSTALL_INSTALLED_WITH_DEPS_CODE, CONTENT_INSTALL_RETRY_ONLY_CODE,
    CONTENT_INSTALL_SKIPPED_CODE, CONTENT_INSTALL_UNREACHABLE_CODE,
    CONTENT_INSTALL_UNRESOLVED_ITEM_CODE, CONTENT_INSTALL_UNRESOLVED_NOTE_CODE,
};
use unlucky_core::addon::online::{
    FailureKind, OnlineErrorKind, SkipReason, SkippedNode, UnresolvedRequired,
};

/// 全是「不兼容」时：说换版本/加载器，而不是「下载失败」，并且照样给重试名单。
#[test]
fn an_incompatible_only_plan_is_not_reported_as_a_download_failure() {
    let plan = plan(
        vec![failure(
            "P7dR8mSH",
            FailureKind::Incompatible,
            None,
            "没有匹配所选游戏版本/加载器（1.20.1 / fabric）的版本",
        )],
        vec![node("AANobbMI", "sodium.jar", 0, &[])],
        Vec::new(),
    );
    let failure = failure_of_plan(&plan, 0).expect("有失败就该给一条");
    // M191：「不兼容」有了自己的大类（以前借 `Unsupported`，与「缺密钥」共用一档）
    assert_eq!(failure.kind, ContentFailureKind::Incompatible);
    assert!(failure.kind.is_incompatible());
    assert!(!failure.is_offline());
    // M683：上屏的是码段，不是拼好的中文。主句按大类挑「换版本/加载器」那一句。
    let reason = failure.reason.as_ref().expect("内容安装失败必须带主句");
    assert_eq!(
        reason.code.as_deref(),
        Some(CONTENT_INSTALL_INCOMPATIBLE_CODE)
    );
    assert_eq!(reason.args, vec![("count".to_string(), "1".to_string())]);
    let codes: Vec<&str> = failure
        .reasons
        .iter()
        .filter_map(|reason| reason.code.as_deref())
        .collect();
    assert_eq!(
        codes,
        [
            CONTENT_INSTALL_INCOMPATIBLE_CODE,
            CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE,
            CONTENT_INSTALL_RETRY_ONLY_CODE
        ],
        "逐句码段：总数 + 每条失败 + 可重试"
    );
    // `detail` 是日志 / 老事件回退的机器串（码 + 参数），不再是中文拼句。
    assert!(failure.detail.contains(CONTENT_INSTALL_INCOMPATIBLE_CODE));
    assert!(
        !failure.detail.contains(CONTENT_INSTALL_UNREACHABLE_CODE),
        "两档不许混：{}",
        failure.detail
    );
}

/// 两档同时出现时：两段都写，大类按「用户接下来该做什么」选（查无此项 > 不兼容）。
#[test]
fn a_mixed_plan_keeps_both_buckets_and_picks_the_actionable_kind() {
    let plan = plan(
        vec![
            failure(
                "P7dR8mSH",
                FailureKind::Incompatible,
                None,
                "没有匹配的版本",
            ),
            failure(
                "1eAoo2KR",
                FailureKind::Unreachable,
                Some(OnlineErrorKind::NotFound),
                "取版本失败（online_not_found）：HTTP 404",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    let failure = failure_of_plan(&plan, 0).expect("有失败就该给一条");
    assert_eq!(failure.kind, ContentFailureKind::NotFound);
    // 主句按大类挑「先看网络 / 项目是否存在」那一句（不兼容那档不是用户下一步）。
    let reason = failure.reason.as_ref().expect("内容安装失败必须带主句");
    assert_eq!(
        reason.code.as_deref(),
        Some(CONTENT_INSTALL_UNREACHABLE_CODE)
    );
    assert_eq!(reason.args, vec![("count".to_string(), "1".to_string())]);
    let codes: Vec<&str> = failure
        .reasons
        .iter()
        .filter_map(|reason| reason.code.as_deref())
        .collect();
    assert_eq!(
        codes,
        [
            CONTENT_INSTALL_INCOMPATIBLE_CODE,
            CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE,
            CONTENT_INSTALL_UNREACHABLE_CODE,
            CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE,
            CONTENT_INSTALL_RETRY_ONLY_CODE
        ],
        "两档都写：各自的条数 + 各自的条目 + 可重试；条目按计划顺序"
    );
    // `detail` 是两段码段的机器串。
    assert!(failure.detail.contains(CONTENT_INSTALL_INCOMPATIBLE_CODE));
    assert!(failure.detail.contains(CONTENT_INSTALL_UNREACHABLE_CODE));
    assert!(failure.detail.contains(CONTENT_INSTALL_RETRY_ONLY_CODE));
}

/// 没网那一档：大类是离线（页面据此画「检查网络」而不是「换个关键词」）。
#[test]
fn an_offline_jump_wins_over_everything_else() {
    let plan = plan(
        vec![
            failure(
                "P7dR8mSH",
                FailureKind::Incompatible,
                None,
                "没有匹配的版本",
            ),
            failure(
                "1eAoo2KR",
                FailureKind::Unreachable,
                Some(OnlineErrorKind::NotConnected),
                "连不上 api.modrinth.com",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    let failure = failure_of_plan(&plan, 0).expect("有失败就该给一条");
    assert_eq!(failure.kind, ContentFailureKind::Offline);
    assert!(failure.is_offline());
}

/// 全装成的那句话要点出「含 N 个前置」与「跳过 M 个已存在」。
#[test]
fn the_success_message_counts_dependencies_and_skipped_files() {
    let plan = plan(
        Vec::new(),
        vec![
            node("AANobbMI", "sodium.jar", 0, &[]),
            node("P7dR8mSH", "fabric-api.jar", 1, &["AANobbMI"]),
        ],
        vec![SkippedNode {
            project: "1eAoo2KR".to_string(),
            requested_as: "1eAoo2KR".to_string(),
            file_name: "yacl.jar".to_string(),
            depth: 2,
            required_by: vec!["P7dR8mSH".to_string()],
            reason: SkipReason::AlreadyPresent,
        }],
    );
    assert!(failure_of_plan(&plan, 2).is_none());
    let installed = plan.nodes.clone();
    let message = summary(&plan, &installed);
    // M683：界面读的是逐句码段——总数 / 前置各一条；`detail` 是同一批码的机器串。
    assert!(message
        .detail
        .contains(CONTENT_INSTALL_INSTALLED_WITH_DEPS_CODE));
    assert!(message
        .detail
        .contains(CONTENT_INSTALL_DEPENDENCY_LINE_CODE));
    assert!(message.detail.contains(CONTENT_INSTALL_SKIPPED_CODE));
    let codes: Vec<&str> = message
        .reasons
        .iter()
        .filter_map(|reason| reason.code.as_deref())
        .collect();
    assert_eq!(
        codes,
        [
            CONTENT_INSTALL_INSTALLED_WITH_DEPS_CODE,
            CONTENT_INSTALL_FILE_CODE,
            CONTENT_INSTALL_DEPENDENCY_LINE_CODE,
            CONTENT_INSTALL_SKIPPED_CODE
        ]
    );
    assert_eq!(
        message.reasons[0].args,
        vec![
            ("count".to_string(), "2".to_string()),
            ("dependencies".to_string(), "1".to_string())
        ]
    );
    // 根文件与前置都要在摘要里（M683 r1：旧 `{names}` 是全量，不许静默丢掉根文件名）。
    assert_eq!(
        message.reasons[1].args,
        vec![("file".to_string(), "sodium.jar".to_string())],
        "根文件名必须有一行"
    );
    assert_eq!(
        message.reasons[2].args,
        vec![
            ("file".to_string(), "fabric-api.jar".to_string()),
            ("required_by".to_string(), "AANobbMI".to_string())
        ],
        "前置行保持原样"
    );
}

/// 下载阶段的失败也要带上下文：已装几个 + 缺的是谁的前置 + 可只重试谁。
#[test]
fn a_download_failure_keeps_the_already_installed_context() {
    let plan = plan(
        vec![failure(
            "P7dR8mSH",
            FailureKind::Unreachable,
            Some(OnlineErrorKind::NotConnected),
            "下载 fabric-api.jar 失败（online_not_connected）：连不上 cdn.modrinth.com",
        )],
        vec![node("AANobbMI", "sodium.jar", 0, &[])],
        Vec::new(),
    );
    let failure = failure_of_plan(&plan, 1).expect("有失败就该给一条");
    assert_eq!(failure.kind, ContentFailureKind::Offline);
    let reason = failure.reason.as_ref().expect("内容安装失败必须带主句");
    assert_eq!(
        reason.code.as_deref(),
        Some(CONTENT_INSTALL_UNREACHABLE_CODE)
    );
    let codes: Vec<&str> = failure
        .reasons
        .iter()
        .filter_map(|reason| reason.code.as_deref())
        .collect();
    assert_eq!(
        codes,
        [
            CONTENT_INSTALL_UNREACHABLE_CODE,
            CONTENT_INSTALL_DESCRIBE_REQUIRED_CODE,
            CONTENT_INSTALL_ALREADY_INSTALLED_CODE,
            CONTENT_INSTALL_RETRY_ONLY_CODE
        ],
        "已下好的不回滚：条数、条目、已装入、可重试各一句"
    );
    assert_eq!(
        failure.reasons[2].args,
        vec![("count".to_string(), "1".to_string())]
    );
    // `detail` 是同一批码的机器串。
    assert!(failure.detail.contains(CONTENT_INSTALL_UNREACHABLE_CODE));
    assert!(failure
        .detail
        .contains(CONTENT_INSTALL_ALREADY_INSTALLED_CODE));
    assert!(failure.detail.contains(CONTENT_INSTALL_RETRY_ONLY_CODE));
}

/// 只有版本 id、没有项目 id 的必备前置：既装不了，也不许静默吞掉。
#[test]
fn a_required_dependency_without_a_project_id_is_reported() {
    let mut plan = plan(
        Vec::new(),
        vec![node("AANobbMI", "sodium.jar", 0, &[])],
        Vec::new(),
    );
    plan.unresolved_required = vec![UnresolvedRequired {
        parent: "AANobbMI".to_string(),
        version_id: Some("ver-embedded".to_string()),
        file_name: Some("embedded-lib.jar".to_string()),
    }];
    let installed = plan.nodes.clone();
    let message = summary(&plan, &installed);
    assert!(message
        .detail
        .contains(CONTENT_INSTALL_UNRESOLVED_NOTE_CODE));
    assert!(message
        .detail
        .contains(CONTENT_INSTALL_UNRESOLVED_ITEM_CODE));
    let codes: Vec<&str> = message
        .reasons
        .iter()
        .filter_map(|reason| reason.code.as_deref())
        .collect();
    assert_eq!(
        codes,
        [
            CONTENT_INSTALL_INSTALLED_CODE,
            CONTENT_INSTALL_FILE_CODE,
            CONTENT_INSTALL_UNRESOLVED_NOTE_CODE,
            CONTENT_INSTALL_UNRESOLVED_ITEM_CODE
        ],
        "落盘 + 根文件名 + 不可解析的总数 + 逐条"
    );
    assert_eq!(
        message.reasons[1].args,
        vec![("file".to_string(), "sodium.jar".to_string())]
    );
    assert_eq!(
        message.reasons[3].args,
        vec![
            ("what".to_string(), "ver-embedded".to_string()),
            ("parent".to_string(), "AANobbMI".to_string())
        ]
    );
}
