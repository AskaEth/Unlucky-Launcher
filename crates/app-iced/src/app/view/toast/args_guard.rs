//! **守卫 A（M675）**：presenter 的 Toast **稳定码 + 参数**在英文目录里渲染时，不许带出 CJK。
//!
//! ## 为什么建在 app-iced 而不是 presenter
//!
//! `presenter` **不依赖 `i18n`**（跨边界只走字符串码），拿不到 `Catalog`，也就无法断言「渲染出来的
//! 那句话」。渲染是 UI 侧的事，所以守卫落在把码接进目录的同一棵模块树下（[`super::super::keys`]）。
//!
//! ## 判据（三个一起成立才算绿）
//!
//! 1. **夹具逐码覆盖** `toast::CODES` ∪ `dto::INSTANCE_REASON_CODES` ∪ `dto::HOST_REASON_CODES`
//!    ∪ `dto::LAUNCH_FAILURE_REASON_CODES` ∪ `dto::CONTENT_FAILURE_REASON_CODES`
//!    ∪ `dto::CONTENT_INSTALL_REASON_CODES`
//!    ∪ `dto::INSTALL_REASON_CODES` ∪ `dto::SETTINGS_REASON_CODES` ∪ `dto::VERSIONS_REASON_CODES`
//!    ∪ `dto::STARTUP_NET_REASON_CODES` ∪ `dto::IMPORT_ISSUE_REASON_CODES`
//!    ∪ `dto::IMPORT_FATAL_REASON_CODES` ∪ core `BundleError::ALL_CODES`
//!    （夹具码集合 == presenter 的码集合 ∪ 诊断包全部码，两个方向都查）：新增一条码却
//!    没给夹具 ⇒ 红——逼下一个加码的人同时想一遍「这条码的参数是哪几个、哪些是用户数据」。
//! 2. **诊断参数值语言中立**：参数名**不在** [`USER_DATA_ARGS`] 里时，夹具值不许含 CJK。
//!    `{reason}` / `{error}` / `{hint}` / `{names}` 就在这一侧——它们是 core / presenter 自己组织的
//!    机器文本，英文界面上出现中文就是 bug（M675 的「中文塞 args」现场）。
//! 3. **英文模板本身干净**：把用户数据参数换成中立占位后 `Catalog::of(En).render`，产物不许含
//!    CJK，也不许残留 `{占位符}`（后者说明夹具漏了参数）。
//!
//! ## 用户数据参数名开白：为什么是这几个
//!
//! [`USER_DATA_ARGS`] 里的名字装的是**用户自己起的名字 / 用户机器上的路径**，它们天然可能是中文
//! （实例名「我的世界」、目录 `D:/游戏/…`）。这些值不翻译、也不能因为「含中文」被判红——否则守卫
//! 会逼生产者把用户数据改写/转义，那是在掩盖真相。开白是**具名**的：诊断参数名（`reason` 等）
//! 绝不开，`diagnostic_arg_names_are_never_whitelisted`（见 `args_guard_extra_coverage`） 把这条钉死。
//!
//! ## 抓得住 / 抓不住
//!
//! - **抓得住**：目录模板里混入中文 / 夹具把中文塞进诊断参数 / 新增码没登记夹具 / 有人把
//!   `reason` 这类诊断参数名加进白名单。
//! - **抓不住**：生产代码**运行时**真的往 `{reason}` 里塞了什么（那是函数返回值，不是字面量；
//!   参数名对不上时这里也只看夹具）。所以它是「契约哨兵」，不是生产扫描器。
//!
//! 反例见 `a_chinese_reason_is_a_violation`（必须红）与 `a_chinese_instance_name_is_not_a_violation`
//! （必须绿，见 `args_guard_extra`）。

// M676：实例闸门 / 删除清单的码不在 `toast::CODES` 里，另立一张表；守卫按**并集**对照夹具。
use unlucky_presenter::dto::{
    DELETE_PROFILES_READ_FAILED_AFTER_DIR_CODE, DELETE_PROFILES_READ_FAILED_CODE,
    DELETE_PROFILES_WRITE_FAILED_AFTER_DIR_CODE, DELETE_PROFILES_WRITE_FAILED_CODE,
    DUPLICATE_CONFIG_READ_FAILED_CODE, DUPLICATE_COPY_FILE_FAILED_CODE, DUPLICATE_DISCOVERED_CODE,
    DUPLICATE_EXHAUSTED_CODE, DUPLICATE_MANIFEST_INVALID_JSON_CODE,
    DUPLICATE_MANIFEST_MISSING_CODE, DUPLICATE_MANIFEST_NOT_OBJECT_CODE,
    DUPLICATE_MANIFEST_SERIALIZE_FAILED_CODE, DUPLICATE_METADATA_FAILED_CODE,
    DUPLICATE_MKDIR_FAILED_CODE, DUPLICATE_NOT_IN_PROFILES_CODE, DUPLICATE_READ_DIR_FAILED_CODE,
    DUPLICATE_READ_MANIFEST_FAILED_CODE, DUPLICATE_REMOVE_OLD_MANIFEST_FAILED_CODE,
    DUPLICATE_RENAME_JAR_FAILED_CODE, DUPLICATE_ROLLBACK_FAILED_CODE, DUPLICATE_ROLLED_BACK_CODE,
    DUPLICATE_WRITE_CONFIG_FAILED_CODE, DUPLICATE_WRITE_MANIFEST_FAILED_CODE,
    DUPLICATE_WRITE_PROFILES_FAILED_CODE, GATE_ALREADY_EXISTS_CODE, GATE_BAD_SEGMENT_CODE,
    GATE_DIR_MISSING_CODE, GATE_LOCATE_FAILED_CODE, GATE_METADATA_FAILED_CODE,
    GATE_NOT_DIRECTORY_CODE, GATE_NOT_IN_SNAPSHOT_CODE, GATE_OUTSIDE_PARENT_CODE,
    GATE_PARENT_UNAVAILABLE_CODE, GATE_PROFILES_UNREADABLE_COPY_CODE,
    GATE_PROFILES_UNREADABLE_DELETE_CODE, GATE_STALE_CODE, GATE_SYMLINK_CODE,
    INSTANCE_PATH_MISSING_CODE, INSTANCE_REASON_MISSING_CODE,
};
// M679：启动受理 / 复核 与 打开 / 运行目录的码（`dto::host_reasons`）。
use unlucky_presenter::dto::{
    LAUNCH_AMBIGUOUS_NAME_CODE, LAUNCH_INSTANCE_GONE_CODE, LAUNCH_NOT_IN_SNAPSHOT_CODE,
    LAUNCH_PROFILES_UNREADABLE_CODE, LAUNCH_ROOT_GONE_CODE, LAUNCH_SNAPSHOT_SCANNING_CODE,
    LAUNCH_VERSION_CHANGED_CODE, LAUNCH_VERSION_UNAVAILABLE_CODE, OPEN_URL_INVALID_CODE,
    OPEN_URL_LAUNCH_FAILED_CODE, RUN_DIR_CONFIG_READ_FAILED_CODE, RUN_DIR_DERIVE_FAILED_CODE,
};
use unlucky_presenter::toast::{
    CRASH_IMPORTED_CODE, CRASH_NOT_FOUND_CODE, CRASH_NO_FINDING_CODE, CRASH_READ_FAILED_CODE,
    DELETED_CODE, DELETE_CLEANED_STALE_CODE, DELETE_DIR_FAILED_CODE, DELETE_NOTHING_TO_CLEAN_CODE,
    DELETE_WHILE_RUNNING_CODE, DELETING_IN_PROGRESS_CODE, DUPLICATED_CODE,
    DUPLICATE_WHILE_RUNNING_CODE, INSTALL_ALREADY_RUNNING_CODE, INSTALL_DONE_CODE,
    INSTANCE_NOT_RUNNING_CODE, ISOLATION_UPDATED_CODE, LAUNCH_ALREADY_RUNNING_CODE,
    LAUNCH_ARGS_SAVED_CODE, LOADER_VERSIONS_FAILED_CODE, OPEN_FOLDER_FAILED_CODE,
    SHARED_REMOVED_CODE, STOP_REQUESTED_CODE, VERSION_LIST_FAILED_CODE,
};
// M687：启动联网失败按「哪一段」拆成三条码（`dto::startup_net_reasons`）。
use unlucky_presenter::dto::{
    STARTUP_NET_BOTH_CODE, STARTUP_NET_UPDATE_CODE, STARTUP_NET_VERSIONS_CODE,
};

/// **用户数据**参数名：值可能是中文（实例名 / 目录 / 文件名），不参与「诊断参数必须语言中立」。
///
/// 开白清单是契约：只能由任务书明确扩大。`name` / `sharers` / `dir` / `path` / `version` / `loader`
/// 里装的是用户起的名字或用户机器上的路径/版本串。
///
/// M679：`listed` 是「列表里那条磁贴写的版本 id」——第三方实例的版本目录名可以是中文
/// （`versions/樱落怡然客户端`），与 `version` 同一种用户数据。任务书「含路径/名称的参数按用户数据
/// 豁免口径处理」批的就是这一类。M707：`file` 是磁盘上的模组文件名（`我的模组.jar`），同理开白。
pub(super) const USER_DATA_ARGS: &[&str] = &[
    "name", "sharers", "dir", "path", "version", "loader", "listed", "file",
];

/// 每个码的**真实参数名 + 夹具值**。诊断参数位一律语言中立；用户数据位可以写中文，用来证明白名单
/// 真的生效（见 [`USER_DATA_ARGS`]）。
pub(super) const FIXTURES: &[(&str, &[(&str, &str)])] = &[
    (CRASH_NOT_FOUND_CODE, &[("name", "hs_err_pid1.log")]),
    (
        CRASH_READ_FAILED_CODE,
        &[("error", "permission denied (os error 5)")],
    ),
    (CRASH_NO_FINDING_CODE, &[]),
    (CRASH_IMPORTED_CODE, &[("name", "hs_err_pid1.log")]),
    (STOP_REQUESTED_CODE, &[]),
    (INSTANCE_NOT_RUNNING_CODE, &[]),
    (INSTALL_ALREADY_RUNNING_CODE, &[]),
    (ISOLATION_UPDATED_CODE, &[]),
    (LAUNCH_ARGS_SAVED_CODE, &[]),
    (DELETE_WHILE_RUNNING_CODE, &[]),
    (DELETE_CLEANED_STALE_CODE, &[]),
    (DELETE_NOTHING_TO_CLEAN_CODE, &[]),
    (DUPLICATE_WHILE_RUNNING_CODE, &[]),
    (LAUNCH_ALREADY_RUNNING_CODE, &[]),
    (INSTALL_DONE_CODE, &[]),
    (
        VERSION_LIST_FAILED_CODE,
        &[("reason", "network unreachable")],
    ),
    (
        LOADER_VERSIONS_FAILED_CODE,
        &[("kind", "fabric"), ("reason", "network unreachable")],
    ),
    (
        OPEN_FOLDER_FAILED_CODE,
        &[("reason", "permission denied (os error 5)")],
    ),
    (DELETING_IN_PROGRESS_CODE, &[("id", "3")]),
    (
        SHARED_REMOVED_CODE,
        &[
            ("name", "我的世界"),
            ("sharers", "另一个实例"),
            ("dir", "D:/游戏/versions/1.20.1"),
        ],
    ),
    (
        DELETE_DIR_FAILED_CODE,
        &[
            ("path", "D:/游戏/versions/1.20.1"),
            ("reason", "permission denied (os error 5)"),
        ],
    ),
    (DELETED_CODE, &[("name", "我的世界")]),
    (DUPLICATED_CODE, &[("name", "我的世界（副本）")]),
    // M687：启动联网失败（`dto::startup_net_reasons`），三条码参数都为空。
    (STARTUP_NET_VERSIONS_CODE, &[]),
    (STARTUP_NET_UPDATE_CODE, &[]),
    (STARTUP_NET_BOTH_CODE, &[]),
    // M676：实例闸门 / 删除清单（`dto::INSTANCE_REASON_CODES`）
    (GATE_BAD_SEGMENT_CODE, &[("name", "\"a/b\"")]),
    (
        GATE_PARENT_UNAVAILABLE_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions"),
            ("reason", "permission denied (os error 5)"),
        ],
    ),
    (
        GATE_DIR_MISSING_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1"),
            (
                "reason",
                "The system cannot find the file specified. (os error 2)",
            ),
        ],
    ),
    (
        GATE_SYMLINK_CODE,
        &[("path", "D:/ULL/.minecraft/versions/1.20.1")],
    ),
    (
        GATE_NOT_DIRECTORY_CODE,
        &[("path", "D:/ULL/.minecraft/versions/1.20.1")],
    ),
    (
        GATE_OUTSIDE_PARENT_CODE,
        &[
            ("dir", "D:/ULL/elsewhere/1.20.1"),
            ("path", "D:/ULL/.minecraft/versions"),
        ],
    ),
    (
        GATE_ALREADY_EXISTS_CODE,
        &[("path", "D:/ULL/.minecraft/versions/1.20.1-copy")],
    ),
    (
        GATE_METADATA_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1"),
            ("reason", "permission denied (os error 5)"),
        ],
    ),
    (GATE_NOT_IN_SNAPSHOT_CODE, &[("id", "gone")]),
    (GATE_STALE_CODE, &[("id", "gone")]),
    (
        GATE_LOCATE_FAILED_CODE,
        &[("reason", "the snapshot entry is out of date")],
    ),
    (
        GATE_PROFILES_UNREADABLE_DELETE_CODE,
        &[("reason", "the profile list is not valid JSON")],
    ),
    (
        GATE_PROFILES_UNREADABLE_COPY_CODE,
        &[("reason", "the profile list is not valid JSON")],
    ),
    (
        DELETE_PROFILES_READ_FAILED_CODE,
        &[("reason", "permission denied (os error 5)")],
    ),
    (
        DELETE_PROFILES_WRITE_FAILED_CODE,
        &[("reason", "disk full (os error 112)")],
    ),
    (
        DELETE_PROFILES_READ_FAILED_AFTER_DIR_CODE,
        &[("reason", "the profile list is not valid JSON")],
    ),
    (
        DELETE_PROFILES_WRITE_FAILED_AFTER_DIR_CODE,
        &[("reason", "disk full (os error 112)")],
    ),
    // M678：复制失败（`dto::INSTANCE_REASON_CODES` 的复制那一段）
    (DUPLICATE_DISCOVERED_CODE, &[]),
    (DUPLICATE_NOT_IN_PROFILES_CODE, &[("id", "gone")]),
    (
        DUPLICATE_MANIFEST_MISSING_CODE,
        &[("path", "D:/ULL/.minecraft/versions/1.20.1/1.20.1.json")],
    ),
    (
        DUPLICATE_CONFIG_READ_FAILED_CODE,
        &[("reason", "permission denied (os error 5)")],
    ),
    (
        DUPLICATE_EXHAUSTED_CODE,
        &[("id", "orig"), ("count", "999")],
    ),
    (
        DUPLICATE_MKDIR_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1-copy"),
            ("reason", "permission denied (os error 5)"),
        ],
    ),
    (
        DUPLICATE_READ_DIR_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1"),
            ("reason", "permission denied (os error 5)"),
        ],
    ),
    (
        DUPLICATE_METADATA_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1/1.20.1.jar"),
            ("reason", "permission denied (os error 5)"),
        ],
    ),
    (
        DUPLICATE_COPY_FILE_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1/1.20.1.jar"),
            ("reason", "permission denied (os error 5)"),
        ],
    ),
    (
        DUPLICATE_READ_MANIFEST_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1/1.20.1.json"),
            ("reason", "permission denied (os error 5)"),
        ],
    ),
    (
        DUPLICATE_MANIFEST_INVALID_JSON_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1/1.20.1.json"),
            ("error", "expected value at line 1 column 1"),
        ],
    ),
    (
        DUPLICATE_MANIFEST_NOT_OBJECT_CODE,
        &[("path", "D:/ULL/.minecraft/versions/1.20.1/1.20.1.json")],
    ),
    (
        DUPLICATE_MANIFEST_SERIALIZE_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1/1.20.1.json"),
            ("error", "key must be a string"),
        ],
    ),
    (
        DUPLICATE_WRITE_MANIFEST_FAILED_CODE,
        &[
            (
                "path",
                "D:/ULL/.minecraft/versions/1.20.1-copy/1.20.1-copy.json",
            ),
            ("reason", "disk full (os error 112)"),
        ],
    ),
    (
        DUPLICATE_REMOVE_OLD_MANIFEST_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1-copy/1.20.1.json"),
            ("reason", "permission denied (os error 5)"),
        ],
    ),
    (
        DUPLICATE_RENAME_JAR_FAILED_CODE,
        &[
            ("path", "D:/ULL/.minecraft/versions/1.20.1-copy/1.20.1.jar"),
            ("reason", "permission denied (os error 5)"),
        ],
    ),
    (
        DUPLICATE_WRITE_CONFIG_FAILED_CODE,
        &[("reason", "disk full (os error 112)")],
    ),
    (
        DUPLICATE_WRITE_PROFILES_FAILED_CODE,
        &[("reason", "disk full (os error 112)")],
    ),
    (DUPLICATE_ROLLED_BACK_CODE, &[]),
    (
        DUPLICATE_ROLLBACK_FAILED_CODE,
        &[
            ("reason", "permission denied (os error 5)"),
            ("path", "D:/ULL/.minecraft/versions/1.20.1-copy"),
        ],
    ),
    // M730：两条缺参兜底（模板不含占位符）
    (INSTANCE_PATH_MISSING_CODE, &[]),
    (INSTANCE_REASON_MISSING_CODE, &[]),
    // M679：启动受理 / 复核（`dto::host_reasons`）。`name` / `version` / `listed` 是用户数据。
    (LAUNCH_SNAPSHOT_SCANNING_CODE, &[]),
    (LAUNCH_NOT_IN_SNAPSHOT_CODE, &[("name", "我的世界")]),
    (
        LAUNCH_AMBIGUOUS_NAME_CODE,
        &[("count", "2"), ("name", "我的世界")],
    ),
    (
        LAUNCH_PROFILES_UNREADABLE_CODE,
        &[("error", "the profile list is not valid JSON")],
    ),
    (LAUNCH_INSTANCE_GONE_CODE, &[("name", "我的世界")]),
    (
        LAUNCH_VERSION_CHANGED_CODE,
        &[
            ("name", "我的世界"),
            ("version", "1.21"),
            ("listed", "1.20.1"),
        ],
    ),
    (
        LAUNCH_VERSION_UNAVAILABLE_CODE,
        &[
            ("name", "我的世界"),
            ("version", "1.20.1"),
            (
                "error",
                "The system cannot find the file specified. (os error 2)",
            ),
        ],
    ),
    (LAUNCH_ROOT_GONE_CODE, &[("name", "我的世界")]),
    // M679：打开 / 运行目录（`dto::host_reasons`）
    (OPEN_URL_INVALID_CODE, &[("url", "javascript:alert(1)")]),
    (
        OPEN_URL_LAUNCH_FAILED_CODE,
        &[
            ("program", "rundll32"),
            ("error", "permission denied (os error 5)"),
        ],
    ),
    (
        RUN_DIR_CONFIG_READ_FAILED_CODE,
        &[("error", "permission denied (os error 5)")],
    ),
    (
        RUN_DIR_DERIVE_FAILED_CODE,
        &[("error", "the isolation mode is not usable")],
    ),
    // K6c：诊断包导出失败的夹具在 `args_guard_crash_bundle.rs`（本文件已贴 400 行）。
];
