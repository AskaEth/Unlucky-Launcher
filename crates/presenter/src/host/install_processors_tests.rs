//! host/install_processors.rs 的单测（拆文件守 400 行上限）。
//!
//! 夹具在 [`super::fixture`]：这里只断言「计划怎么组」「找不到 Java 怎么说」
//! 「哪一步挂了怎么报」「进度文案长什么样」。
//!
//! M684：界面文案改成**稳定码 + args**，断言直接钉 `Reason.code` / `Reason.args` 与装日志的
//! 机器串；逐字中文由 app-iced 的 `toast/install_render.rs` 对照目录断言（这里是 presenter，
//! 没有 i18n 依赖）。

use std::path::PathBuf;

use unlucky_core::addon::loader::forge::InstallProfile;
use unlucky_core::addon::loader::processors::{ProcessorError, StepStatus};
use unlucky_core::addon::loader::LoaderKind as CoreLoaderKind;
use unlucky_core::download::DownloadErrorKind;
use unlucky_core::game::install::{FileFailure, FileOutcome, FileRole, FileStatus, InstallReport};
use unlucky_core::game::java::JavaRequirement;

use crate::dto::{
    Reason, INSTALL_JAVA_MISSING_CODE, INSTALL_LIBRARIES_FAILED_CODE,
    INSTALL_METADATA_MISSING_CODE, INSTALL_PROCESSORS_DONE_CODE, INSTALL_PROCESSORS_STEP_CODE,
    INSTALL_PROCESSORS_STEP_SKIPPED_CODE, PROCESSOR_FAILURE_FAILED_CODE,
    PROCESSOR_FAILURE_LIBRARY_CODE, PROCESSOR_FAILURE_PLAN_CODE,
};

use super::fixture::{input, installer, outcome, profile, Fake, Harness};
use super::stage;
use super::step_line;
use super::text::{diagnostic, java_missing, libraries_failed, step_reason};
use super::StageInput;

/// 取一条码段的参数（名字逐字匹配；缺了就 panic，测试里不静默）。
fn arg<'a>(reason: &'a Reason, name: &str) -> &'a str {
    reason
        .args
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
        .unwrap_or_else(|| panic!("缺参数 {{{name}}}：{reason:?}"))
}

#[test]
fn step_line_names_the_step_and_marks_the_outcome() {
    let executed = step_line(&outcome(StepStatus::Executed), 9);
    assert_eq!(
        executed,
        "installer 处理器 3/9：net.minecraftforge:installertools:1.3.0（1234 ms）"
    );
    let skipped = step_line(&outcome(StepStatus::Skipped), 9);
    assert!(skipped.contains("产物已就绪"), "{skipped}");
}

#[test]
fn step_reason_carries_index_label_and_elapsed() {
    let executed = step_reason(&outcome(StepStatus::Executed), 9);
    assert_eq!(executed.code.as_deref(), Some(INSTALL_PROCESSORS_STEP_CODE));
    assert_eq!(arg(&executed, "index"), "3");
    assert_eq!(arg(&executed, "total"), "9");
    assert_eq!(
        arg(&executed, "label"),
        "net.minecraftforge:installertools:1.3.0"
    );
    assert_eq!(arg(&executed, "ms"), "1234");

    let skipped = step_reason(&outcome(StepStatus::Skipped), 9);
    assert_eq!(
        skipped.code.as_deref(),
        Some(INSTALL_PROCESSORS_STEP_SKIPPED_CODE)
    );
    assert!(skipped.args.iter().all(|(name, _)| name != "ms"));
}

#[test]
fn diagnostic_reports_the_processor_code_and_neutral_args() {
    let failed = ProcessorError::failed("net.minecraftforge:installertools:1.3.0", "1", "boom")
        .with_hint("确认 Java 版本与磁盘权限");
    let reason = diagnostic(&failed);
    assert_eq!(reason.code.as_deref(), Some(PROCESSOR_FAILURE_FAILED_CODE));
    assert_eq!(
        arg(&reason, "library"),
        "net.minecraftforge:installertools:1.3.0"
    );
    assert_eq!(arg(&reason, "status"), "1");
    assert!(
        !reason.args.iter().any(|(name, _)| name == "message"),
        "中文说明不许进参数位：{reason:?}"
    );
    assert!(
        reason.args.iter().all(|(_, value)| !value.contains('退')),
        "参数值不许带 core 中文：{reason:?}"
    );
    assert!(reason.prose.contains("退出码 1"), "prose 仍是 Display 原文");

    let plan = diagnostic(&ProcessorError::plan("install profile 缺 `jar`"));
    assert_eq!(plan.code.as_deref(), Some(PROCESSOR_FAILURE_PLAN_CODE));
    assert!(plan.prose.contains("install profile"), "{plan:?}");

    let missing = ProcessorError::library_missing("jar 不在盘上").with_arg("library", "g:a:1");
    assert_eq!(
        diagnostic(&missing).code.as_deref(),
        Some(PROCESSOR_FAILURE_LIBRARY_CODE)
    );
}

#[test]
fn java_missing_points_at_the_java_page() {
    let managed = PathBuf::from("/tmp/.ULL/java");
    let reason = java_missing(&JavaRequirement::table(21, None), &managed);
    assert_eq!(reason.code.as_deref(), Some(INSTALL_JAVA_MISSING_CODE));
    assert_eq!(arg(&reason, "required"), "Java 21+");
    assert_eq!(arg(&reason, "managed"), managed.display().to_string());
}

#[test]
fn libraries_failed_lists_at_most_three() {
    let files: Vec<FileOutcome> = (0..4)
        .map(|index| FileOutcome {
            role: FileRole::Library,
            name: format!("lib{index}.jar"),
            dest: PathBuf::from(format!("lib{index}.jar")),
            status: FileStatus::Failed,
            bytes: 0,
            source: None,
            failure: Some(FileFailure {
                kind: DownloadErrorKind::Network,
                message: "连接超时".to_string(),
            }),
        })
        .collect();
    let report = InstallReport {
        files,
        version_json: None,
        manifest: None,
        warnings: Vec::new(),
    };
    let reason = libraries_failed(&report);
    assert_eq!(reason.code.as_deref(), Some(INSTALL_LIBRARIES_FAILED_CODE));
    assert_eq!(arg(&reason, "failed"), "4");
    assert_eq!(arg(&reason, "total"), "4");
    assert!(arg(&reason, "details").contains("lib0.jar"), "{reason:?}");
    assert_eq!(
        arg(&reason, "details"),
        "lib0.jar: network, lib1.jar: network, lib2.jar: network",
        "明细只写下载大类码，不写 core 中文原话"
    );
    assert!(
        !arg(&reason, "details").contains("连接超时"),
        "core 中文明细不许上屏：{reason:?}"
    );
    assert!(
        !arg(&reason, "details").contains("lib3.jar"),
        "最多列三条：{reason:?}"
    );
}

#[test]
fn stage_skips_when_the_version_json_is_already_there() {
    let h = Harness::new();
    let installer = installer();
    let profile = profile();
    let mut input = input(&profile, &installer);
    input.installed = true;
    let fake = Fake::new();
    let result = stage(&h.env, &h.engine, &input, &fake, &h.reporter(), &h.cancel);
    assert!(matches!(result, Ok(None)));
    assert!(fake.calls().is_empty(), "已装完就不该再动网络/Java");
    assert!(h.log().contains("跳过 installer processors"), "{}", h.log());
}

#[test]
fn stage_skips_an_empty_processor_list() {
    let h = Harness::new();
    let installer = installer();
    let profile = InstallProfile::default();
    let input = input(&profile, &installer);
    let fake = Fake::new();
    let result = stage(&h.env, &h.engine, &input, &fake, &h.reporter(), &h.cancel);
    assert!(matches!(result, Ok(None)), "没有 processor 就没这段");
    assert!(fake.calls().is_empty());
}

#[test]
fn stage_reports_missing_installer_metadata() {
    let h = Harness::new();
    let input = StageInput {
        kind: CoreLoaderKind::Forge,
        mc_version: "1.20.1",
        version_id: "1.20.1-forge-47.2.0",
        profile: None,
        installer: None,
        installed: false,
    };
    let fake = Fake::new();
    let err = stage(&h.env, &h.engine, &input, &fake, &h.reporter(), &h.cancel).unwrap_err();
    assert_eq!(err.code.as_deref(), Some(INSTALL_METADATA_MISSING_CODE));
    assert_eq!(arg(&err, "loader"), "Forge");
    assert_eq!(arg(&err, "version"), "1.20.1-forge-47.2.0");
    assert!(
        h.log().contains("失败：install.metadata_missing"),
        "{}",
        h.log()
    );
}

#[test]
fn stage_builds_the_command_line_from_the_install_profile() {
    let h = Harness::new();
    let installer = installer();
    let profile = profile();
    let input = input(&profile, &installer);
    let fake = Fake::new();
    let run = stage(&h.env, &h.engine, &input, &fake, &h.reporter(), &h.cancel)
        .expect("stage 成功")
        .expect("应当真的跑了 processors");
    assert_eq!(run.executed(), 1);
    let steps = fake.steps();
    assert_eq!(steps.len(), 1);
    let (index, label, args, classpath) = &steps[0];
    assert_eq!(*index, 1);
    assert_eq!(label, "net.minecraftforge:installertools:1.3.0");
    assert_eq!(args, &vec!["--task".to_string(), "MCP_DATA".to_string()]);
    assert_eq!(*classpath, 1, "jar 自己不在 -cp 里（拼命令行时才补）");
    assert_eq!(fake.calls(), vec!["libraries", "java", "run"]);
    let codes = h.reason_codes();
    assert!(
        codes
            .iter()
            .any(|code| code == INSTALL_PROCESSORS_STEP_CODE),
        "面板要看到当前处理器的码段：{codes:?}"
    );
    assert_eq!(
        codes.last().map(String::as_str),
        Some(INSTALL_PROCESSORS_DONE_CODE),
        "最后一条是「处理器完成、正在写清单」：{codes:?}"
    );
    assert!(
        h.log().contains("processors 完成：执行 1 步"),
        "{}",
        h.log()
    );
}

#[test]
fn stage_fails_loudly_without_a_usable_java() {
    let h = Harness::new();
    let installer = installer();
    let profile = profile();
    let input = input(&profile, &installer);
    let mut fake = Fake::new();
    fake.java = None;
    let err = stage(&h.env, &h.engine, &input, &fake, &h.reporter(), &h.cancel).unwrap_err();
    assert_eq!(err.code.as_deref(), Some(INSTALL_JAVA_MISSING_CODE));
    assert!(arg(&err, "required").contains("Java"), "{err:?}");
    assert!(arg(&err, "managed").contains("java"), "{err:?}");
    assert_eq!(
        fake.calls(),
        vec!["libraries", "java"],
        "没 Java 就不该起进程"
    );
    assert!(h.log().contains("失败："), "{}", h.log());
}

#[test]
fn stage_fails_loudly_when_a_processor_exits_nonzero() {
    let h = Harness::new();
    let installer = installer();
    let profile = profile();
    let input = input(&profile, &installer);
    let mut fake = Fake::new();
    fake.run_error = Some(ProcessorError::failed(
        "net.minecraftforge:installertools:1.3.0",
        "1",
        "java.lang.NoSuchMethodError",
    ));
    let err = stage(&h.env, &h.engine, &input, &fake, &h.reporter(), &h.cancel).unwrap_err();
    assert_eq!(err.code.as_deref(), Some(PROCESSOR_FAILURE_FAILED_CODE));
    assert_eq!(arg(&err, "status"), "1");
    assert!(
        !err.args.iter().any(|(name, _)| name == "message"),
        "中文说明不许进参数位：{err:?}"
    );
    assert!(err.prose.contains("NoSuchMethodError"), "{err:?}");
    let log = h.log();
    assert!(log.contains("失败："), "{log}");
    assert!(log.contains("NoSuchMethodError"), "日志要能回溯：{log}");
}

#[test]
fn stage_reports_incomplete_library_downloads() {
    let h = Harness::new();
    let installer = installer();
    let profile = profile();
    let input = input(&profile, &installer);
    let mut fake = Fake::new();
    fake.libraries_ok = false;
    let err = stage(&h.env, &h.engine, &input, &fake, &h.reporter(), &h.cancel).unwrap_err();
    assert_eq!(err.code.as_deref(), Some(INSTALL_LIBRARIES_FAILED_CODE));
    assert!(arg(&err, "details").contains("network"), "{err:?}");
    assert!(
        !arg(&err, "details").contains("连接超时"),
        "core 中文明细不许上屏：{err:?}"
    );
    assert_eq!(fake.calls(), vec!["libraries"], "库没下全就别去选 Java");
    let progress = h.meter.lock().expect("进度锁").progress.clone();
    assert!(progress.files_total >= 2, "依赖库要计入文件总数");
}
