//! 内容库宿主的守门测试（M109）：文件名穿越、日期切片、加载器枚举、失败分类。
//!
//! M317 之后 CF 的编码 / 退避 / JSON 方言都不在本目录了（它们随检索一起搬进 core：
//! `online::modrinth::encode` 与 `curseforge::retry`）；本文件只留 DTO 与宿主侧的判断。
//!
//! M683 把「依赖计划 → 失败/摘要码段」的用例分到 `tests/reasons.rs`（本文件加完断言已越
//! 400 行硬线；分卷口径与 `retry` / `retired_curseforge` 一致）。

use super::install::safe_file_name;
use super::sources::{date_part, failure_of};
use crate::dto::{ContentFailureKind, ContentKind};
use unlucky_core::addon::online::{
    DependencyFailure, DependencyPlan, FailureKind, OnlineError, OnlineErrorKind, PlannedNode,
    ResolveRequest, SkippedNode, VersionFile,
};

fn node(project: &str, file: &str, depth: u8, required_by: &[&str]) -> PlannedNode {
    PlannedNode {
        project: project.to_string(),
        requested_as: project.to_string(),
        version_id: format!("ver-{project}"),
        version_name: project.to_string(),
        version_number: "1.0".to_string(),
        file: VersionFile {
            url: format!("https://cdn.modrinth.com/data/{project}/1.0/{file}"),
            filename: file.to_string(),
            size: 1024,
            ..VersionFile::default()
        },
        depth,
        required_by: required_by
            .iter()
            .map(|parent| (*parent).to_string())
            .collect(),
    }
}

fn failure(
    project: &str,
    kind: FailureKind,
    cause: Option<OnlineErrorKind>,
    message: &str,
) -> DependencyFailure {
    DependencyFailure {
        requested_as: project.to_string(),
        required_by: vec!["AANobbMI".to_string()],
        depth: 1,
        kind,
        cause,
        message: message.to_string(),
    }
}

fn plan(
    failures: Vec<DependencyFailure>,
    nodes: Vec<PlannedNode>,
    skipped: Vec<SkippedNode>,
) -> DependencyPlan {
    DependencyPlan {
        request: ResolveRequest::single("sodium"),
        nodes,
        skipped,
        failures,
        truncated: Vec::new(),
        unresolved_required: Vec::new(),
    }
}

#[test]
fn file_names_never_carry_a_path() {
    // 抓得住：站点给的 `../../evil.jar` 落到实例目录之外（穿越）。
    assert_eq!(safe_file_name("sodium.jar"), "sodium.jar");
    assert_eq!(safe_file_name("../../evil.jar"), "evil.jar");
    assert_eq!(safe_file_name("mods\\jei.jar"), "jei.jar");
    assert_eq!(safe_file_name(".."), "download.bin");
    assert_eq!(safe_file_name(""), "download.bin");
}

#[test]
fn dates_are_sliced_not_guessed() {
    assert_eq!(date_part("2024-05-01T12:00:00Z"), "2024-05-01");
    assert_eq!(date_part("2024-05"), "2024-05");
    assert_eq!(date_part(""), "");
}

/// CF 的 `modLoader` 数字枚举（M317 起映射只有 core 一份：`CfLoader`）。
///
/// 抓得住：有人把 5/6 抄成 Quilt/NeoForge 之外的顺序，或把 Cauldron(2) 当成 Fabric ⇒ 红。
#[test]
fn curseforge_loader_ids_follow_the_official_enum() {
    use unlucky_core::addon::curseforge::CfLoader;
    let facet = |code: u32| CfLoader::parse(code).and_then(CfLoader::facet);
    assert_eq!(facet(1), Some("forge"));
    assert_eq!(facet(4), Some("fabric"));
    assert_eq!(facet(5), Some("quilt"));
    assert_eq!(facet(6), Some("neoforge"));
    assert_eq!(facet(2), None, "Cauldron 在 Modrinth 那边没有同名 facet");
    assert_eq!(facet(99), None);
}

#[test]
fn the_four_content_kinds_are_the_four_side_entries() {
    assert_eq!(
        ContentKind::ALL.map(ContentKind::slug),
        ["modpack", "mod", "resourcepack", "shader"]
    );
}

// ------------------------------------------------ M162：失败分类（core → DTO）

/// core 的 `OnlineErrorKind` → DTO 的 `ContentFailureKind`：**一一映射，不重新判**。
///
/// 「没联网」是单独一类：页面据此画离线态（说「检查网络」），而不是画「换个关键词」。
#[test]
fn core_errors_map_to_dto_failure_kinds() {
    let cases = [
        (OnlineErrorKind::NotConnected, ContentFailureKind::Offline),
        (OnlineErrorKind::NotFound, ContentFailureKind::NotFound),
        (OnlineErrorKind::Server, ContentFailureKind::Server),
        (
            OnlineErrorKind::Unsupported,
            ContentFailureKind::Unsupported,
        ),
        (OnlineErrorKind::Malformed, ContentFailureKind::Other),
        (OnlineErrorKind::Io, ContentFailureKind::Other),
        (OnlineErrorKind::Integrity, ContentFailureKind::Other),
    ];
    for (core, expected) in cases {
        let failure = failure_of(OnlineError::new(core, "x"));
        assert_eq!(failure.kind, expected, "{} 映射错了", core.as_str());
    }
    assert!(failure_of(OnlineError::offline("connect timed out")).is_offline());
    // 详情/版本列表的文案要带出 core 的原话（不是二次包装的「出错了」）
    assert_eq!(
        failure_of(OnlineError::offline("connect timed out")).detail,
        "connect timed out"
    );
}

/// M691：`reason` 装 core 的稳定码，**中文原话只在 `detail`**（日志 / 老事件回退）。
///
/// 变异证明：把 `failure_of` 退回 `ContentFailure::new(kind, message)`（不挂 reason）⇒ 第一条
/// 断言 red；把 `message` 塞进 `args` ⇒ 参数 ASCII 那条 red。
#[test]
fn content_failures_carry_the_core_code_not_a_chinese_argument() {
    use crate::dto::{ONLINE_NOT_FOUND_CODE, ONLINE_OFFLINE_CODE};

    let offline = failure_of(OnlineError::offline("connect timed out"));
    assert_eq!(
        offline
            .reason
            .as_deref()
            .and_then(|reason| reason.code.as_deref()),
        Some(ONLINE_OFFLINE_CODE),
        "没联网必须是自己的码，不能被别的类别顶替"
    );
    assert_eq!(
        offline.detail, "connect timed out",
        "原文仍是日志/回退用的 detail"
    );
    assert!(offline
        .reason
        .as_deref()
        .is_some_and(|reason| reason.args.is_empty()));

    let missing = failure_of(OnlineError::new(
        OnlineErrorKind::NotFound,
        "站点没有这个项目",
    ));
    assert_eq!(
        missing
            .reason
            .as_deref()
            .and_then(|reason| reason.code.as_deref()),
        Some(ONLINE_NOT_FOUND_CODE)
    );
}

// ------------------------------------------------ M186 r1：完成态进度

use super::install::finish;
use crate::dto::{InstallProgressView, InstallStage};

/// 扫目录只认文件、不认子目录（子目录不是 jar，混进来会让去重误判）。
#[test]
fn present_files_lists_only_files_in_the_target_directory() {
    let dir = std::env::temp_dir().join(format!("ull-m186-present-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("nested")).expect("建临时目录");
    std::fs::write(dir.join("sodium.jar"), b"x").expect("写文件");
    std::fs::write(dir.join("yacl.jar.disabled"), b"x").expect("写文件");
    let mut names: Vec<String> = super::plan::present_files(&dir)
        .into_iter()
        .map(|file| file.name)
        .collect();
    names.sort();
    assert_eq!(names, ["sodium.jar", "yacl.jar.disabled"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 完成态不许把进度倒回 `1/N`（r1 P2-3：这里曾写死 `files_done = 1`）。
#[test]
fn finishing_aligns_the_terminal_progress_with_the_total() {
    let mut progress = InstallProgressView {
        files_total: 3,
        files_done: 3,
        stage: InstallStage::Downloading,
        ..InstallProgressView::new()
    };
    finish(&mut progress);
    assert_eq!(progress.stage, InstallStage::Done);
    assert_eq!(progress.files_done, progress.files_total);
    assert_eq!(progress.ratio(), 1.0, "装完了条必须满");

    // 全部跳过（total = 0）时也不许变成 1/0
    let mut skipped_all = InstallProgressView {
        files_total: 0,
        ..InstallProgressView::new()
    };
    finish(&mut skipped_all);
    assert_eq!(skipped_all.files_done, 0);
    assert_eq!(skipped_all.stage, InstallStage::Done);
}

// M683：依赖计划的失败 / 摘要码段（分卷：本文件已贴 400 行硬线）
mod reasons;
// M191：「只重试这些」的名单与重试路径（按主题分卷，父文件已贴 400 行硬线）
mod retry;
// M317：CurseForge 接线的等价性用例 + 「旧实现真的退役了」的源码级守卫
mod retired_curseforge;
mod retired_curseforge_needles;
// M318：「有没有 Key」全仓只有一处判据 —— 三处说法（检索 / 页面 / 日志）不许分叉
mod key_source;

/// M691：CurseForge 的详情/版本列表未接通也走**键化原因**——`detail` 只剩码本身，
/// 中文句子只在目录里（prose 是认不出码时的回退，不再有上屏通道）。
#[test]
fn the_curseforge_detail_failure_is_keyed_not_a_chinese_detail() {
    use crate::dto::{
        ContentDetailRequest, ContentSource, CONTENT_FAILURE_CF_DETAIL_UNSUPPORTED_CODE,
    };

    let dir = std::env::temp_dir().join(format!("ull-cfdetail-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join(".ULL").join("config")).expect("建临时数据根");
    let env = crate::host::env::HostEnv::at_root(&dir);

    let request = ContentDetailRequest {
        project: "394468".to_string(),
        source: ContentSource::Curseforge,
        game_version: None,
        loader: None,
    };
    let failure = super::sources::detail(&env, &request).expect_err("CF 详情未接通");
    assert_eq!(failure.kind, ContentFailureKind::Unsupported, "分类不变");
    let reason = failure.reason.as_deref().expect("要挂 reason");
    assert_eq!(
        reason.code.as_deref(),
        Some(CONTENT_FAILURE_CF_DETAIL_UNSUPPORTED_CODE)
    );
    assert_eq!(
        failure.detail, CONTENT_FAILURE_CF_DETAIL_UNSUPPORTED_CODE,
        "detail 是机器串（日志/回退），不是中文原句"
    );
    assert!(failure.detail.is_ascii(), "{}", failure.detail);

    let _ = std::fs::remove_dir_all(&dir);
}
