//! 「助手」分组的**真读写**：`config/launcher.json` 的 `ai.enabled` / `ai.provider` /
//! `ai.base_url` / `ai.model` / `ai.api_key` / `ai.yolo` / `ai.crash_auto_analyze`（M605）七键。
//!
//! ## 两个入口，一条落盘路径（M390）
//!
//! [`save`] 写整张表单（点「保存」）；[`set_yolo`] 只写 `ai.yolo`（点开关就生效）。两者共用
//! [`commit`] 那段尾（`SettingStore::save` + 「只有 `Saved` 算成功」+ 从磁盘重读），所以
//! **不是两种写机制**，区别只在 `store.set(..)` 写了几个键。
//!
//! ## 为什么在进程内直接过 `SettingStore`，不走 `AppCommand::SetSetting`
//!
//! `AppCommand` 是可序列化的 DTO（`dto/events.rs` 的 `derive(Serialize, Deserialize)`），
//! 把 `ai.api_key` 塞进去就等于让明文进了「命令通道」——事件日志、调试转储、mock 后端的事件
//! 回放都会看到它。M174 的守卫①要求密钥**不出进程内**，所以本组写盘走
//! `core::setting::store::SettingStore`：schema 校验 + 原子写照旧（不自己拼 JSON、不绕 schema），
//! 只是不经过那条可序列化的通道。这与 `SettingsBridge::persist` 写外观是同一条做法。
//!
//! ## 为什么每次现读现写
//!
//! `SettingStore::load` 每次从磁盘读一份（`HostEnv::store()` 也是这个口径），所以「读 → 改 → 存」
//! 不会用启动时的旧快照盖掉别人刚写的键（AI / `ull config set` 是同一个文件的外部写者）。

use std::path::Path;

use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::store::{SaveOutcome, SettingStore};

use super::keys::SettingFailure;
use super::state::{ProviderId, Snapshot, State};

/// 读一份真值。文件缺失/坏掉时 `SettingStore::load` 自己降级，这里只会读到 schema 默认值。
#[must_use]
pub fn load(path: &Path) -> Snapshot {
    let store = SettingStore::load(path, launcher_schema());
    snapshot(store.doc())
}

/// 把草稿落盘，返回**落盘后**再读回来的真值（界面据此刷新，而不是相信自己的草稿）。
///
/// # Errors
/// schema 拒绝（越界/类型/只读文件）或写盘失败时返回 [`SettingFailure`]（码 + core 原文 + args，
/// 已过 [`super::state::State::validate`]，所以这里只剩「schema/磁盘」这一类）。句子由
/// `super::keys::reason` 按语言现求。
pub fn save(path: &Path, state: &State) -> Result<Snapshot, SettingFailure> {
    let mut store = SettingStore::load(path, launcher_schema());
    // `Value` 是 `set` 的形参类型：用 `.into()` 让目标类型从签名推出，本 crate 就不必直接依赖
    // `serde_json`（`Cargo.toml` 不在本 mission 的 scope，加依赖要单独走）。
    store
        .set("ai.enabled", state.enabled.into())
        .and_then(|()| store.set("ai.provider", state.provider.setting().to_string().into()))
        .and_then(|()| store.set("ai.base_url", state.base_url.trim().to_string().into()))
        .and_then(|()| store.set("ai.model", state.model.trim().to_string().into()))
        .and_then(|()| store.set("ai.yolo", state.yolo.into()))
        .map_err(write_error)?;

    // 密钥：草稿非空才写（空 = 保留已存的那一把，界面上写着这条规则）。
    if !state.key.is_empty() {
        store
            .set("ai.api_key", state.key.expose().to_string().into())
            .map_err(write_error)?;
    }

    commit(store, path)
}

/// 只改 `ai.crash_auto_analyze` 并落盘（M605：与 YOLO 同一条「点了就生效」的纪律）。
///
/// 为什么不并进 [`save`]：崩溃自动分析是**一次性行为的偏好**，拨一下就该对下一场崩溃生效；
/// 让它等「保存」会把「我关了它」与「我还没点保存」混成同一件事。
///
/// # Errors
/// schema 拒绝或写盘失败时返回 [`SettingFailure`]（与 [`save`] 同一个类型、同一条通道）。
pub fn set_crash_auto_analyze(path: &Path, on: bool) -> Result<Snapshot, SettingFailure> {
    let mut store = SettingStore::load(path, launcher_schema());
    store
        .set("ai.crash_auto_analyze", on.into())
        .map_err(write_error)?;
    commit(store, path)
}

/// 只改 `ai.yolo` 并落盘（M390 的开关：点了就生效，不等「保存」）。
///
/// 为什么不复用 [`save`]：①`save` 写整张表单，点一下安全开关顺手把半截草稿落盘不是用户要的；
/// ②[`State::validate`](super::state::State::validate) 拦的是端点/模型，一个**跟 YOLO 无关**的
/// 草稿错误会把「关掉 YOLO」一起卡住——安全开关不许被别人锁住。落盘尾与 [`save`] 同一份
/// （[`commit`]），所以这不是第二条写机制。
///
/// # Errors
/// schema 拒绝或写盘失败时返回 [`SettingFailure`]（与 [`save`] 同一个类型、同一条通道）。
pub fn set_yolo(path: &Path, on: bool) -> Result<Snapshot, SettingFailure> {
    let mut store = SettingStore::load(path, launcher_schema());
    store.set("ai.yolo", on.into()).map_err(write_error)?;
    commit(store, path)
}

/// 落盘 → 「只有 `SaveOutcome::Saved` 算成功」（M174 r2 复审）→ **从磁盘重读一份**。
///
/// `save()` 还有一档 `Skipped(reason)`——只读（`$schema` 认不出 / 文件被更新版本的启动器写过）、
/// 不可信文件、没有脏键。旧代码用 `.is_ok()` 把这一档也当成功，于是「什么都没写进磁盘」在界面上
/// 是「已保存」，重启回旧值。重读是因为 `store.doc()` 是这次改过的内存视图，它证明不了
/// 「文件里现在是什么」。
fn commit(mut store: SettingStore, path: &Path) -> Result<Snapshot, SettingFailure> {
    match store.save() {
        Ok(SaveOutcome::Saved(_)) => {}
        Ok(SaveOutcome::Skipped(reason)) => {
            return Err(SettingFailure::skipped(skip_code(reason)));
        }
        Err(error) => return Err(write_error(error)),
    }
    let reloaded = SettingStore::load(path, launcher_schema());
    Ok(snapshot(reloaded.doc()))
}

/// 写盘失败 → 三段（码 / core 原文 / args；M485 起是 [`SettingFailure`]，M484 那条码串是它的前身）。
///
/// M479 只把「文件层面拒绝写」的两档（`ReadOnly` / `Unreadable`）换成了码，其余变体照旧交 core 的中文
/// 整句。M484 把这一族**全部**收进 core 的码（`SettingError::code()` / `args()`），于是助手页与 MCP
/// 令牌行说的是同一句话、也是 CLI 那句话的同一种说法（`Display` 没动，仍是 CLI 的口径）。
fn write_error(error: unlucky_core::setting::error::SettingError) -> SettingFailure {
    SettingFailure::from(&error)
}

/// `SkipReason` → **稳定码**（M479）。
///
/// 以前这里直接返回中文人话，于是英文界面上「保存」失败时冒出一整句中文——而 `SaveNotice::Failed`
/// 是把它原样塞进 `SettingsAiRefused` 的 `{reason}` 画出来的。现在返回码，句子在
/// `catalog/settings/java.rs`（`SettingsJavaSkip*`：两个页面共用同一个文件层面的事实，见
/// [`super::keys`] 的模块头），界面按语言现求。
///
/// 码由调用方装进 [`SettingFailure::skipped`]（M485：三段各归各位，不再编一个字符串过界）。
pub(crate) fn skip_code(reason: unlucky_core::setting::store::SkipReason) -> &'static str {
    use unlucky_core::setting::store::SkipReason;
    match reason {
        SkipReason::NotDirty => super::keys::CODE_NOT_DIRTY,
        SkipReason::ReadOnly => super::keys::CODE_READ_ONLY,
        SkipReason::Unreadable => super::keys::CODE_UNREADABLE,
    }
}

/// 文档 → 快照（密钥只取长度，值不出本函数）。
fn snapshot(doc: &unlucky_core::setting::document::SettingDocument) -> Snapshot {
    let text = |key: &str| doc.effective_str(key).unwrap_or_default().to_string();
    let key_chars = doc
        .effective_str("ai.api_key")
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map_or(0, |value| value.chars().count());
    Snapshot {
        enabled: doc.effective_bool("ai.enabled").unwrap_or(true),
        provider: ProviderId::from_setting(&text("ai.provider")),
        base_url: text("ai.base_url"),
        model: text("ai.model"),
        key_chars,
        // 缺省 `false` = fail-closed：读不到这一键时开关显示关，而判定链那边也按关处理。
        yolo: doc.effective_bool("ai.yolo").unwrap_or(false),
        // 缺省 `true` = schema 的出厂值（PlanDoc/15 §5.1）；读不到这一键时按「开」处理。
        crash_auto_analyze: doc.effective_bool("ai.crash_auto_analyze").unwrap_or(true),
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "yolo_store_tests.rs"]
mod yolo_store_tests;
