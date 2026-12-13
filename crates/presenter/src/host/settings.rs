//! 设置页分组：按 `core::setting` schema 的键生成行，写回走 `SettingStore::set`。
//!
//! 三件纪律（AGENTS §6）：① 读写同一份 `<数据根>/config/launcher.json`（与 `ull config set` /
//! AI `set_config` 同源）；② 不自己拼 JSON、不绕 schema（非法键/越界值由 `store.set` 拒绝）；
//! ③ 这里只认「键名 + 字符串值」，领域语义留在 core。
//!
//! 分组 id：`download` / `mcp`（各自页面按 id 取组）与 `account`（M697 起通用页取它画皮肤开关；
//! 账户不在设置页左列七组里，这一格只作快照，不新增导航项）。

use std::path::{Path, PathBuf};

use serde_json::Value;
use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::spec::ValueKind;
use unlucky_core::setting::store::SettingStore;

use crate::dto::{
    settings_reason, Reason, SettingGroupView, SETTING_BOOL_REQUIRED_CODE,
    SETTING_FLOAT_REQUIRED_CODE, SETTING_INT_REQUIRED_CODE, SETTING_REGION_CACHE_CLEAR_FAILED_CODE,
    SETTING_SAVE_FAILED_CODE, SETTING_WRITE_FAILED_CODE,
};

use self::mcp::mcp_group;
use super::env::HostEnv;
// M697：账户皮肤抓取开关（通用页按 id `account` 取这一行）。
mod account;
// M193：下载组的行与「设置 → 引擎调优」的翻译搬进子模块（`settings.rs` 顶在 400 行硬线上，
// 理由与 `settings_tests.rs` 同源，见那个文件的文件头）。
pub(crate) mod download;
// **M520**：`mod java` / `mod data` / `mod ai` 三个 builder 连同它们的 `use super::engine` 再导出
// 一起删了——`engine` 那个绑定当初只为让搬走后的 `java.rs` 继续写 `super::engine::java_scan_roots`；
// 今天 `download.rs` 自己走 `super::super::engine`，本文件用 `super::engine::…` 的全路径。
mod mcp;

// M479：四段键化分组的测试夹具（临时数据根 / 取行 / CJK 判据），与 `download_tests.rs` 同形但
// 那份是下载段自己的。只在测试构建里存在。
#[cfg(test)]
mod row_fixtures;

/// 全部设置分组（设置页右栏一次拿全，切分组不再请求）。
///
/// **M520**：`java` / `data` / `ai` 三组的生产者已删——它们没有任何渲染器（iced 的
/// Java / 助手 / 通用三页都是自绘表单：Java 与助手页直接读写 `launcher.json`，通用页的数据目录一节
/// 读 `data_store::read_process`），唯一画过它们的是退役的 Slint 树（`crates/app`，已 exclude）。
/// 今天的三组各有消费者：`download` / `mcp` 由各自页面按 `GROUP_ID` 取（`pages/settings/download.rs`
/// 与 `pages/settings/mcp/mod.rs`），M697 的 `account` 由通用页按 id 取（`general.rs` 的
/// `skin_fetch_row`）。
pub fn groups(env: &HostEnv) -> Vec<SettingGroupView> {
    vec![
        download::group(env),
        mcp_group(env),
        // M697：通用页画的账户开关（追加在末尾，既有两组的顺序不动）。
        account::group(env),
    ]
}

/// 读一个键的字符串值（缺省给空串）。
fn text(env: &HostEnv, key: &str) -> String {
    env.store()
        .doc()
        .effective_str(key)
        .unwrap_or_default()
        .to_string()
}

/// 读一个键的整数（缺省给 `fallback`）。
fn int(env: &HostEnv, key: &str, fallback: i64) -> i64 {
    env.store()
        .effective(key)
        .and_then(Value::as_i64)
        .unwrap_or(fallback)
}

/// 读一个键的布尔（缺省给 `fallback`）。
///
/// `pub(super)`：`accounts/refresh.rs` 与 `settings/account.rs` 也读同一个入口，别再各写一份
/// 「读文件 + 回落」。
pub(super) fn flag(env: &HostEnv, key: &str, fallback: bool) -> bool {
    env.store()
        .effective(key)
        .and_then(Value::as_bool)
        .unwrap_or(fallback)
}

/// 枚举值在选项表里的序号（找不到给 0）。
fn selected(options: &[&str], value: &str) -> i32 {
    options
        .iter()
        .position(|option| *option == value)
        .map(|index| i32::try_from(index).unwrap_or(0))
        .unwrap_or(0)
}

/// 写一条设置。`value` 是字符串形态，按 schema 键的类型转换后交 `store.set`。
///
/// `pin` 从进程登记里取（[`crate::host::env::process_pin`]，唯一来源是 `--data-dir`）：
/// 钉根时数据根四键也落 `X/.ULL/config/launcher.json`，见 [`crate::settings_bridge::setting_path`]。
/// 其余键落 `env.launcher_config()`——**那也正是设置桥开的那一份**（M507），所以「设置页改的」
/// 与「主题/UI 偏好改的」写的是同一个文件；钉根 + `core.launcher_home` 覆盖时它是
/// `<覆盖后的 home>/config/launcher.json`，不是 `<pin>/.ULL/…`。
///
/// # Errors
/// 未知键、值类型不符、越界、落盘失败时返回**稳定码 + 参数**（句子在 i18n 目录里，按界面语言现求）。
pub fn set(env: &HostEnv, key: &str, value: &str) -> Result<(), Reason> {
    set_at(
        env,
        exe_dir().as_deref(),
        crate::host::env::process_pin().as_deref(),
        key,
        value,
    )
}

/// [`set`] 的参数化入口（`exe_dir` 决定数据根四键写哪份、`pin` = 本进程的钉根；单测注入）。
/// **M216 ①**：老实现写 `env.store()`（解析后那份），而启动只读便携那份 ⇒ 改「存储模式」下次启动看不见。
/// **M498**：钉了根时四键的落点是 `<pin>/.ULL/config/launcher.json`——这一次运行读的正是那一份。
fn set_at(
    env: &HostEnv,
    exe_dir: Option<&Path>,
    pin: Option<&Path>,
    key: &str,
    value: &str,
) -> Result<(), Reason> {
    if key == super::engine::DETECT_REGION_ACTION {
        return detect_region(env);
    }
    // M204 / M520：页面侧自己写完设置之后请 host 重发快照的动作键。**不写盘**——页面那一侧已把键
    // 一次原子写进 `launcher.json`（`pages/settings/*/store.rs::save`），这里返回 `Ok(())` 就能让
    // `dispatch.rs` 重发 `SettingsChanged`。键的取舍见 `crate::dto::SETTINGS_REFRESH_ACTION`。
    if key == crate::dto::SETTINGS_REFRESH_ACTION {
        return Ok(());
    }
    let parsed = parse_value(key, value)?;
    let path = crate::settings_bridge::setting_path(&env.launcher_config(), exe_dir, pin, key);
    let mut store = SettingStore::load(&path, launcher_schema());
    store
        .set(key, parsed)
        .map_err(|error| write_failed(key, &error))?;
    store.save().map_err(|error| save_failed(&error))?;
    Ok(())
}

/// 本进程的 exe 目录（拿不到就退回 `None`：落在解析后那份，见 `setting_path`）。
fn exe_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.parent().map(Path::to_path_buf)
}

/// 键 → 正确类型的 JSON 值（schema 会再校验范围/枚举）。
///
/// **按 schema 的 `ValueKind` 取类型，不硬编码键名**（复审 P1-1）：硬编码会让 Float 键被当 String
/// 送进 `store.set` ⇒ `InvalidValue` ⇒ `save()` 不执行。守门：`every_float_key_in_the_schema_can_be_written_back`。
fn parse_value(key: &str, value: &str) -> Result<Value, Reason> {
    let schema = unlucky_core::setting::keys::launcher_schema();
    let Some(spec) = schema.spec(key) else {
        // 未知键：原样交下去，由 `store.set` 用 schema 报「未知键」（这里不猜类型）。
        return Ok(Value::String(value.to_string()));
    };

    let trimmed = value.trim();
    match &spec.kind {
        ValueKind::Bool => match trimmed.to_ascii_lowercase().as_str() {
            "1" | "true" | "on" | "yes" => Ok(Value::Bool(true)),
            "0" | "false" | "off" | "no" => Ok(Value::Bool(false)),
            _ => Err(value_required(SETTING_BOOL_REQUIRED_CODE, key, value)),
        },
        ValueKind::Int { .. } => trimmed
            .parse::<i64>()
            .map(Value::from)
            .map_err(|_| value_required(SETTING_INT_REQUIRED_CODE, key, value)),
        ValueKind::Float { .. } => match trimmed.parse::<f64>() {
            Ok(number) if number.is_finite() => Ok(Value::from(number)),
            _ => Err(value_required(SETTING_FLOAT_REQUIRED_CODE, key, value)),
        },
        // 文本 / 枚举 / 路径 / 列表 / 任意 JSON：字符串原样交下去（越界与词表由 schema 判）。
        _ => Ok(Value::String(value.to_string())),
    }
}

/// 清掉 24h 地区缓存并让共享引擎失效（下次请求重新判定；自更新那份由 `dispatch` 重建 Factory）。
fn detect_region(env: &HostEnv) -> Result<(), Reason> {
    let path = env.layout.cache().join("region.json");
    if path.is_file() {
        std::fs::remove_file(&path).map_err(|error| region_cache_failed(&error))?;
    }
    super::engine::forget(env);
    Ok(())
}

/// `store.set` 被拒：`{key}` + `machine()` 的原因（Io/Json/InvalidValue 中立，其余退回 Display）。
fn write_failed(key: &str, error: &unlucky_core::setting::error::SettingError) -> Reason {
    settings_reason(
        SETTING_WRITE_FAILED_CODE,
        vec![("key", key.to_string()), ("error", error.machine())],
    )
}

/// `store.save` 没写盘：`{error}`（同 `machine()` 口径，非中立变体退回 Display）。
fn save_failed(error: &unlucky_core::setting::error::SettingError) -> Reason {
    settings_reason(SETTING_SAVE_FAILED_CODE, vec![("error", error.machine())])
}

/// 删 `region.json` 失败：`{error}` 走 `io_reason`（kind + errno，不随 OS 语言）。
fn region_cache_failed(error: &std::io::Error) -> Reason {
    settings_reason(
        SETTING_REGION_CACHE_CLEAR_FAILED_CODE,
        vec![("error", unlucky_core::setting::error::io_reason(error))],
    )
}

/// 类型转换失败的三条壳句（`{key}` `{value}`）；键和值一个都不丢。
fn value_required(code: &'static str, key: &str, value: &str) -> Reason {
    settings_reason(
        code,
        vec![("key", key.to_string()), ("value", value.to_string())],
    )
}

/// **M216 ① / M498 的回合用例**（不并进 `settings_tests.rs`：那是另一个文件，不在本条的文字范围里）。
///
/// **M520**：`data` 组的生产者删了，这条不变量**不能陪葬**——它是「设置页写进去的那一份，就是下次
/// 启动读的那一份」。原来它借 `data_group_at` 的行文本验读侧；现在直接对两个函数断言：
/// 写侧 `settings_bridge::setting_path`（`set_at` 用的正是它）与读侧
/// `host::env::request_from_config`（启动解析与页面读四键用的是它）。判据反而更硬了：老写法只比
/// 「行里那串字」，新写法连「读的是哪个文件」都钉住。
#[cfg(test)]
mod data_mode_tests {
    use unlucky_core::platform::data_dir::{DataMode, ResolvedData};

    use super::*;

    /// 读侧：按写侧算出来的那个路径，读出 `custom_root`（空路径 = 没有这一键）。
    fn read_root(config: &std::path::Path) -> String {
        crate::host::env::request_from_config(config)
            .custom_root
            .map(|path| path.display().to_string())
            .unwrap_or_default()
    }

    /// 写回与启动解析同源：切到 standard 再切回 portable，**两次都真的生效**；页面读的也是同一份。
    /// 抓得住：四键的落点（写进「解析后」那份 ⇒ 启动读到旧值 ⇒ 红）、不写副本、其余键不改道、
    /// 钉根下读侧问错文件（M498 r1 复审 P2-2 那条「保存完输入凭空消失」）。
    /// 抓不住：真实 `current_exe()`、`redirect.json` 跟随、GUI 派发。
    #[test]
    fn data_mode_written_back_is_the_one_the_next_start_reads() {
        let root = std::env::temp_dir().join(format!("ull216-{}-{}", std::process::id(), line!()));
        // 目录名只在「同一次运行」里唯一（pid + 这一行的行号）；尾上那句 `remove_dir_all` 在 panic /
        // Ctrl-C / 超时下跑不到，残骸就活到下一次 pid 回绕的运行里——上一次留下的
        // `appdata/ULL/config/launcher.json` 会让下面「四键不写副本」那一格假红。用前先清
        // （M500 在 `game/install/tests/` 两处的写法：命名、断言语义、收尾删都不动）。
        let _ = std::fs::remove_dir_all(&root);
        let exe_dir = root.join("exe");
        std::fs::create_dir_all(exe_dir.join(".ULL/config")).expect("建目录");
        let portable = crate::host::env::portable_config_path(&exe_dir);
        std::fs::write(&portable, r#"{"core":{"data_mode":"portable"}}"#).expect("写便携配置");
        // 「以为自己在 Standard 模式」：解析后的数据根在别处。
        let running = HostEnv::from_data(ResolvedData {
            mode: DataMode::Standard,
            launcher_home: root.join("appdata/ULL"),
            game_home: root.join("appdata/.minecraft"),
            redirected_from: None,
        });
        // 钉根那一格这里是 `None`（这三档正是「没钉根」的三档，M498 后行为逐字不变）。
        let write = |mode: &str| set_at(&running, Some(&exe_dir), None, "core.data_mode", mode);
        let write_key = |key: &str, value: &str| set_at(&running, Some(&exe_dir), None, key, value);
        let at_startup = || crate::host::env::request_from_portable(&exe_dir).mode;
        assert_eq!(at_startup(), DataMode::Portable, "起点");
        assert_eq!(write("standard"), Ok(()));
        assert_eq!(at_startup(), DataMode::Standard, "切出后启动读得到");
        assert_eq!(write("portable"), Ok(()));
        assert_eq!(at_startup(), DataMode::Portable, "切回也一样");
        assert!(!running.launcher_config().is_file(), "四键不写副本");
        assert_eq!(write_key("java.default_memory_mb", "4096"), Ok(()));
        let text = std::fs::read_to_string(running.launcher_config()).expect("读配置");
        assert!(text.contains("4096"), "非数据根键仍落解析后那份：{text}");

        // 读侧问的就是写侧算的那个路径（`setting_path` 是**两侧同源**的唯一判据，M216 ①）。
        let shared = root.join("shared").display().to_string();
        assert_eq!(write_key("core.data_custom_root", &shared), Ok(()));
        let read_path = crate::settings_bridge::setting_path(
            &running.launcher_config(),
            Some(&exe_dir),
            None,
            "core.data_custom_root",
        );
        assert_eq!(read_root(&read_path), shared, "写进去的那份读得回来");

        // **M498 r1（复审 P2-2）**：钉根时读侧也必须问 `<pin>/.ULL/config/launcher.json`。`<exe>` 那份
        // 里还留着上一步写的 `shared`，钉根下写的是后者 ⇒ 读的必须是后者，否则「保存完输入凭空消失」
        // （M216 的形状在钉根下复发）。
        let pinned = root.join("pinned");
        std::fs::create_dir_all(pinned.join(".ULL/config")).expect("建目录");
        let pinned_env = HostEnv::at_data_root(&pinned);
        let pinned_root = root.join("pinned-custom").display().to_string();
        assert_eq!(
            set_at(
                &pinned_env,
                Some(&exe_dir),
                Some(&pinned),
                "core.data_custom_root",
                &pinned_root
            ),
            Ok(())
        );
        let pinned_path = crate::settings_bridge::setting_path(
            &pinned_env.launcher_config(),
            Some(&exe_dir),
            Some(&pinned),
            "core.data_custom_root",
        );
        assert_eq!(
            pinned_path,
            pinned.join(".ULL/config/launcher.json"),
            "钉根下四键落在 <pin>/.ULL/…，不是 exe 那份"
        );
        assert_eq!(
            read_root(&pinned_path),
            pinned_root,
            "钉根时读的必须是写回的那份，不是 exe 那份里的旧值（{shared}）"
        );
        std::fs::remove_dir_all(&root).ok();
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;

// M685：9 句稳定码的构造点 + 参数名（句子本体与中文逐字在 app-iced 的 `settings_render.rs`）。
#[cfg(test)]
#[path = "settings_reason_tests.rs"]
mod reason_tests;

// M498 r1（复审 P2-1）：钉根那两条用例单独一个文件——它们要碰**进程级**的 `record_pin`/`forget_pin`
// 与产品入口 `set`（不是 `set_at`），与上面那份「注入式」用例族分开读更清楚，也离 400 行硬线更远。
#[cfg(test)]
#[path = "settings_pinned_tests.rs"]
mod pinned_tests;

// M507：钉根 + `core.launcher_home` 覆盖那一格——桥与这里的普通键必须落进同一份设置文件。
// 单独一个文件：它要同时拿 `set_at`（本模块私有）与桥的构造，且与 `settings_pinned_tests.rs` 同抢
// 一把 `PIN_TEST_LOCK`。
#[cfg(test)]
#[path = "settings_file_tests.rs"]
mod settings_file_tests;
