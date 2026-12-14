//! M679：启动受理 / 复核 与 打开 / 运行目录 失败的**稳定码**（`host` 层直接上屏的那些句子）。
//!
//! ## 为什么单立一张表
//!
//! 这些码和 [`crate::dto::instance_reasons`] 走同一条通道（`CoreHost::toast_keyed_reason` /
//! `Reason` → `Toast`），但语义归属不同：那一张是「实例闸门 / 删除 / 复制」，这一张是「点启动时
//! 拒绝受理 / 单实例复核过期」与「打开浏览器 / 派生运行目录」。两张表各自枚举，UI 侧守卫按**并集**
//! 对照夹具（`app/view/toast/args_guard_extra.rs`），新增一条码而没给夹具仍然红。
//!
//! ## 句子去哪了
//!
//! 中文句子逐字搬到 `crates/i18n/src/catalog/toast.rs` 的链尾；presenter 不再拼句子。`prose` 落
//! **码本身**（与 `GateError::reason()` 同一条兜底：认不出时能 grep，不画空白）。
//!
//! ## 启动受理 / 复核（`host/launch/target.rs`、`host/game/refresh/live.rs`）
//!
//! | 码 | 参数 | 原中文句（占位符代入后逐字相同） |
//! |---|---|---|
//! | [`LAUNCH_SNAPSHOT_SCANNING_CODE`] | 无 | `实例列表还在扫描中，稍等一下再点（正在扫描实例…）` |
//! | [`LAUNCH_NOT_IN_SNAPSHOT_CODE`] | `{name}`（用户数据：界面传来的是实例 id 或名字） | `实例列表里没有 `{name}`（可能刚在别处被改过）` |
//! | [`LAUNCH_AMBIGUOUS_NAME_CODE`] | `{count}` `{name}` | `有 {count} 个实例都叫 `{name}`，不能替你猜——请从列表里点那一条` |
//! | [`LAUNCH_PROFILES_UNREADABLE_CODE`] | `{error}` | `读实例清单失败：{error}` |
//! | [`LAUNCH_INSTANCE_GONE_CODE`] | `{name}` | `实例 `{name}` 已不在实例清单里（可能刚在别处被删掉），列表已过期` |
//! | [`LAUNCH_VERSION_CHANGED_CODE`] | `{name}` `{version}` `{listed}` | `实例 `{name}` 绑的版本已被改成 `{version}`（列表里还是 `{listed}`），列表已过期` |
//! | [`LAUNCH_VERSION_UNAVAILABLE_CODE`] | `{name}` `{version}` `{error}` | `实例 `{name}` 的版本 `{version}` 已不可用（{error}），列表已过期` |
//! | [`LAUNCH_ROOT_GONE_CODE`] | `{name}` | `实例 `{name}` 所属的游戏目录已不在（被移走 / 改名 / 盘没挂上），列表已过期` |
//!
//! 「为什么拒绝」的定位信息（实例名 / 版本 / 原因）一个都不许丢：键化换的是**句子住哪**，不是
//! 参数的内容。
//!
//! ## 打开 / 运行目录（`host/opener.rs`、`host/game/run_dir.rs`）
//!
//! | 码 | 参数 | 原中文句 |
//! |---|---|---|
//! | [`OPEN_URL_INVALID_CODE`] | `{url}` | `不是可打开的网址：{url}` |
//! | [`OPEN_URL_LAUNCH_FAILED_CODE`] | `{program}` `{error}` | `拉起浏览器失败（{program}）：{error}` |
//! | [`RUN_DIR_CONFIG_READ_FAILED_CODE`] | `{error}` | `读实例设置失败：{error}` |
//! | [`RUN_DIR_DERIVE_FAILED_CODE`] | `{error}` | `派生运行目录失败：{error}` |
//!
//! 后两条 mods 与 saves **共用**：`host/game/run_dir.rs` 是这两处原本逐字重复的那段派生的唯一
//! 实现（同一句话只立一条模板，不按调用方复制两份）。
//!
//! ## 码是契约
//!
//! 改一个字符串 = 改一条契约：UI 侧接线表（`app/view/toast/keys.rs`）按这些码找模板。认不出 ⇒
//! 退回画 `prose` / 码本身，不会静默变空白。

use crate::dto::Reason;

use unlucky_core::platform::opener::OpenError;

// ---------------------------------------------------------------- 启动受理 / 复核

/// 首次扫描还没落地，快照是空的（无参数）。
pub const LAUNCH_SNAPSHOT_SCANNING_CODE: &str = "launch.accept.snapshot_scanning";
/// 快照里没有这个 id / 名字（参数 `{name}`：用户数据，界面传来的实例 id 或名字）。
pub const LAUNCH_NOT_IN_SNAPSHOT_CODE: &str = "launch.accept.not_in_snapshot";
/// 多个实例同名，不能替用户猜（参数 `{count}` / `{name}`）。
pub const LAUNCH_AMBIGUOUS_NAME_CODE: &str = "launch.accept.ambiguous_name";
/// 单实例复核时读实例清单失败（参数 `{error}`）。
pub const LAUNCH_PROFILES_UNREADABLE_CODE: &str = "launch.recheck.profiles_unreadable";
/// 档案实例已不在实例清单里（参数 `{name}`）。
pub const LAUNCH_INSTANCE_GONE_CODE: &str = "launch.recheck.instance_gone";
/// 档案绑的版本被改过（参数 `{name}` / `{version}` 新值 / `{listed}` 列表里的旧值）。
pub const LAUNCH_VERSION_CHANGED_CODE: &str = "launch.recheck.version_changed";
/// 自动发现实例的版本目录已不可用（参数 `{name}` / `{version}` / `{error}`）。
pub const LAUNCH_VERSION_UNAVAILABLE_CODE: &str = "launch.recheck.version_unavailable";
/// 自动发现实例所属的游戏根已不在（参数 `{name}`）。
pub const LAUNCH_ROOT_GONE_CODE: &str = "launch.recheck.root_gone";

// ---------------------------------------------------------------- 打开 / 运行目录

/// 要打开的 URL 不是 http/https（参数 `{url}`）。
pub const OPEN_URL_INVALID_CODE: &str = "host.open_url.invalid_scheme";
/// 拉不起系统浏览器（参数 `{program}` / `{error}`）。
pub const OPEN_URL_LAUNCH_FAILED_CODE: &str = "host.open_url.launch_failed";
/// 打开目录：目录不存在（参数 `{path}` / `{error}`）。码与 `OpenError::code()` 同源。
pub const OPEN_DIR_MISSING_CODE: &str = OpenError::CODE_DIR_MISSING;
/// 打开目录：路径存在但不是目录（参数 `{path}`）。
pub const OPEN_DIR_NOT_A_DIRECTORY_CODE: &str = OpenError::CODE_NOT_A_DIRECTORY;
/// 打开目录：平台打开器拉不起来（参数 `{program}` / `{error}`）。
pub const OPEN_DIR_LAUNCH_FAILED_CODE: &str = OpenError::CODE_LAUNCH_FAILED;
/// 读实例设置失败，派不出运行目录（参数 `{error}`）。mods / saves 共用。
pub const RUN_DIR_CONFIG_READ_FAILED_CODE: &str = "host.run_dir.config_read_failed";
/// 派生运行目录失败（参数 `{error}`）。mods / saves 共用。
pub const RUN_DIR_DERIVE_FAILED_CODE: &str = "host.run_dir.derive_failed";

/// 全部 M679 稳定码（app-iced 的守卫按它做夹具集合对照）。
///
/// 顺序与 `catalog/toast.rs` 链尾的声明顺序一致；新增一条码必须同时登记进这里、接线表与夹具。
pub const HOST_REASON_CODES: &[&str] = &[
    LAUNCH_SNAPSHOT_SCANNING_CODE,
    LAUNCH_NOT_IN_SNAPSHOT_CODE,
    LAUNCH_AMBIGUOUS_NAME_CODE,
    LAUNCH_PROFILES_UNREADABLE_CODE,
    LAUNCH_INSTANCE_GONE_CODE,
    LAUNCH_VERSION_CHANGED_CODE,
    LAUNCH_VERSION_UNAVAILABLE_CODE,
    LAUNCH_ROOT_GONE_CODE,
    OPEN_URL_INVALID_CODE,
    OPEN_URL_LAUNCH_FAILED_CODE,
    OPEN_DIR_MISSING_CODE,
    OPEN_DIR_NOT_A_DIRECTORY_CODE,
    OPEN_DIR_LAUNCH_FAILED_CODE,
    RUN_DIR_CONFIG_READ_FAILED_CODE,
    RUN_DIR_DERIVE_FAILED_CODE,
];

/// 稳定码 + 参数 → [`Reason`]（`prose` 落码本身，与 `GateError::reason()` 同一口径）。
///
/// 这是本表所有生产者的**唯一**构造点：参数名的类型是 `&'static str`，与目录占位符逐字相同。
pub fn keyed(code: &'static str, args: Vec<(&'static str, String)>) -> Reason {
    Reason::keyed(
        code,
        code,
        args.into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    )
}

/// 无参数的那种（同一构造点的快捷方式）。
pub fn plain(code: &'static str) -> Reason {
    keyed(code, Vec::new())
}

/// 字符串码 → 本表里的 `&'static str`（`Reason` 把码存成 `String`；`GateError` 的码字段是
/// `&'static str`，透传时要走这一跳）。表里没有 ⇒ `None`。
#[must_use]
pub fn static_code(code: &str) -> Option<&'static str> {
    HOST_REASON_CODES
        .iter()
        .copied()
        .find(|candidate| *candidate == code)
}

/// core 的 [`OpenError`] → 三段（M690）。`Display` 是旧中文句，落 `prose` 当认不出码时的兜底。
impl From<&OpenError> for Reason {
    fn from(error: &OpenError) -> Self {
        Reason::keyed(
            error.code(),
            error.to_string(),
            error
                .args()
                .into_iter()
                .map(|(name, value)| (name.to_string(), value))
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyed_reason_carries_code_args_and_the_code_as_prose() {
        let reason = keyed(
            LAUNCH_VERSION_CHANGED_CODE,
            vec![
                ("name", "demo".to_string()),
                ("version", "1.21".to_string()),
                ("listed", "1.20.1".to_string()),
            ],
        );
        assert_eq!(reason.code.as_deref(), Some(LAUNCH_VERSION_CHANGED_CODE));
        assert_eq!(
            reason.prose, LAUNCH_VERSION_CHANGED_CODE,
            "prose 落码本身：目录认不出时能 grep，不画空白"
        );
        assert_eq!(reason.args[0], ("name".to_string(), "demo".to_string()));
        assert!(plain(LAUNCH_SNAPSHOT_SCANNING_CODE).args.is_empty());
    }

    #[test]
    fn open_error_maps_to_code_args_and_the_old_chinese_prose() {
        let error = OpenError::NotADirectory {
            path: std::path::PathBuf::from("D:/ULL/saves.zip"),
        };
        let reason = Reason::from(&error);
        assert_eq!(reason.code.as_deref(), Some(OPEN_DIR_NOT_A_DIRECTORY_CODE));
        assert_eq!(reason.prose, "不是目录（D:/ULL/saves.zip）");
        assert_eq!(
            reason.args,
            vec![("path".to_string(), "D:/ULL/saves.zip".to_string())]
        );
    }

    #[test]
    fn every_code_is_registered_once() {
        let mut sorted = HOST_REASON_CODES.to_vec();
        let count = sorted.len();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), count, "码表里有重复项");
        assert_eq!(count, 15, "新增 / 删除码时必须同步更新这张表与目录");
    }
}
