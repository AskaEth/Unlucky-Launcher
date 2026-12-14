//! M625：实例删除/打开用的**路径闸门**与实例解析（从 `instance_actions.rs` 拆出守 400 行）。
//!
//! ## 四道闸（M625 裁决 A3）
//!
//! 1. **单段名**：版本 id 不许含 `/` `\` `:` NUL，也不许是 `.` / `..`（盘符与绝对路径一并拒）；
//! 2. **直接子目录**：正规化之后，目标的父目录必须**恰好**是 `<root>/versions/`；
//! 3. **符号链接一律拒绝**（`symlink_metadata`，链到根外更拒）；
//! 4. **共享数据绝不碰**：只删 `versions/<version_id>`；游戏根上的 `saves/` / `mods/` / `config/`
//!    是多个启动器共用的，一个字节都不动（哨兵文件用例如 `tests.rs`）。
//!
//! 第 4 道闸是**纵深防御**：本平台（Windows）上 junction / 符号链接先被第 3 道闸拒（rustc
//! 1.99.1 实测 junction 的 `symlink_metadata` 报 `is_symlink = true`），所以生产链路上走不到
//! `is_direct_child` 为假的那一支。为了让它将来真能红，判据做成**可注入**的：
//! [`gated_child_with`] 收一个 `direct_child` 谓词，`tests.rs` 里有一条例用 `|_, _| false` 喂进来
//! （复审 P3-1）。
//!
//! M634 加了一个「待建」形态 [`gated_new_child`]：复制实例要落**新的** `versions/<新版本 id>`，
//! 目标此刻还不存在，`gated_child` 会把它判成 Missing。名字判据与父目录正经化完全共用，
//! 只把「必须存在」换成「必须不存在」——没有第二份闸门判据。
//!
//! ## M636：实例解析读快照，不再全根扫盘
//!
//! [`find_instance`]（全根扫描）只留给**复制**：它本来就要整棵树地读盘。打开 / 删除走
//! [`instance_in_snapshot`]（已发布快照）+ [`game_of_instance`]（`Scan::locate`：单实例复核 +
//! 哈希定位根），于是一次点击在调用方线程上**扫 0 次盘**。快照过期 ⇒ [`GateError::Stale`]，
//! 调用方重扫；首份快照还没落地 ⇒ 退回 [`find_instance`]（旧行为，界面此时也没有可点的磁贴）。
//!
//! ## 失败的两档（复审 P2-1；M636 加第三档 `Stale`）
//!
//! [`GateError::Missing`] = 目标目录（或它的 `versions/` 父目录）**已经不在了**。这是「上次删目录成功、清单没写回」的恢复
//! 入口：调用方仍会去清 `profiles.json`。其余（含闸门拒绝、读元数据 IO 错）一律
//! [`GateError::Refused`]，一个字节都不动。
//!
//! ## M676：失败只交码 + 参数
//!
//! 每一条失败都带一个 ASCII 稳定码（[`crate::dto::INSTANCE_REASON_CODES`]）与模板参数，句子逐字
//! 住在 `crates/i18n/src/catalog/toast.rs` 链尾；presenter 不再拼中文。清单 / 引用检查那一半
//! （M629）拆到了 [`super::sharing`]，本文件守住 400 行。

use std::path::{Path, PathBuf};

use unlucky_core::game::GameLayout;

use crate::dto::{
    InstanceSummary, Reason, GATE_ALREADY_EXISTS_CODE, GATE_BAD_SEGMENT_CODE,
    GATE_DIR_MISSING_CODE, GATE_METADATA_FAILED_CODE, GATE_NOT_DIRECTORY_CODE,
    GATE_NOT_IN_SNAPSHOT_CODE, GATE_OUTSIDE_PARENT_CODE, GATE_PARENT_UNAVAILABLE_CODE,
    GATE_STALE_CODE, GATE_SYMLINK_CODE,
};

#[cfg(test)]
use crate::dto::GATE_LOCATE_FAILED_CODE;

use super::super::env::HostEnv;
use super::super::game;
use super::pretty::display_path;
use super::reason;

/// 一次闸门 / 解析失败的**稳定码 + 参数**（M676：与 `SettingError::code` / `args` 同形）。
///
/// `code` 是 ASCII 稳定串（[`crate::dto::INSTANCE_REASON_CODES`]），句子在 i18n 目录；
/// presenter 这一侧不再拼中文。`args` 的占位符名与目录模板逐字相同。
#[derive(Debug)]
pub(super) struct GateFailure {
    code: &'static str,
    prose: &'static str,
    args: Vec<(&'static str, String)>,
}

impl GateFailure {
    fn new(code: &'static str, args: Vec<(&'static str, String)>) -> Self {
        Self::with_prose(code, code, args)
    }

    fn with_prose(
        code: &'static str,
        prose: &'static str,
        args: Vec<(&'static str, String)>,
    ) -> Self {
        Self { code, prose, args }
    }

    /// `{path}` + `{reason}` 的两种失败句共用这一个构造（路径先清洗，错误走 `io_reason`）。
    fn io(original: &'static str, path: String, error: &std::io::Error) -> Self {
        let (code, args) = reason::path_args(original, reason::path(&path), reason::io(error));
        Self::with_prose(code, original, args)
    }
}

/// 闸门失败的三档（见模块文档）。
#[derive(Debug)]
pub(super) enum GateError {
    /// 目标目录不存在（`NotFound`）——可能是「目录已删、清单没写回」的残留。
    Missing(GateFailure),
    /// 闸门拒绝 / 读元数据失败：硬失败，不动盘。
    Refused(GateFailure),
    /// 快照过期（实例不在列表里 / 单实例复核不过）：调用方顺手重扫一遍，磁贴才会消失。
    ///
    /// M636：实例解析改读已发布快照（不再每次点击全根扫盘），快照可能落后于盘面；这一档把
    /// 「过期」与真正的闸门拒绝分开，恢复路径不会退化成一句看着像故障的报错。
    Stale(GateFailure),
    /// M679：单实例复核（`game::Scan::locate`）失败的**原始三段**——直接透传，不套外层前缀。
    ///
    /// 与 [`Self::Stale`] 同一个语义（快照过期 ⇒ 调用方重扫），差别只在措辞来源：`locate` 已经
    /// 给出精确的「哪条实例 / 哪个版本 / 为什么」，再包一层 `GATE_LOCATE_FAILED` 只会把它埋进
    /// `{reason}`（英文界面还会中英混排）。中文逐字等于改前 `live.rs` 的那一句。
    StaleReason(Reason),
}

impl GateError {
    /// 稳定码（见 [`crate::dto::INSTANCE_REASON_CODES`] / [`crate::dto::HOST_REASON_CODES`]）。
    ///
    /// 生产只走 [`Self::reason()`]；本方法留给 presenter 侧的码 + 参数断言。
    #[cfg(test)]
    pub(super) fn code(&self) -> &'static str {
        match self {
            Self::Missing(failure) | Self::Refused(failure) | Self::Stale(failure) => failure.code,
            Self::StaleReason(reason) => {
                crate::dto::host_reason_static_code(reason.code.as_deref().unwrap_or_default())
                    .unwrap_or(GATE_LOCATE_FAILED_CODE)
            }
        }
    }

    /// 模板参数（名字与 i18n 目录里的占位符逐字相同）。同 [`Self::code`]，只给断言用。
    #[cfg(test)]
    pub(super) fn args(&self) -> Vec<(String, String)> {
        match self {
            Self::Missing(failure) | Self::Refused(failure) | Self::Stale(failure) => failure
                .args
                .iter()
                .map(|(name, value)| ((*name).to_string(), value.clone()))
                .collect(),
            Self::StaleReason(reason) => reason.args.clone(),
        }
    }

    /// 交给 `CoreHost::toast_keyed_reason` 的三段；`prose` 落码本身（目录认不出时能 grep 的稳定串）。
    pub(super) fn reason(&self) -> Reason {
        match self {
            Self::StaleReason(reason) => reason.clone(),
            Self::Missing(failure) | Self::Refused(failure) | Self::Stale(failure) => {
                Reason::keyed(
                    failure.code,
                    failure.prose,
                    failure
                        .args
                        .iter()
                        .map(|(name, value)| ((*name).to_string(), value.clone()))
                        .collect(),
                )
            }
        }
    }
}

pub(super) fn refused(code: &'static str, args: Vec<(&'static str, String)>) -> GateError {
    GateError::Refused(GateFailure::new(code, args))
}

/// 缺参兜底后的最终码 + **原码** prose（M730）。
pub(super) fn refused_with_prose(
    final_code: &'static str,
    prose: &'static str,
    args: Vec<(&'static str, String)>,
) -> GateError {
    GateError::Refused(GateFailure::with_prose(final_code, prose, args))
}

/// 一个目录名能不能当「单个路径段」用（第 1 道闸）。
pub(super) fn safe_segment(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':', '\0'])
}

/// 正规化后的路径是不是 `parent` 的**直接子目录**（第 4 道闸的判据本体）。
pub(super) fn is_direct_child(real: &Path, parent: &Path) -> bool {
    real.parent() == Some(parent)
}

/// 过四道闸的 `<parent>/<name>`：返回**正规化后**的路径。
///
/// `direct_child` 是第 4 道闸的判据（生产传 [`is_direct_child`]；用例可注入 `|_, _| false`
/// 打到那条本平台不可达的分支）。
pub(super) fn gated_child_with(
    parent: &Path,
    name: &str,
    direct_child: impl Fn(&Path, &Path) -> bool,
) -> Result<PathBuf, GateError> {
    if !safe_segment(name) {
        return Err(refused(
            GATE_BAD_SEGMENT_CODE,
            vec![("name", format!("{name:?}"))],
        ));
    }
    let parent = parent.canonicalize().map_err(|error| {
        let failure = GateFailure::io(GATE_PARENT_UNAVAILABLE_CODE, display_path(parent), &error);
        if error.kind() == std::io::ErrorKind::NotFound {
            GateError::Missing(failure)
        } else {
            GateError::Refused(failure)
        }
    })?;
    let target = parent.join(name);
    let meta = std::fs::symlink_metadata(&target).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            GateError::Missing(GateFailure::io(
                GATE_DIR_MISSING_CODE,
                display_path(&target),
                &error,
            ))
        } else {
            GateError::Refused(GateFailure::io(
                GATE_PARENT_UNAVAILABLE_CODE,
                display_path(&target),
                &error,
            ))
        }
    })?;
    if meta.file_type().is_symlink() {
        return Err(refused(
            GATE_SYMLINK_CODE,
            vec![("path", display_path(&target))],
        ));
    }
    if !meta.is_dir() {
        return Err(refused(
            GATE_NOT_DIRECTORY_CODE,
            vec![("path", display_path(&target))],
        ));
    }
    let real = target.canonicalize().map_err(|error| {
        let (code, args) = reason::path_args(
            GATE_PARENT_UNAVAILABLE_CODE,
            reason::path(&display_path(&target)),
            reason::io(&error),
        );
        refused_with_prose(code, GATE_PARENT_UNAVAILABLE_CODE, args)
    })?;
    // 第 4 道闸：本平台不可达的纵深防御，见模块文档（可注入判据在 `tests.rs`）。
    if !direct_child(&real, &parent) {
        return Err(refused(
            GATE_OUTSIDE_PARENT_CODE,
            vec![
                ("dir", display_path(&real)),
                ("path", display_path(&parent)),
            ],
        ));
    }
    Ok(real)
}

/// 生产入口：第 4 道闸用 [`is_direct_child`]。
pub(super) fn gated_child(parent: &Path, name: &str) -> Result<PathBuf, GateError> {
    gated_child_with(parent, name, is_direct_child)
}

/// 过闸的**待建**子目录 `<parent>/<name>`：目标现在必须**不存在**。
///
/// 与 [`gated_child`] 共用第 1 道闸（单段名）与父目录正经化；差别只有「目标还不存在」这一条
/// （复制实例要落一个**新的** `versions/<新 id>`，`gated_child` 会因为它不存在而判 Missing）。
/// 第 2 道闸在这里退化成构造性事实：目标 = 正经化后的父目录 + 单个名字，天然是直接子项。
pub(super) fn gated_new_child(parent: &Path, name: &str) -> Result<PathBuf, GateError> {
    if !safe_segment(name) {
        return Err(refused(
            GATE_BAD_SEGMENT_CODE,
            vec![("name", format!("{name:?}"))],
        ));
    }
    let parent = parent.canonicalize().map_err(|error| {
        let failure = GateFailure::io(GATE_PARENT_UNAVAILABLE_CODE, display_path(parent), &error);
        if error.kind() == std::io::ErrorKind::NotFound {
            GateError::Missing(failure)
        } else {
            GateError::Refused(failure)
        }
    })?;
    let target = parent.join(name);
    match std::fs::symlink_metadata(&target) {
        Ok(_) => Err(refused(
            GATE_ALREADY_EXISTS_CODE,
            vec![("path", display_path(&target))],
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(target),
        Err(error) => {
            let (code, args) = reason::path_args(
                GATE_METADATA_FAILED_CODE,
                reason::path(&display_path(&target)),
                reason::io(&error),
            );
            Err(refused_with_prose(code, GATE_METADATA_FAILED_CODE, args))
        }
    }
}

/// 扫描一遍盘、在快照里找这条实例（**复制**用：它本来就要整棵树地读盘，不值得为解析省这一趟）。
///
/// M636：打开目录 / 删除实例改走 [`instance_in_snapshot`]——复用 `CoreHost::published` 那份
/// 已发布快照，不再每次点击重扫全部根。
pub(super) fn find_instance(env: &HostEnv, id: &str) -> Result<InstanceSummary, GateError> {
    game::instances(env)
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| refused(GATE_NOT_IN_SNAPSHOT_CODE, vec![("id", id.to_string())]))
}

/// 从**已发布快照**里取这条实例（M636：零全根扫描）。
///
/// 快照就是界面上的那一份（`CoreHost::send` 留的），所以「用户点得到」与「这里找得到」永远是
/// 同一批。两个边角：
///
/// - **首份快照还没落地**（冷启动 / 扫描线程没回来）⇒ 退回 [`find_instance`] 的同步扫盘。界面
///   此时没有可点的磁贴，这条只可能被快捷键 / 单测触到；冷启动的一次扫描不应该变成「点了没反应」。
/// - 快照非空但**没有这一条** ⇒ [`GateError::Stale`]：多半是在别处被删了，调用方顺手重扫。
pub(super) fn instance_in_snapshot(
    env: &HostEnv,
    snapshot: &[InstanceSummary],
    id: &str,
) -> Result<InstanceSummary, GateError> {
    if let Some(found) = snapshot.iter().find(|entry| entry.id == id) {
        return Ok(found.clone());
    }
    if snapshot.is_empty() {
        return find_instance(env, id);
    }
    Err(GateError::Stale(GateFailure::new(
        GATE_STALE_CODE,
        vec![("id", id.to_string())],
    )))
}

/// 实例**自己那个根**的布局（多根解析在 `host/game`；`Found` 是它私有的扫描结果）。
///
/// 复制路径用：复制本来就要整棵树地读盘，解析成本淹没在复制里。
/// 打开 / 删除用 [`game_of_instance`]（同一份单实例复核，但不扫 `versions/`）。
pub(super) fn game_of(env: &HostEnv, instance: &InstanceSummary) -> GameLayout {
    game::game_for(env, &instance.id)
}

/// 快照条目的根 + 「这一条现在还成不成立」的单实例复核（M636：零全根扫描）。
///
/// 走 `Scan::locate`：档案实例读一次 `profiles.json` 对 id / 版本，`ext-` 实例按 (根, 版本)
/// 哈希定位后只 `inspect` 那一个版本。快照过期 ⇒ [`GateError::StaleReason`]（透传），调用方重扫。
pub(super) fn game_of_instance(
    env: &HostEnv,
    instance: &InstanceSummary,
) -> Result<GameLayout, GateError> {
    // M679：`locate` 交出来的就是「哪条实例 / 哪个版本 / 为什么」的三段，直接透传——
    // 不再套 `GATE_LOCATE_FAILED` 的 `{reason}`（中文逐字不变，英文不再中英混排）。
    game::Scan::locate(env, instance).map_err(GateError::StaleReason)
}

/// 某个根下的版本目录 `versions/<version_id>`（过四道闸）。`game` 必须是那个实例自己的根。
pub(super) fn version_dir_in(game: &GameLayout, version_id: &str) -> Result<PathBuf, GateError> {
    gated_child(&game.versions_dir(), version_id)
}
