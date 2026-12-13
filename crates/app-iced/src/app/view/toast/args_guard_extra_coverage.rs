//! 守卫 A 的码集合覆盖 / 白名单契约 / 接线表用例（M710 从 `args_guard_extra.rs` 拆出守 400 行）。
//!
//! 这里放「集合相等 + 白名单契约」类用例：28 条启动失败码逐条英文渲染、M690 / M691 / M692 / K6b
//! 的条数仍在并集里、诊断参数名不许开白、接线表与 presenter 的码集合方向一致。判定函数
//! `violations` 与正反例仍在父模块 `args_guard_extra`。

use unlucky_core::launch::crash_bundle::BundleError;
use unlucky_i18n::{Catalog, Lang};
use unlucky_presenter::dto::{
    ADOPT_ERROR_CODES, ADOPT_PROBLEM_CODES, CONTENT_FAILURE_REASON_CODES,
    CONTENT_INSTALL_REASON_CODES, HOST_REASON_CODES, IMPORT_FATAL_REASON_CODES,
    IMPORT_ISSUE_REASON_CODES, INSTALL_FAILURE_CODES, INSTALL_REASON_CODES, INSTANCE_REASON_CODES,
    JAVA_ATTEMPT_CODES, JAVA_ERROR_CODES, LAUNCH_ARGS_REASON_CODES, LAUNCH_FAILURE_CORE_CODES,
    LAUNCH_FAILURE_IDENTITY_BRANCH_CODES, LAUNCH_FAILURE_REASON_CODES, MODS_ERROR_CODES,
    PROCESSOR_FAILURE_CODES, SAVES_DIR_REASON_CODES, SAVES_REASON_CODES, SAVES_WRITE_REASON_CODES,
    SETTINGS_REASON_CODES, STARTUP_NET_REASON_CODES, UPDATE_FAILURE_CODES, UPDATE_KEY_MISSING_CODE,
    UPDATE_PATH_MISSING_CODE, UPDATE_URL_MISSING_CODE, UPDATE_VERSION_MISSING_CODE,
    VERSIONS_REASON_CODES,
};
use unlucky_presenter::toast::CODES;

use super::super::keys;
use super::{
    has_cjk, CONTENT_FAILURE_FIXTURES, LAUNCH_CORE_FIXTURES, M690_FIXTURES, PACK_IMPORT_FIXTURES,
    UPDATE_FIXTURES, USER_DATA_ARGS,
};

/// K6a + M712：新接入的 28 条启动失败码在 **En 目录**下逐条渲染：不许含 CJK，也不许残留占位符。
///
/// 抓得住：模板漏译（英文位置仍是中文）、某条码的 `args` 名与模板对不上（占位符没被替换）、
/// 接线表把码指到一条参数完全不同的 Key。
#[test]
fn every_new_launch_failure_code_renders_english_without_cjk() {
    assert_eq!(
        LAUNCH_CORE_FIXTURES.len(),
        28,
        "装配 6 + 启动 5 + natives 3 + 游戏 6 + 身份 5 + 缺参码 1 + 字段级缺参码 2"
    );
    for (code, args) in LAUNCH_CORE_FIXTURES.iter().copied() {
        let key = keys::of(code).unwrap_or_else(|| panic!("{code} 没接线"));
        let rendered = Catalog::of(Lang::En).render(key, args);
        assert!(!has_cjk(&rendered), "{code} 英文渲染含 CJK：{rendered:?}");
        assert!(
            !rendered.contains('{'),
            "{code} 的夹具没填全占位符：{rendered:?}"
        );
    }
}

/// M692：并集夹具不是「只含本单码」——M690（10 条）与 M691（17 条）共存的 27 条必须继续在场，
/// 上面那条集合相等用例把三方一起对照。
#[test]
fn the_m690_and_m691_code_sets_stay_in_the_union() {
    assert_eq!(
        M690_FIXTURES.len() + CONTENT_FAILURE_FIXTURES.len(),
        27,
        "M690 10 条 + M691 17 条：删掉任一侧都会让并集断言只剩本单码"
    );
    assert_eq!(
        PACK_IMPORT_FIXTURES.len(),
        19,
        "M692 的导入码 + M712 缺参码也要逐条给夹具"
    );
    assert_eq!(
        UPDATE_FIXTURES.len(),
        21,
        "K6b：自更新 17 个 kind 各一条 + M712 缺参码 + M714 三个字段级缺参码"
    );
}

#[test]
fn diagnostic_arg_names_are_never_whitelisted() {
    for name in ["reason", "error", "hint", "names"] {
        assert!(
            !USER_DATA_ARGS.contains(&name),
            "`{{{name}}}` 是诊断参数名，绝不开白（用户数据白名单只收实例名 / 路径 / 版本）"
        );
    }
    let mut actual = USER_DATA_ARGS.to_vec();
    actual.sort_unstable();
    // M679：`listed`（列表里那条磁贴的版本 id）与 `version` 同类，是用户数据。
    // M707：`file`（磁盘上的模组文件名）与 `path` 同类，是用户数据（允许 CJK）。
    let mut agreed = [
        "name", "sharers", "dir", "path", "version", "loader", "listed", "file",
    ];
    agreed.sort_unstable();
    assert_eq!(
        actual, agreed,
        "开白清单是契约：扩大它必须走任务书裁决，不能顺手加"
    );
}

/// 为什么要有这条：`Toast::keyed` 的 `text` 落的是码本身，映射漏掉时界面**不会空白**、也不会报错，
/// 只会把 `toast.delete.done` 这种串画进胶囊——正是「静默退化」。`toast::CODES` 是 presenter 侧
/// 的枚举源（新增码必须登记进去），这张表必须与它**集合相等**（M681 起并集再加
/// `dto::LAUNCH_FAILURE_REASON_CODES`，M683 再加 `dto::CONTENT_INSTALL_REASON_CODES`）：
/// - 有条目漏了映射 ⇒ 下面的 `of(code).is_none()` 红；
/// - 表里多出 presenter 已经不发的码 ⇒ 条数 / 反向遍历红（尸体条目同样要删）。
///
/// **变异证明**：删掉 `keys.rs` 里 `(DELETED_CODE, Key::ToastDeleted)` 这一行，本用例立刻点名
/// `toast.delete.done`；往 `CODES` 里加一条没译文的码，`every_code_in_the_table_has_translations` 红。
#[test]
fn every_presenter_code_maps_to_a_key() {
    for code in CODES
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
        .chain(JAVA_ERROR_CODES)
        .chain(JAVA_ATTEMPT_CODES)
        .chain(ADOPT_PROBLEM_CODES)
        .chain(ADOPT_ERROR_CODES)
        .chain(MODS_ERROR_CODES)
        .chain(SAVES_DIR_REASON_CODES)
        .chain(SAVES_WRITE_REASON_CODES)
    {
        assert!(
            keys::of(code).is_some(),
            "presenter 的码 {code} 在接线表里没有落点 ⇒ 界面上只会画出码本身"
        );
    }
    let mut mapped: Vec<&str> = keys::table().map(|(code, _)| *code).collect();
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
        // K6a：core 码与身份五分支的落点也要被这条反向断言看见。
        .chain(LAUNCH_FAILURE_CORE_CODES)
        .chain(LAUNCH_FAILURE_IDENTITY_BRANCH_CODES)
        // K6b：自更新失败的 17 条码 + M712 / M714 的四个缺参码的落点也要被这条反向断言看见。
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
        // K6c：`keys::crash_bundle` 的四个落点也要被这条反向断言看见。
        .chain(BundleError::ALL_CODES)
        // K7：Java / Termux 的十个落点。
        .chain(JAVA_ERROR_CODES)
        .chain(JAVA_ATTEMPT_CODES)
        .chain(ADOPT_PROBLEM_CODES)
        .chain(ADOPT_ERROR_CODES)
        // M707 + M711：Mod 读写失败 8 码 + 存档目录原因 2 码的落点。
        .chain(MODS_ERROR_CODES)
        .chain(SAVES_DIR_REASON_CODES).chain(SAVES_WRITE_REASON_CODES)
        .chain(INSTALL_FAILURE_CODES)
        .chain(PROCESSOR_FAILURE_CODES)
        .copied()
        .collect();
    mapped.sort_unstable();
    expected.sort_unstable();
    assert_eq!(
        mapped, expected,
        "接线表与 presenter 的 `toast::CODES` ∪ `dto::INSTANCE_REASON_CODES` ∪ `dto::HOST_REASON_CODES` ∪ `dto::LAUNCH_FAILURE_REASON_CODES` ∪ `dto::CONTENT_FAILURE_REASON_CODES` ∪ `dto::CONTENT_INSTALL_REASON_CODES` ∪ `dto::INSTALL_REASON_CODES` ∪ `dto::SETTINGS_REASON_CODES` ∪ `dto::VERSIONS_REASON_CODES` ∪ `dto::STARTUP_NET_REASON_CODES` ∪ `dto::LAUNCH_ARGS_REASON_CODES` ∪ `dto::SAVES_REASON_CODES` ∪ `dto::JAVA_ERROR_CODES` ∪ `dto::JAVA_ATTEMPT_CODES` 必须集合相等（漏映射 / 尸体条目都不行）"
    );
}
