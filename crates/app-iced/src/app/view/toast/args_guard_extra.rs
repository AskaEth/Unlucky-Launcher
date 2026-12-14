//! 守卫 A 的判据与正反例（从 `args_guard.rs` 拆出守 400 行；M678 复制码加进来后越线）。
//!
//! 夹具表 [`FIXTURES`] 与用户数据白名单 [`USER_DATA_ARGS`] 仍在父模块；本文件只留 `has_cjk` /
//! `violations` 与正反例，集合相等与白名单契约用例见 `args_guard_extra_coverage`。

use unlucky_core::launch::crash_bundle::BundleError;
use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::{
    ADOPT_ERROR_CODES, ADOPT_PROBLEM_CODES, CONTENT_FAILURE_REASON_CODES,
    CONTENT_INSTALL_REASON_CODES, HOST_REASON_CODES, IMPORT_FATAL_REASON_CODES,
    IMPORT_ISSUE_REASON_CODES, INSTALL_FAILURE_CODES, INSTALL_REASON_CODES, INSTANCE_REASON_CODES,
    JAVA_ATTEMPT_CODES, JAVA_ERROR_CODES, LAUNCH_ARGS_REASON_CODES, LAUNCH_FAILURE_CORE_CODES,
    LAUNCH_FAILURE_IDENTITY_BRANCH_CODES, LAUNCH_FAILURE_REASON_CODES, MODS_COLLISION_CODE,
    MODS_DIR_UNUSABLE_CODE, MODS_ERROR_CODES, PROCESSOR_FAILURE_CODES, SAVES_DIR_REASON_CODES,
    SAVES_REASON_CODES, SAVES_WRITE_REASON_CODES, SETTINGS_REASON_CODES, STARTUP_NET_REASON_CODES,
    UPDATE_FAILURE_CODES, UPDATE_KEY_MISSING_CODE, UPDATE_PATH_MISSING_CODE,
    UPDATE_URL_MISSING_CODE, UPDATE_VERSION_MISSING_CODE, VERSIONS_REASON_CODES,
};
use unlucky_presenter::toast::{
    CODES, DELETED_CODE, LOADER_VERSIONS_FAILED_CODE, VERSION_LIST_FAILED_CODE,
};
// M691：内容页检索 / 详情失败的夹具（17 条码）；声明留在本文件，`tests.rs` 已贴线。
#[path = "args_guard_content_failure.rs"]
mod args_guard_content_failure;
// M692：整合包导入告警 / 致命失败的夹具（18 条码）。
#[path = "args_guard_pack_import.rs"]
mod args_guard_pack_import;
// K6c：诊断包导出失败四码 + 两个缺参码的夹具（`args_guard.rs` 已贴 400 行）。
#[path = "args_guard_crash_bundle.rs"]
mod args_guard_crash_bundle;
// K6a：启动失败链 core 稳定码 + 身份五分支的夹具（28 条）。
#[path = "args_guard_launch_core.rs"]
mod args_guard_launch_core;
// K6b：自更新失败 17 条码的夹具（`args_guard.rs` 已贴 400 行）。
#[path = "args_guard_update.rs"]
mod args_guard_update;
// K7：Java / Termux 失败码的夹具（6 类 + 4 结局）。
#[path = "args_guard_java.rs"]
mod args_guard_java;
// K8 + M711：导入已有版本失败码的夹具（12 条问题码 + 11 条失败码 + 2 条缺参码）。
#[path = "args_guard_adopt.rs"]
mod args_guard_adopt;
// M707 + M711：本地 Mod 读写失败 8 码 + 存档目录原因 2 码的夹具。
#[path = "args_guard_mods_saves.rs"]
mod args_guard_mods_saves;
// K8：安装错误 6 码 + installer 处理器错误 6 码的夹具。
#[path = "args_guard_install_failure.rs"]
mod args_guard_install_failure;
// M710：码集合覆盖 / 接线表用例单开（本文件贴 400 行）。
#[path = "args_guard_extra_coverage.rs"]
mod args_guard_extra_coverage;

pub(super) use self::args_guard_adopt::ADOPT_FIXTURES;
use self::args_guard_content_failure::CONTENT_FAILURE_FIXTURES;
use self::args_guard_crash_bundle::CRASH_BUNDLE_FIXTURES;
pub(super) use self::args_guard_install_failure::INSTALL_FAILURE_FIXTURES;
pub(super) use self::args_guard_java::JAVA_FIXTURES;
pub(super) use self::args_guard_launch_core::LAUNCH_CORE_FIXTURES;
pub(super) use self::args_guard_mods_saves::MODS_SAVES_FIXTURES;
use self::args_guard_pack_import::PACK_IMPORT_FIXTURES;
pub(super) use self::args_guard_update::UPDATE_FIXTURES;
use super::args_guard::{FIXTURES, USER_DATA_ARGS};
use super::args_guard_content::CONTENT_FIXTURES;
use super::args_guard_install::INSTALL_FIXTURES;
use super::args_guard_launch::LAUNCH_FIXTURES;
use super::args_guard_m690::M690_FIXTURES;
use super::args_guard_settings::SETTINGS_FIXTURES;
use super::args_guard_versions::VERSIONS_FIXTURES;
use super::keys;

/// 是否 CJK 字符。码位区间逐位抄自 `unlucky_i18n::bridge::is_cjk` /
/// `crates/presenter/tests/view_cjk.rs` / `packaging/check_cjk_literals.py`：四处要一起改。
fn has_cjk(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF))
}

/// 把一份夹具按上面三条判据过一遍，返回所有违规（空 = 绿）。抽成纯函数是为了让正反例走**同一条**
/// 判据：反例红就是主用例红，不是另写一套。
fn violations(fixtures: &[(&str, &[(&str, &str)])]) -> Vec<String> {
    let mut out = Vec::new();
    for (code, args) in fixtures {
        let Some(key) = keys::of(code) else {
            out.push(format!("{code}: 接线表里没有这条码，整句会退回画码本身"));
            continue;
        };
        let mut neutral: Vec<(&str, &str)> = Vec::with_capacity(args.len());
        for (name, value) in *args {
            if USER_DATA_ARGS.contains(name) {
                neutral.push((*name, "user-data"));
            } else {
                if has_cjk(value) {
                    out.push(format!("{code}: 诊断参数 {{{name}}} 含 CJK：{value:?}"));
                }
                neutral.push((*name, *value));
            }
        }
        let rendered = Catalog::of(Lang::En).render(key, &neutral);
        if has_cjk(&rendered) {
            out.push(format!("{code}: 英文渲染仍含 CJK：{rendered:?}"));
        }
        if rendered.contains('{') {
            out.push(format!("{code}: 夹具没填全占位符：{rendered:?}"));
        }
    }
    out
}

#[test]
fn every_presenter_code_renders_english_without_chinese_diagnostic_args() {
    let fixtures: Vec<(&str, &[(&str, &str)])> = FIXTURES
        .iter()
        .chain(LAUNCH_FIXTURES.iter())
        .chain(CONTENT_FIXTURES.iter())
        .chain(CONTENT_FAILURE_FIXTURES.iter())
        .chain(INSTALL_FIXTURES.iter())
        .chain(SETTINGS_FIXTURES.iter())
        .chain(VERSIONS_FIXTURES.iter())
        .chain(M690_FIXTURES.iter())
        .chain(PACK_IMPORT_FIXTURES.iter())
        .chain(CRASH_BUNDLE_FIXTURES.iter())
        .chain(LAUNCH_CORE_FIXTURES.iter())
        .chain(UPDATE_FIXTURES.iter())
        .chain(JAVA_FIXTURES.iter())
        .chain(ADOPT_FIXTURES.iter())
        .chain(MODS_SAVES_FIXTURES.iter())
        .chain(INSTALL_FAILURE_FIXTURES.iter())
        .copied()
        .collect();
    let mut fixture_codes: Vec<&str> = fixtures.iter().map(|(code, _)| *code).collect();
    let mut expected: Vec<&str> = CODES
        .iter()
        .chain(INSTANCE_REASON_CODES)
        .chain(HOST_REASON_CODES)
        .chain(LAUNCH_FAILURE_REASON_CODES)
        .chain(CONTENT_FAILURE_REASON_CODES)
        .chain(CONTENT_INSTALL_REASON_CODES)
        .chain(INSTALL_REASON_CODES)
        .chain(SETTINGS_REASON_CODES)
        .chain(VERSIONS_REASON_CODES)
        .chain(STARTUP_NET_REASON_CODES)
        .chain(LAUNCH_ARGS_REASON_CODES)
        .chain(SAVES_REASON_CODES)
        .chain(IMPORT_ISSUE_REASON_CODES)
        .chain(IMPORT_FATAL_REASON_CODES)
        // K6a：启动失败链的 core 码与身份五分支同样进这把守卫。
        .chain(LAUNCH_FAILURE_CORE_CODES)
        .chain(LAUNCH_FAILURE_IDENTITY_BRANCH_CODES)
        // K6b：自更新失败的 17 条码 + M712 / M714 的四个缺参码同样进这把守卫。
        .chain(UPDATE_FAILURE_CODES)
        .chain(
            [
                UPDATE_PATH_MISSING_CODE,
                UPDATE_VERSION_MISSING_CODE,
                UPDATE_URL_MISSING_CODE,
                UPDATE_KEY_MISSING_CODE,
            ]
            .iter(),
        )
        // K6c：诊断包导出失败（core 的 `BundleError` 码同样进这把守卫）。
        .chain(BundleError::ALL_CODES)
        // K7：Java / Termux 失败码（6 类 + 4 结局）。
        .chain(JAVA_ERROR_CODES)
        .chain(JAVA_ATTEMPT_CODES)
        // K8 + M711：导入已有版本失败的 25 条码（含两条缺参码）。
        .chain(ADOPT_PROBLEM_CODES)
        .chain(ADOPT_ERROR_CODES)
        // M707 + M711：Mod 读写失败 8 码 + 存档目录原因 2 码。
        .chain(MODS_ERROR_CODES)
        .chain(SAVES_DIR_REASON_CODES).chain(SAVES_WRITE_REASON_CODES)
        .chain(INSTALL_FAILURE_CODES.iter().chain(PROCESSOR_FAILURE_CODES))
        .copied()
        .collect();
    fixture_codes.sort_unstable();
    expected.sort_unstable();
    assert_eq!(
        fixture_codes, expected,
        "夹具必须逐码覆盖 `toast::CODES` ∪ `dto::INSTANCE_REASON_CODES` ∪ `dto::HOST_REASON_CODES` ∪ `dto::LAUNCH_FAILURE_REASON_CODES` ∪ `dto::CONTENT_FAILURE_REASON_CODES` ∪ `dto::CONTENT_INSTALL_REASON_CODES` ∪ `dto::INSTALL_REASON_CODES` ∪ `dto::SETTINGS_REASON_CODES` ∪ `dto::VERSIONS_REASON_CODES` ∪ `dto::STARTUP_NET_REASON_CODES` ∪ `dto::LAUNCH_ARGS_REASON_CODES` ∪ `dto::SAVES_REASON_CODES` ∪ core `BundleError::ALL_CODES`（新增码先给夹具，再谈接线）"
    );

    let found = violations(&fixtures);
    assert!(found.is_empty(), "守卫 A 红了：\n{}", found.join("\n"));
}

/// **反例①**：往 `{reason}` 里塞中文 ⇒ 守卫必须红。
///
/// 这是 M674 盘点里的现成现场（`ToastVersionListFailed` 一类码的 `{reason}` 里仍是中文）。M686 之后
/// 两条码都是**兜底**（类别映射不到时才用），`{reason}` 收 core 的稳定码；谁把它改回中文（夹具跟着
/// 生产一起改），这条就红——这是本单的核心回退面。
///
/// 夹具原文：`(VERSION_LIST_FAILED_CODE, &[("reason", "网络不可用")])` 与
/// `(LOADER_VERSIONS_FAILED_CODE, &[("kind", "Fabric"), ("reason", "网络不可用")])`。
#[test]
fn a_chinese_reason_is_a_violation() {
    let fixture: &[(&str, &[(&str, &str)])] = &[
        (VERSION_LIST_FAILED_CODE, &[("reason", "网络不可用")]),
        (
            LOADER_VERSIONS_FAILED_CODE,
            &[("kind", "Fabric"), ("reason", "网络不可用")],
        ),
        // M692：导入码同样不许把 core 中文塞进诊断参数（模板里没有 `{reason}` 也算违规——
        // 判据看的是参数值，不是模板用没用到它）。
        (
            unlucky_presenter::dto::IMPORT_INSTANCE_BINDING_FAILED_CODE,
            &[("reason", "网络不可用")],
        ),
    ];
    let found = violations(fixture);
    for code in [
        VERSION_LIST_FAILED_CODE,
        LOADER_VERSIONS_FAILED_CODE,
        unlucky_presenter::dto::IMPORT_INSTANCE_BINDING_FAILED_CODE,
    ] {
        assert!(
            found.iter().any(|item| item.contains(code)
                && item.contains("{reason}")
                && item.contains("网络不可用")),
            "把中文塞进 `{code}` 的 `{{reason}}` 必须被点名判红，实际 {found:?}"
        );
    }
}

/// **反例②**：`{name}` 装的是用户数据（实例名可以是中文）⇒ 必须绿。
///
/// 夹具原文：`(DELETED_CODE, &[("name", "我的世界")])`。它证明白名单边界：
/// 同一个 CJK 值在 `name` 里是合法的、在 `reason` 里是 bug。
#[test]
fn a_chinese_instance_name_is_not_a_violation() {
    let fixture: &[(&str, &[(&str, &str)])] = &[(DELETED_CODE, &[("name", "我的世界")])];
    assert_eq!(
        violations(fixture),
        Vec::<String>::new(),
        "用户数据参数 `{{name}}` 写中文必须绿（白名单边界）"
    );
}

/// **M707 反例①**：模组文件名 / 路径是用户数据 ⇒ 中文必须绿。
///
/// 夹具原文：`(MODS_COLLISION_CODE, &[("file", "我的模组.jar"), ("path", "D:/游戏/mods/我的模组.jar.disabled")])`。
#[test]
fn a_chinese_mod_file_name_is_not_a_violation() {
    let fixture: &[(&str, &[(&str, &str)])] = &[(
        MODS_COLLISION_CODE,
        &[
            ("file", "我的模组.jar"),
            ("path", "D:/游戏/mods/我的模组.jar.disabled"),
        ],
    )];
    assert_eq!(
        violations(fixture),
        Vec::<String>::new(),
        "用户数据参数 `{{file}}` / `{{path}}` 写中文必须绿（白名单边界）"
    );
}

/// **M707 反例②**：诊断参数名（`error`）不在白名单 ⇒ 中文值必须被判红。
#[test]
fn a_chinese_mod_diagnostic_argument_is_a_violation() {
    let fixture: &[(&str, &[(&str, &str)])] = &[(
        MODS_DIR_UNUSABLE_CODE,
        &[("dir", "D:/ULL/run/mods"), ("error", "磁盘不可用")],
    )];
    let found = violations(fixture);
    assert!(
        found
            .iter()
            .any(|item| item.contains(MODS_DIR_UNUSABLE_CODE)
                && item.contains("{error}")
                && item.contains("磁盘不可用")),
        "中文诊断参数必须被点名判红，实际 {found:?}"
    );
}
