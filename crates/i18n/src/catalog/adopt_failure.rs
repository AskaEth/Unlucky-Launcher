//! K8：导入已有版本失败的 **25 条码 → 句子**（core 的 `AdoptProblem` 12 + `AdoptError` 11 +
//! M711 两条缺参码）。
//!
//! M717 的显式 id 导入另加两条（`AdoptFailureImportIdConflict` /
//! `AdoptFailureImportRootNotDiscovered`），宏 [`adopt_import_entries`] 挂在装配链**末尾**——
//! 本域在链中间，往上面插会平移后续所有 key。
//!
//! 码的产地是 core 的 `AdoptProblem::code()` / `AdoptError::code()`（两者各有 `ALL_CODES`）。
//! 模板参数只用 `{version}` / `{path}` / `{dir}` / `{name}` / `{count}`：前四个是**用户数据**
//! （用户机器上的路径、别的启动器的版本 id、用户起的展示名可以是中文），`{count}` 是诊断参数。
//!
//! **细节不上屏**：清单的 serde 行列号、底层 IO 原文、`VersionIdInvalid` 的中文原因、
//! 继承链原文都只留在 `message`（core 的 `Display`）与日志里。中文写法刻意与 core 的
//! `Display` 不同形，于是「原文有没有漏上屏」在渲染用例里可测。
//!
//! 本域挂在装配链**最后**（`java_failure_entries` 之后），金表只追加不重排。

macro_rules! adopt_failure_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── AdoptProblem 十二类（候选不合格）
            AdoptProblemManifestMissing => (
                "Version {version} has no manifest (expected at {path})",
                "版本 {version} 缺少清单（应在 {path}）"
            ),
            AdoptProblemVersionIdInvalid => (
                "This version id cannot be used as a folder name ({version})",
                "这个版本 id 不能当目录名用（{version}）"
            ),
            AdoptProblemManifestUnreadable => (
                "The manifest could not be read ({path})",
                "清单读不出来（{path}）"
            ),
            AdoptProblemManifestInvalidJson => (
                "The manifest is not valid JSON ({path})",
                "清单不是合法 JSON（{path}）"
            ),
            AdoptProblemManifestMissingId => (
                "The manifest has no id field ({path})",
                "清单缺少 id 字段（{path}）"
            ),
            AdoptProblemManifestIdMismatch => (
                "The manifest id does not match the folder name {version} ({path})",
                "清单 id 与目录名 {version} 不一致（{path}）"
            ),
            AdoptProblemDirectoryUnreadable => (
                "This folder could not be read ({path})",
                "目录读不出来（{path}）"
            ),
            AdoptProblemOutsideGameRoot => (
                "This entry resolves outside the game folder and is ignored ({path})",
                "这个条目解析到了游戏目录之外，不跟随（{path}）"
            ),
            AdoptProblemSymlinkUnresolvable => (
                "This symbolic link cannot be resolved ({path})",
                "符号链接解析失败（{path}）"
            ),
            AdoptProblemMissingParent => (
                "Version {dir} inherits from {version}, which is not on disk",
                "版本 {dir} 继承的父版本 {version} 不在盘上"
            ),
            AdoptProblemCircularInheritance => (
                "The inheritance chain forms a cycle",
                "版本继承成环"
            ),
            AdoptProblemInheritanceInvalid => (
                "The inheritance chain could not be resolved",
                "继承链解析失败"
            ),
            // ── AdoptError 十一类（整次调用失败）
            AdoptFailureIo => (
                "Registering the version failed while reading or writing files",
                "登记版本时文件读写失败"
            ),
            AdoptFailureVersionNotFound => (
                "Version {version} is not on disk (no folder at {dir})",
                "版本 {version} 不在盘上（没有目录 {dir}）"
            ),
            AdoptFailureNotAdoptable => (
                "Version {version} cannot be registered ({count} problem(s))",
                "版本 {version} 不能登记（{count} 个问题）"
            ),
            AdoptFailureDuplicateName => (
                "An instance named {name} already exists; pick another name",
                "已有同名实例 {name}，请换一个展示名"
            ),
            AdoptFailureAlreadyRegistered => (
                "Version {version} is already registered as instance {name}",
                "版本 {version} 已经登记为实例 {name}"
            ),
            AdoptFailureTargetNotEmpty => (
                "The run directory already exists and is not empty ({path})",
                "运行目录已存在且非空（{path}）"
            ),
            AdoptFailureTargetInvalid => (
                "The run directory cannot be used",
                "选定的运行目录不可用"
            ),
            AdoptFailureNoFreeRunDir => (
                "No free folder name is left for this instance under {dir}",
                "在 {dir} 下已经找不到空闲的实例目录名"
            ),
            AdoptFailureConfigSurfaceUnsafe => (
                "The configuration folder points outside the launcher data folder ({path})",
                "配置目录指向了启动器数据目录之外（{path}）"
            ),
            AdoptFailureWriteSurfaceInGameTree => (
                "The launcher's data folder overlaps the game folder ({path})",
                "启动器数据目录与游戏目录重叠（{path}）"
            ),
            AdoptFailureVersionsUnreadable => (
                "The versions folder exists but cannot be read ({path})",
                "versions 目录存在但读不出来（{path}）"
            ),
            // ── M711 缺参码（用户数据清洗后为空；模板不含占位符）
            AdoptProblemPathMissing => (
                "The target path is empty or unusable; reopen the version list and try again",
                "目标路径为空或不可用；请重新打开版本列表后再试"
            ),
            AdoptFailurePathMissing => (
                "The target path is empty or unusable; reopen the instance and try again",
                "目标路径为空或不可用；重新打开实例后再试"
            ),
        } }
    };
}

/// M717：外部根导入的两个**显式 id** 失败码。
///
/// 为什么另起一个宏而不是塞进 [`adopt_failure_entries`]：本域在装配链**中间**（`java_failure`
/// 之后、`mods_saves` 之前），往那里追加会平移后面所有 key（金表整片红）。这两个码按「金表只
/// 追加」的纪律挂**链尾**（`field_missing_entries` 之后），金表对应 `golden/tail17.rs`。
///
/// 两条模板都**没有占位符**：码对应的参数是实例 id / 根路径，但它们只留在 core 的 `Display`
/// 与 `--json` 里，不上屏（导入失败时用户要做的是「删除实例或换 id / 换根」）。
macro_rules! adopt_import_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── M717 显式 id 导入（模板无占位符）
            AdoptFailureImportIdConflict => (
                "That instance id is already bound to a different version or name; remove it or import with another id",
                "这个实例 id 已经绑定了别的版本或名字；请删除它或换一个 id 再导入"
            ),
            AdoptFailureImportRootNotDiscovered => (
                "This game folder is not one of the discovered roots; move it next to the configured .minecraft (or set core.game_home) and retry",
                "这个游戏目录不在已发现的根里；请把它放到配置的 .minecraft 同级（或设置 core.game_home）后重试"
            ),
        } }
    };
}

pub(crate) use adopt_failure_entries;
pub(crate) use adopt_import_entries;
