//! M681：启动失败（装配 / 身份 / spawn）的**稳定码**（`LaunchFailureView.reason` 用它们）。
//!
//! ## 为什么码住在 dto
//!
//! 与 [`crate::dto::host_reasons`] / [`crate::dto::instance_reasons`] 同一条理由：`unlucky_i18n::Key`
//! 过不了进程边界（i18n 零依赖、`Key` 不 `Serialize`），presenter 只能给**字符串码**；UI 侧接线表
//! （`app/view/toast/keys.rs`）把码映到目录 `Key`。`dto` 是两个 crate 唯一都看得见的边界。
//!
//! ## 句子去哪了
//!
//! 中文句子逐字搬到 `crates/i18n/src/catalog/toast.rs` 的链尾；presenter 不再拼给界面的句子。
//! [`LaunchFailureView::detail`](crate::dto::LaunchFailureView::detail) 仍保留**改前的原文**（日志 /
//! 崩溃报告取证用），但失败页只读 `reason`、不再画 `detail`。
//!
//! ## 启动失败详情（`host/identity.rs` / `host/launch/build.rs` / `host/launch.rs`）
//!
//! | 码 | 参数 | 原中文句（占位符代入后逐字相同） |
//! |---|---|---|
//! | [`LAUNCH_FAILURE_ACCOUNT_NOT_FOUND_CODE`] | `{key}` | `找不到账户 {key}`（**偏离**：旧句的反引号已去掉，见下） |
//! | [`LAUNCH_FAILURE_ACCOUNTS_AMBIGUOUS_CODE`] | `{count}` | `有 {count} 个账户，请在账户页选一个再启动` |
//! | [`LAUNCH_FAILURE_OFFLINE_PARSE_CODE`] | `{error}` | `离线账户解析失败：{error}` |
//! | [`LAUNCH_FAILURE_MS_CREDENTIALS_MISSING_CODE`] | `{name}` | `账户 {name} 的微软凭据缺失或类型不符，请重新登录` |
//! | [`LAUNCH_FAILURE_MS_UNAVAILABLE_CODE`] | `{error}` | `微软登录不可用：{error}` |
//! | [`LAUNCH_FAILURE_MS_TOKEN_REFRESH_CODE`] | `{error}` | `微软令牌刷新失败：{error}` |
//! | [`LAUNCH_FAILURE_MS_IDENTITY_CONVERT_CODE`] | `{error}` | `微软身份转换失败：{error}` |
//! | [`LAUNCH_FAILURE_AUTHLIB_CREDENTIALS_MISSING_CODE`] | `{name}` | `账户 {name} 的第三方凭据缺失或类型不符` |
//! | [`LAUNCH_FAILURE_AUTHLIB_IDENTITY_CONVERT_CODE`] | `{error}` | `第三方身份转换失败：{error}` |
//! | [`LAUNCH_FAILURE_MANIFEST_READ_CODE`] | `{path}` `{error}` | `{path}：{error}` |
//! | [`LAUNCH_FAILURE_MANIFEST_PARSE_CODE`] | `{path}` `{error}` | `{path}：{error}` |
//! | [`LAUNCH_FAILURE_INHERITANCE_CODE`] | `{error}` | `{error}` |
//! | [`LAUNCH_FAILURE_INSTANCE_CONFIG_CODE`] | `{error}` | `{error}` |
//! | [`LAUNCH_FAILURE_ISOLATION_CODE`] | `{error}` | `{error}` |
//! | [`LAUNCH_FAILURE_SPAWN_CODE`] | `{error}` | `{error}` |
//!
//! 最后四条的原句**只有一个变量**（core / io 的原话），模板因此就是 `{error}`——阶段名由失败页的
//! `LaunchStageFailed`（「启动失败 · {stage}：{detail}」）那一层补，不在这里重复。
//!
//! ## K6a：core 稳定码与身份五分支（M698 之后）
//!
//! 真实失败路径不再把这些 core 错误压成上面那 15 条「阶段大码」，而是直接透传
//! `code()` / `args()`：装配 6 + 启动 5 + natives 3 + 游戏 6（见 [`LAUNCH_FAILURE_CORE_CODES`]）。
//! `host/identity.rs` 的五个分支按**调用点**取各自的码（见 [`LAUNCH_FAILURE_IDENTITY_BRANCH_CODES`]），
//! 参数只放 `{code}` = `AuthError::code()`。上面那 15 条保留为老事件 / 老快照的落点。
//!
//! **偏离（M681，与 M679 同口径）**：`account_not_found` 的旧句是「找不到账户 \`{key}\`」，那对反引号
//! 会原样上屏（渲染层没有内联代码通道，i18n 的 `no_user_visible_string_carries_markdown_backticks`
//! 明令禁止）。目录模板去反引号，其余逐字相同；`detail` 仍保留改前的原文（日志 / 崩溃报告取证，
//! 失败页不画它）。
//!
//! `identity.rs` 里另有两句**不是失败路径**的中文（「未登录账户，按离线占位启动」与
//! 「账户 {name}（{kind}）」）：前者是提示行、后者是诊断行，都不进 `LaunchFailureView`；后者的
//! `{kind}` 还是 core 的 `AccountKind::label()` 中文标签。M681 裁决只键 9 句失败句（见任务报告）。
//!
//! ## 码是契约
//!
//! 改一个字符串 = 改一条契约：UI 侧接线表按这些码找模板。认不出 ⇒ 退回画 `prose`（这里落**码本身**），
//! 不会静默变空白。

use unlucky_core::game::error::GameError;
use unlucky_core::launch::error::{AssemblyError, LaunchError};
use unlucky_core::launch::natives::NativesError;

use crate::dto::Reason;

// ---------------------------------------------------------------- 身份装配（host/identity.rs）

/// 选中的账户 key 在账户库里不存在（参数 `{key}`：用户输入 / 盘上的账户 key）。
pub const LAUNCH_FAILURE_ACCOUNT_NOT_FOUND_CODE: &str = "launch.failure.account_not_found";
/// 没有指定账户且有多个账户，不能替用户猜（参数 `{count}`）。
pub const LAUNCH_FAILURE_ACCOUNTS_AMBIGUOUS_CODE: &str = "launch.failure.accounts_ambiguous";
/// 离线账户解析失败（参数 `{error}`：core 的原话）。
pub const LAUNCH_FAILURE_OFFLINE_PARSE_CODE: &str = "launch.failure.offline_parse";
/// 微软账户的凭据缺失 / 类型不符（参数 `{name}`：账户显示名）。
pub const LAUNCH_FAILURE_MS_CREDENTIALS_MISSING_CODE: &str =
    "launch.failure.ms_credentials_missing";
/// 微软登录不可用（参数 `{error}`：缺少 client id 一类的原话）。
pub const LAUNCH_FAILURE_MS_UNAVAILABLE_CODE: &str = "launch.failure.ms_unavailable";
/// 微软令牌刷新失败（参数 `{error}`）。
pub const LAUNCH_FAILURE_MS_TOKEN_REFRESH_CODE: &str = "launch.failure.ms_token_refresh";
/// 微软身份转换失败（参数 `{error}`）。
pub const LAUNCH_FAILURE_MS_IDENTITY_CONVERT_CODE: &str = "launch.failure.ms_identity_convert";
/// 第三方账户的凭据缺失 / 类型不符（参数 `{name}`：账户显示名）。
pub const LAUNCH_FAILURE_AUTHLIB_CREDENTIALS_MISSING_CODE: &str =
    "launch.failure.authlib_credentials_missing";
/// 第三方身份转换失败（参数 `{error}`）。
pub const LAUNCH_FAILURE_AUTHLIB_IDENTITY_CONVERT_CODE: &str =
    "launch.failure.authlib_identity_convert";

// ---------------------------------------------------------------- 装配链（host/launch/build.rs）

/// 版本 JSON 读不出来（参数 `{path}` `{error}`）。
pub const LAUNCH_FAILURE_MANIFEST_READ_CODE: &str = "launch.failure.manifest_read";
/// 版本 JSON 解析不了（参数 `{path}` `{error}`）。
pub const LAUNCH_FAILURE_MANIFEST_PARSE_CODE: &str = "launch.failure.manifest_parse";
/// 继承链断了（参数 `{error}`：core 的原话）。
pub const LAUNCH_FAILURE_INHERITANCE_CODE: &str = "launch.failure.inheritance";
/// 实例设置文件读不出来（参数 `{error}`）。
pub const LAUNCH_FAILURE_INSTANCE_CONFIG_CODE: &str = "launch.failure.instance_config";
/// 隔离目录派生失败（参数 `{error}`）。
pub const LAUNCH_FAILURE_ISOLATION_CODE: &str = "launch.failure.isolation";

// ---------------------------------------------------------------- 进程起不来（host/launch.rs）

/// 命令行装配完了但进程起不来 / 收尾失败（参数 `{error}`）。
pub const LAUNCH_FAILURE_SPAWN_CODE: &str = "launch.failure.spawn";

// ---------------------------------------------------------------- 身份分支（host/identity.rs，K6a）

/// 离线账户解析失败。参数 `{code}` = [`unlucky_core::auth::AuthError::code`]。
pub const LAUNCH_IDENTITY_OFFLINE_PARSE_CODE: &str = "launch.identity.offline_parse";
/// 微软登录不可用（缺 client id / 构建未配置）。参数 `{code}`。
pub const LAUNCH_IDENTITY_MS_UNAVAILABLE_CODE: &str = "launch.identity.ms_unavailable";
/// 微软令牌刷新失败。参数 `{code}`。
pub const LAUNCH_IDENTITY_MS_TOKEN_REFRESH_CODE: &str = "launch.identity.ms_token_refresh";
/// 微软身份转换失败。参数 `{code}`。
pub const LAUNCH_IDENTITY_MS_IDENTITY_CONVERT_CODE: &str = "launch.identity.ms_identity_convert";
/// 第三方（authlib-injector）身份转换失败。参数 `{code}`。
pub const LAUNCH_IDENTITY_AUTHLIB_IDENTITY_CONVERT_CODE: &str =
    "launch.identity.authlib_identity_convert";

/// 身份五个调用点分支的码（按调用点分，不按 `AuthErrorKind`：同一 kind 在不同分支语义不同）。
pub const LAUNCH_FAILURE_IDENTITY_BRANCH_CODES: &[&str] = &[
    LAUNCH_IDENTITY_OFFLINE_PARSE_CODE,
    LAUNCH_IDENTITY_MS_UNAVAILABLE_CODE,
    LAUNCH_IDENTITY_MS_TOKEN_REFRESH_CODE,
    LAUNCH_IDENTITY_MS_IDENTITY_CONVERT_CODE,
    LAUNCH_IDENTITY_AUTHLIB_IDENTITY_CONVERT_CODE,
];

// ---------------------------------------------------------------- core 稳定码（K6a，M698）

/// 启动链会产出的 core 稳定码（装配 6 + 启动 5 + 游戏 6），外加今天还不可达的 natives 3，
/// 以及 M712 的缺参码 1（`{path}` 清洗后为空时 `LaunchError` / `NativesError` / `GameError`
/// 共用）与 M713 的字段级缺参码 2（`{program}` / `{log_path}`）。
///
/// 码本身不在这里重新定义：直接引用 core 的关联常量，于是 core 改名时这里编译失败，不会漂成两套。
/// `NativesError` 三条（在下面列表的第 12–14 位）今天被 `AssemblyError::NativesExtraction` 折走
/// （那条出口不留结构化参数），因此启动链实际只会透出**其余 17 条**（装配 6 + 启动 5 + 游戏 6）；
/// natives 三条码表与译文仍备着，等 core 把结构化错误透出来即可上屏。缺参码排在最后。
pub const LAUNCH_FAILURE_CORE_CODES: &[&str] = &[
    AssemblyError::CODE_MISSING_MAIN_CLASS,
    AssemblyError::CODE_EMPTY_CLASSPATH,
    AssemblyError::CODE_EMPTY_JAVA_PATH,
    AssemblyError::CODE_MISSING_COMPONENTS,
    AssemblyError::CODE_MALFORMED_ARGUMENT,
    AssemblyError::CODE_NATIVES_EXTRACTION,
    LaunchError::CODE_IO,
    LaunchError::CODE_SPAWN,
    LaunchError::CODE_SESSION,
    LaunchError::CODE_KILL,
    LaunchError::CODE_WATCHDOG,
    NativesError::CODE_NO_DIR,
    NativesError::CODE_IO,
    NativesError::CODE_ZIP,
    GameError::CODE_JSON,
    GameError::CODE_MISSING_VERSION_ID,
    GameError::CODE_MISSING_PARENT,
    GameError::CODE_CIRCULAR_INHERITANCE,
    GameError::CODE_IO,
    GameError::CODE_CUSTOM_ISOLATION_WITHOUT_DIR,
    LaunchError::CODE_PATH_MISSING,
    LaunchError::CODE_PROGRAM_MISSING,
    LaunchError::CODE_LOG_MISSING,
];

/// core 的 `code()` / `Display` / `args()` → [`Reason`]（K6a：三处启动链共用的模板）。
///
/// `prose` 仍是 core 的原文，只在码认不出时上屏；`args` 原样透传（`&'static str` → `String`）。
#[must_use]
pub fn from_core(
    code: &'static str,
    prose: impl Into<String>,
    args: Vec<(&'static str, String)>,
) -> Reason {
    Reason::keyed(
        code,
        prose,
        args.into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    )
}

/// 全部 M681 稳定码（app-iced 的 args 守卫按它做夹具集合对照）。
///
/// 顺序与 `catalog/toast.rs` 链尾的声明顺序一致；新增一条码必须同时登记进这里、接线表与夹具。
pub const LAUNCH_FAILURE_REASON_CODES: &[&str] = &[
    LAUNCH_FAILURE_ACCOUNT_NOT_FOUND_CODE,
    LAUNCH_FAILURE_ACCOUNTS_AMBIGUOUS_CODE,
    LAUNCH_FAILURE_OFFLINE_PARSE_CODE,
    LAUNCH_FAILURE_MS_CREDENTIALS_MISSING_CODE,
    LAUNCH_FAILURE_MS_UNAVAILABLE_CODE,
    LAUNCH_FAILURE_MS_TOKEN_REFRESH_CODE,
    LAUNCH_FAILURE_MS_IDENTITY_CONVERT_CODE,
    LAUNCH_FAILURE_AUTHLIB_CREDENTIALS_MISSING_CODE,
    LAUNCH_FAILURE_AUTHLIB_IDENTITY_CONVERT_CODE,
    LAUNCH_FAILURE_MANIFEST_READ_CODE,
    LAUNCH_FAILURE_MANIFEST_PARSE_CODE,
    LAUNCH_FAILURE_INHERITANCE_CODE,
    LAUNCH_FAILURE_INSTANCE_CONFIG_CODE,
    LAUNCH_FAILURE_ISOLATION_CODE,
    LAUNCH_FAILURE_SPAWN_CODE,
];

/// 稳定码 + 参数 → [`Reason`]（`prose` 落码本身，与 [`crate::dto::host_reasons::keyed`] 同一口径）。
///
/// 参数名的类型是 `&'static str`，与目录占位符逐字相同。
pub fn keyed(code: &'static str, args: Vec<(&'static str, String)>) -> Reason {
    Reason::keyed(
        code,
        code,
        args.into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyed_reason_carries_code_args_and_the_code_as_prose() {
        let reason = keyed(
            LAUNCH_FAILURE_ACCOUNT_NOT_FOUND_CODE,
            vec![("key", "steve".to_string())],
        );
        assert_eq!(
            reason.code.as_deref(),
            Some(LAUNCH_FAILURE_ACCOUNT_NOT_FOUND_CODE)
        );
        assert_eq!(
            reason.prose, LAUNCH_FAILURE_ACCOUNT_NOT_FOUND_CODE,
            "prose 落码本身：目录认不出时能 grep，不画空白"
        );
        assert_eq!(reason.args[0], ("key".to_string(), "steve".to_string()));
    }

    #[test]
    fn every_code_is_registered_once() {
        let mut sorted = LAUNCH_FAILURE_REASON_CODES.to_vec();
        let count = sorted.len();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), count, "码表里有重复项");
        assert_eq!(count, 15, "新增 / 删除码时必须同步更新这张表与目录");
    }

    #[test]
    fn core_and_identity_branch_code_lists_are_complete_and_unique() {
        assert_eq!(
            LAUNCH_FAILURE_CORE_CODES.len(),
            23,
            "装配 6 + 启动 5 + natives 3 + 游戏 6 + 缺参码 1 + 字段级缺参码 2"
        );
        assert_eq!(
            LAUNCH_FAILURE_IDENTITY_BRANCH_CODES.len(),
            5,
            "身份五个调用点各一条"
        );

        let mut all: Vec<&str> = LAUNCH_FAILURE_REASON_CODES
            .iter()
            .chain(LAUNCH_FAILURE_CORE_CODES)
            .chain(LAUNCH_FAILURE_IDENTITY_BRANCH_CODES)
            .copied()
            .collect();
        let total = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), total, "三张码表之间有重复项");
    }

    #[test]
    fn from_core_carries_the_three_segments() {
        let reason = from_core("launch.io", "core 原文", vec![("op", "create".to_string())]);
        assert_eq!(reason.code.as_deref(), Some("launch.io"));
        assert_eq!(reason.prose, "core 原文");
        assert_eq!(reason.args[0], ("op".to_string(), "create".to_string()));
    }
}
