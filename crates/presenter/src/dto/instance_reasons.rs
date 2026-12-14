//! M676 / M678：实例闸门 / 删除清单 / 复制失败的**稳定码**（`host::instance_actions` 的失败回执用它们）。
//!
//! ## 为什么码住在 dto
//!
//! `unlucky_i18n::Key` 过不了进程边界（i18n 零依赖），所以 presenter 只发**字符串码**，
//! `app-iced` 的接线表（`app/view/toast/keys.rs`）把码映到目录 `Key`。码表必须对两个 crate 同时可见：
//! `GateError` 在 presenter 的私有模块里，UI 侧够不着；`dto` 是唯一已公开的边界，与
//! [`crate::toast`] 的 `*_CODE` 同一条理由。
//!
//! ## 与 `toast::CODES` 的关系
//!
//! 这些码同样经 `toast_keyed_reason` 上屏，但语义归属是「实例闸门 / 删除清单」，不是 M673 那批原生
//! Toast 句。`toast.rs` 的 [`crate::toast::CODES`] 保持原义（原生 Toast 码），本模块另立
//! [`INSTANCE_REASON_CODES`]；UI 侧守卫把两张表**并集**对照夹具（见 `app/view/toast/args_guard.rs`），
//! 新增一条码而没给夹具仍然红。
//!
//! ## 句子去哪了
//!
//! 中文句子逐字搬到 `crates/i18n/src/catalog/toast.rs` 的链尾；presenter 不再拼句子。
//!
//! | 码 | 参数 | 原中文句（占位符代入后逐字相同） |
//! |---|---|---|
//! | [`GATE_BAD_SEGMENT_CODE`] | `{name}`（Rust `Debug` 形态，自带引号） | `拒绝："…" 不是单个目录名` |
//! | [`GATE_PARENT_UNAVAILABLE_CODE`] | `{path}` `{reason}` | `目录不可用（…）：…` |
//! | [`GATE_DIR_MISSING_CODE`] | `{path}` `{reason}` | `目录不存在（…）：…` |
//! | [`GATE_SYMLINK_CODE`] | `{path}` | `拒绝：… 是符号链接` |
//! | [`GATE_NOT_DIRECTORY_CODE`] | `{path}` | `拒绝：… 不是目录` |
//! | [`GATE_OUTSIDE_PARENT_CODE`] | `{dir}` `{path}` | `拒绝：… 不在 … 之下` |
//! | [`GATE_ALREADY_EXISTS_CODE`] | `{path}` | `拒绝：… 已存在` |
//! | [`GATE_METADATA_FAILED_CODE`] | `{path}` `{reason}` | `读元数据失败（…）：…` |
//! | [`GATE_NOT_IN_SNAPSHOT_CODE`] | `{id}` | `实例 … 不在快照里（可能刚被删除）` |
//! | [`GATE_STALE_CODE`] | `{id}` | `实例 … 不在列表里（可能刚在别处被删除），列表已过期` |
//! | [`GATE_LOCATE_FAILED_CODE`] | `{reason}` | 原句本身（M679 起只剩兜底：复核失败改为透传 `launch.*` 的 `Reason`） |
//! | [`GATE_PROFILES_UNREADABLE_DELETE_CODE`] | `{reason}` | `读实例清单失败，无法确认版本目录是否还被别的实例共用，已取消删除：…` |
//! | [`GATE_PROFILES_UNREADABLE_COPY_CODE`] | `{reason}` | `读实例清单失败，无法判断新实例的 id / 名字是否已被占用，已取消复制：…` |
//! | [`DELETE_PROFILES_READ_FAILED_CODE`] | `{reason}` | `读实例清单失败：…` |
//! | [`DELETE_PROFILES_WRITE_FAILED_CODE`] | `{reason}` | `实例清单写不回去：…` |
//! | [`DELETE_PROFILES_READ_FAILED_AFTER_DIR_CODE`] | `{reason}` | `版本目录已删除，但读实例清单失败：…` |
//! | [`DELETE_PROFILES_WRITE_FAILED_AFTER_DIR_CODE`] | `{reason}` | `版本目录已删除，但实例清单写不回去：…` |
//!
//! 两条缺参码（M730）没有对应的旧句：路径清洗后为空 ⇒ [`INSTANCE_PATH_MISSING_CODE`]，
//! 中立原因取不到 ⇒ [`INSTANCE_REASON_MISSING_CODE`]；模板都不含占位符。
//!
//! 最后两条是「版本目录已删除，但{原因}」这个 M673 外层句的**组合形态**：目录层用的
//! `ToastDeleteProfileFailed` 模板带 `{reason}`，而 `{reason}` 本身是另一句模板；嵌套渲染在
//! `Catalog::render` 里不存在，所以把两种内外组合各立一条完整句子，而不是把中文原因塞进 `args`。
//!
//! ## M678：复制失败（`host::instance_actions::duplicate`）
//!
//! 复制链路（拆到 `duplicate/` 子模块）的失败也走这套码。三条**组合式**旧句按同一条「不做嵌套渲染」
//! 纪律拆开，不把子句塞进 `args`：
//!
//! - `版本目录不可用，已取消复制：{原因}` / `新版本目录不可用：{原因}`：原因本来就是 M676 的闸门码，
//!   复制侧**直接透传** `GateError::reason()`（`code` + `args`），不再套外层中文；
//! - `复制失败（{原因}）；{回滚结论}`：拆成一条主因 Toast + 一条回滚结论 Toast（`…；` 两侧各是一句
//!   完整模板），主因本身是下面 11 条复制步骤码之一。
//!
//! | 码 | 参数 | 原中文句（占位符代入后逐字相同） |
//! |---|---|---|
//! | [`DUPLICATE_DISCOVERED_CODE`] | 无 | `这是盘上发现的实例（没有自己的档案），复制会丢掉它所属的游戏根，暂不支持` |
//! | [`DUPLICATE_NOT_IN_PROFILES_CODE`] | `{id}` | `实例 … 不在档案清单里，暂不支持复制` |
//! | [`DUPLICATE_MANIFEST_MISSING_CODE`] | `{path}` | `版本清单不存在（…），已取消复制` |
//! | [`DUPLICATE_CONFIG_READ_FAILED_CODE`] | `{reason}` | `读实例设置失败，已取消复制：…` |
//! | [`DUPLICATE_EXHAUSTED_CODE`] | `{id}` `{count}` | `实例 … 的 999 个候选名都撞车，已取消复制` |
//! | [`DUPLICATE_MKDIR_FAILED_CODE`] | `{path}` `{reason}` | `建目录失败（…）：…` |
//! | [`DUPLICATE_READ_DIR_FAILED_CODE`] | `{path}` `{reason}` | `读目录失败（…）：…` |
//! | [`DUPLICATE_METADATA_FAILED_CODE`] | `{path}` `{reason}` | `读元数据失败（…）：…` |
//! | [`DUPLICATE_COPY_FILE_FAILED_CODE`] | `{path}` `{reason}` | `复制失败（…）：…` |
//! | [`DUPLICATE_READ_MANIFEST_FAILED_CODE`] | `{path}` `{reason}` | `读版本清单失败（…）：…` |
//! | [`DUPLICATE_MANIFEST_INVALID_JSON_CODE`] | `{path}` `{error}` | `版本清单不是合法 JSON（…）：…`（serde_json 英文机器串，保留） |
//! | [`DUPLICATE_MANIFEST_NOT_OBJECT_CODE`] | `{path}` | `版本清单不是 JSON 对象（…）` |
//! | [`DUPLICATE_MANIFEST_SERIALIZE_FAILED_CODE`] | `{path}` `{error}` | `版本清单序列化失败（…）：…`（同上，保留） |
//! | [`DUPLICATE_WRITE_MANIFEST_FAILED_CODE`] | `{path}` `{reason}` | `写版本清单失败（…）：…` |
//! | [`DUPLICATE_REMOVE_OLD_MANIFEST_FAILED_CODE`] | `{path}` `{reason}` | `删旧版本清单失败（…）：…` |
//! | [`DUPLICATE_RENAME_JAR_FAILED_CODE`] | `{path}` `{reason}` | `改 jar 文件名失败（…）：…` |
//! | [`DUPLICATE_WRITE_CONFIG_FAILED_CODE`] | `{reason}` | `写实例设置失败（…）` |
//! | [`DUPLICATE_WRITE_PROFILES_FAILED_CODE`] | `{reason}` | `实例清单写不回去（…）` |
//! | [`DUPLICATE_ROLLED_BACK_CODE`] | 无 | `副本已回滚` |
//! | [`DUPLICATE_ROLLBACK_FAILED_CODE`] | `{reason}` `{path}` | `副本回滚失败（…），请手动删除 …` |
//!
//! ## 码是契约
//!
//! 改一个字符串 = 改一条契约：UI 侧接线表按这些码找模板。认不出 ⇒ 退回画 `prose` / 码本身
//! （见 [`crate::dto::Reason`] 的画法契约），不会静默变空白。

/// 版本 id 不是单个目录名（参数 `{name}`：Rust `Debug` 形态，自带引号）。
pub const GATE_BAD_SEGMENT_CODE: &str = "instance.gate.bad_segment";
/// `versions/` 父目录正经化失败（参数 `{path}` / `{error}`）。
pub const GATE_PARENT_UNAVAILABLE_CODE: &str = "instance.gate.parent_unavailable";
/// 目标版本目录不存在（参数 `{path}` / `{error}`）。
pub const GATE_DIR_MISSING_CODE: &str = "instance.gate.dir_missing";
/// 目标版本目录是符号链接（参数 `{path}`）。
pub const GATE_SYMLINK_CODE: &str = "instance.gate.symlink";
/// 目标版本路径不是目录（参数 `{path}`）。
pub const GATE_NOT_DIRECTORY_CODE: &str = "instance.gate.not_directory";
/// 正经化后的目标不在父目录之下（参数 `{dir}` / `{path}`）。
pub const GATE_OUTSIDE_PARENT_CODE: &str = "instance.gate.outside_parent";
/// 复制要落的**新**版本目录已存在（参数 `{path}`）。
pub const GATE_ALREADY_EXISTS_CODE: &str = "instance.gate.already_exists";
/// 读目标元数据失败（参数 `{path}` / `{error}`）。
pub const GATE_METADATA_FAILED_CODE: &str = "instance.gate.metadata_failed";
/// 实例不在已发布快照里（参数 `{id}`）。
pub const GATE_NOT_IN_SNAPSHOT_CODE: &str = "instance.gate.not_in_snapshot";
/// 实例不在列表里 / 快照过期（参数 `{id}`）。
pub const GATE_STALE_CODE: &str = "instance.gate.stale";
/// 单实例复核失败（参数 `{reason}`）。
///
/// M679 起 `Scan::locate` 的失败本身已是 `Reason`（`launch.*` / `dto::host_reasons`），
/// `gates::game_of_instance` **直接透传**它，不再套这条前缀。本码只剩「透传上来的码不在
/// `HOST_REASON_CODES` 里」时的兜底（防御性，正常路径不产生）。
pub const GATE_LOCATE_FAILED_CODE: &str = "instance.gate.locate_failed";
/// 删除前读实例清单失败，无法判断版本目录是否被共用（参数 `{error}`）。
pub const GATE_PROFILES_UNREADABLE_DELETE_CODE: &str = "instance.gate.profiles_unreadable.delete";
/// 复制前读实例清单失败，无法判断新 id / 名字是否被占用（参数 `{error}`）。
pub const GATE_PROFILES_UNREADABLE_COPY_CODE: &str = "instance.gate.profiles_unreadable.copy";

/// M730：实例路径清洗后为空（模板不含占位符）。
pub const INSTANCE_PATH_MISSING_CODE: &str = "instance.path_missing";
/// M730：语言中立原因取不到（模板不含占位符）。
pub const INSTANCE_REASON_MISSING_CODE: &str = "instance.reason_missing";

/// 清理本条档案时读实例清单失败（参数 `{error}`）。
pub const DELETE_PROFILES_READ_FAILED_CODE: &str = "instance.delete.profiles_read_failed";
/// 清理本条档案时实例清单写不回去（参数 `{error}`）。
pub const DELETE_PROFILES_WRITE_FAILED_CODE: &str = "instance.delete.profiles_write_failed";
/// 版本目录已删除，但读实例清单失败（参数 `{error}`）。
pub const DELETE_PROFILES_READ_FAILED_AFTER_DIR_CODE: &str =
    "instance.delete.profiles_read_failed_after_dir";
/// 版本目录已删除，但实例清单写不回去（参数 `{error}`）。
pub const DELETE_PROFILES_WRITE_FAILED_AFTER_DIR_CODE: &str =
    "instance.delete.profiles_write_failed_after_dir";

// ---------------------------------------------------------------- M678：复制失败（duplicate/）

/// 盘上发现的实例暂不支持复制（无参数）。
pub const DUPLICATE_DISCOVERED_CODE: &str = "instance.duplicate.discovered";
/// 实例不在档案清单里（参数 `{id}`）。
pub const DUPLICATE_NOT_IN_PROFILES_CODE: &str = "instance.duplicate.not_in_profiles";
/// 版本清单不存在（参数 `{path}`）。
pub const DUPLICATE_MANIFEST_MISSING_CODE: &str = "instance.duplicate.manifest_missing";
/// 读实例设置失败（参数 `{error}`）。
pub const DUPLICATE_CONFIG_READ_FAILED_CODE: &str = "instance.duplicate.config_read_failed";
/// 候选名全部撞车（参数 `{id}` / `{count}`）。
pub const DUPLICATE_EXHAUSTED_CODE: &str = "instance.duplicate.exhausted";
/// 建目录失败（参数 `{path}` / `{error}`）。
pub const DUPLICATE_MKDIR_FAILED_CODE: &str = "instance.duplicate.mkdir_failed";
/// 读目录失败（参数 `{path}` / `{error}`）。
pub const DUPLICATE_READ_DIR_FAILED_CODE: &str = "instance.duplicate.read_dir_failed";
/// 读元数据失败（参数 `{path}` / `{error}`）。
pub const DUPLICATE_METADATA_FAILED_CODE: &str = "instance.duplicate.metadata_failed";
/// 复制文件失败（参数 `{path}` / `{error}`）。
pub const DUPLICATE_COPY_FILE_FAILED_CODE: &str = "instance.duplicate.copy_file_failed";
/// 读版本清单失败（参数 `{path}` / `{error}`）。
pub const DUPLICATE_READ_MANIFEST_FAILED_CODE: &str = "instance.duplicate.read_manifest_failed";
/// 版本清单不是合法 JSON（参数 `{path}` / `{error}`）。
pub const DUPLICATE_MANIFEST_INVALID_JSON_CODE: &str = "instance.duplicate.manifest_invalid_json";
/// 版本清单不是 JSON 对象（参数 `{path}`）。
pub const DUPLICATE_MANIFEST_NOT_OBJECT_CODE: &str = "instance.duplicate.manifest_not_object";
/// 版本清单序列化失败（参数 `{path}` / `{error}`）。
pub const DUPLICATE_MANIFEST_SERIALIZE_FAILED_CODE: &str =
    "instance.duplicate.manifest_serialize_failed";
/// 写版本清单失败（参数 `{path}` / `{error}`）。
pub const DUPLICATE_WRITE_MANIFEST_FAILED_CODE: &str = "instance.duplicate.write_manifest_failed";
/// 删旧版本清单失败（参数 `{path}` / `{error}`）。
pub const DUPLICATE_REMOVE_OLD_MANIFEST_FAILED_CODE: &str =
    "instance.duplicate.remove_old_manifest_failed";
/// 改 jar 文件名失败（参数 `{path}` / `{error}`）。
pub const DUPLICATE_RENAME_JAR_FAILED_CODE: &str = "instance.duplicate.rename_jar_failed";
/// 写实例设置失败（参数 `{error}`）。
pub const DUPLICATE_WRITE_CONFIG_FAILED_CODE: &str = "instance.duplicate.write_config_failed";
/// 实例清单写不回去（参数 `{error}`）。
pub const DUPLICATE_WRITE_PROFILES_FAILED_CODE: &str = "instance.duplicate.write_profiles_failed";
/// 半份副本已回滚（无参数）。
pub const DUPLICATE_ROLLED_BACK_CODE: &str = "instance.duplicate.rolled_back";
/// 半份副本回滚失败（参数 `{error}` / `{path}`）。
pub const DUPLICATE_ROLLBACK_FAILED_CODE: &str = "instance.duplicate.rollback_failed";

/// 全部实例闸门 / 删除清单 / 复制失败稳定码（app-iced 的守卫按它做夹具集合对照）。
///
/// 顺序与 `catalog/toast.rs` 链尾的声明顺序一致；新增一条码必须同时登记进这里、接线表与夹具
/// （`every_presenter_code_maps_to_a_key` / `every_presenter_code_renders_english...` 两个方向都查）。
pub const INSTANCE_REASON_CODES: &[&str] = &[
    GATE_BAD_SEGMENT_CODE,
    GATE_PARENT_UNAVAILABLE_CODE,
    GATE_DIR_MISSING_CODE,
    GATE_SYMLINK_CODE,
    GATE_NOT_DIRECTORY_CODE,
    GATE_OUTSIDE_PARENT_CODE,
    GATE_ALREADY_EXISTS_CODE,
    GATE_METADATA_FAILED_CODE,
    GATE_NOT_IN_SNAPSHOT_CODE,
    GATE_STALE_CODE,
    GATE_LOCATE_FAILED_CODE,
    GATE_PROFILES_UNREADABLE_DELETE_CODE,
    GATE_PROFILES_UNREADABLE_COPY_CODE,
    DELETE_PROFILES_READ_FAILED_CODE,
    DELETE_PROFILES_WRITE_FAILED_CODE,
    DELETE_PROFILES_READ_FAILED_AFTER_DIR_CODE,
    DELETE_PROFILES_WRITE_FAILED_AFTER_DIR_CODE,
    DUPLICATE_DISCOVERED_CODE,
    DUPLICATE_NOT_IN_PROFILES_CODE,
    DUPLICATE_MANIFEST_MISSING_CODE,
    DUPLICATE_CONFIG_READ_FAILED_CODE,
    DUPLICATE_EXHAUSTED_CODE,
    DUPLICATE_MKDIR_FAILED_CODE,
    DUPLICATE_READ_DIR_FAILED_CODE,
    DUPLICATE_METADATA_FAILED_CODE,
    DUPLICATE_COPY_FILE_FAILED_CODE,
    DUPLICATE_READ_MANIFEST_FAILED_CODE,
    DUPLICATE_MANIFEST_INVALID_JSON_CODE,
    DUPLICATE_MANIFEST_NOT_OBJECT_CODE,
    DUPLICATE_MANIFEST_SERIALIZE_FAILED_CODE,
    DUPLICATE_WRITE_MANIFEST_FAILED_CODE,
    DUPLICATE_REMOVE_OLD_MANIFEST_FAILED_CODE,
    DUPLICATE_RENAME_JAR_FAILED_CODE,
    DUPLICATE_WRITE_CONFIG_FAILED_CODE,
    DUPLICATE_WRITE_PROFILES_FAILED_CODE,
    DUPLICATE_ROLLED_BACK_CODE,
    DUPLICATE_ROLLBACK_FAILED_CODE,
    INSTANCE_PATH_MISSING_CODE,
    INSTANCE_REASON_MISSING_CODE,
];
