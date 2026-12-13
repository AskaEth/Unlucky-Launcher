//! 金表第十一段：K8 导入已有版本失败的 **25 条**文案（`AdoptProblem` 12 + `AdoptError` 11 +
//! M711 两条缺参码）。
//!
//! 顺序 = `catalog/adopt_failure.rs` 的声明顺序 = [`super::rows`] 链尾（`tail10` 之后）。
//! 与其它段一样**只追加**：重排会让这一整片逐字节断言变红。

pub(super) const ROWS: &[(&str, &str, &str)] = &[
    (
        "AdoptProblemManifestMissing",
        "Version {version} has no manifest (expected at {path})",
        "版本 {version} 缺少清单（应在 {path}）",
    ),
    (
        "AdoptProblemVersionIdInvalid",
        "This version id cannot be used as a folder name ({version})",
        "这个版本 id 不能当目录名用（{version}）",
    ),
    (
        "AdoptProblemManifestUnreadable",
        "The manifest could not be read ({path})",
        "清单读不出来（{path}）",
    ),
    (
        "AdoptProblemManifestInvalidJson",
        "The manifest is not valid JSON ({path})",
        "清单不是合法 JSON（{path}）",
    ),
    (
        "AdoptProblemManifestMissingId",
        "The manifest has no id field ({path})",
        "清单缺少 id 字段（{path}）",
    ),
    (
        "AdoptProblemManifestIdMismatch",
        "The manifest id does not match the folder name {version} ({path})",
        "清单 id 与目录名 {version} 不一致（{path}）",
    ),
    (
        "AdoptProblemDirectoryUnreadable",
        "This folder could not be read ({path})",
        "目录读不出来（{path}）",
    ),
    (
        "AdoptProblemOutsideGameRoot",
        "This entry resolves outside the game folder and is ignored ({path})",
        "这个条目解析到了游戏目录之外，不跟随（{path}）",
    ),
    (
        "AdoptProblemSymlinkUnresolvable",
        "This symbolic link cannot be resolved ({path})",
        "符号链接解析失败（{path}）",
    ),
    (
        "AdoptProblemMissingParent",
        "Version {dir} inherits from {version}, which is not on disk",
        "版本 {dir} 继承的父版本 {version} 不在盘上",
    ),
    (
        "AdoptProblemCircularInheritance",
        "The inheritance chain forms a cycle",
        "版本继承成环",
    ),
    (
        "AdoptProblemInheritanceInvalid",
        "The inheritance chain could not be resolved",
        "继承链解析失败",
    ),
    (
        "AdoptFailureIo",
        "Registering the version failed while reading or writing files",
        "登记版本时文件读写失败",
    ),
    (
        "AdoptFailureVersionNotFound",
        "Version {version} is not on disk (no folder at {dir})",
        "版本 {version} 不在盘上（没有目录 {dir}）",
    ),
    (
        "AdoptFailureNotAdoptable",
        "Version {version} cannot be registered ({count} problem(s))",
        "版本 {version} 不能登记（{count} 个问题）",
    ),
    (
        "AdoptFailureDuplicateName",
        "An instance named {name} already exists; pick another name",
        "已有同名实例 {name}，请换一个展示名",
    ),
    (
        "AdoptFailureAlreadyRegistered",
        "Version {version} is already registered as instance {name}",
        "版本 {version} 已经登记为实例 {name}",
    ),
    (
        "AdoptFailureTargetNotEmpty",
        "The run directory already exists and is not empty ({path})",
        "运行目录已存在且非空（{path}）",
    ),
    (
        "AdoptFailureTargetInvalid",
        "The run directory cannot be used",
        "选定的运行目录不可用",
    ),
    (
        "AdoptFailureNoFreeRunDir",
        "No free folder name is left for this instance under {dir}",
        "在 {dir} 下已经找不到空闲的实例目录名",
    ),
    (
        "AdoptFailureConfigSurfaceUnsafe",
        "The configuration folder points outside the launcher data folder ({path})",
        "配置目录指向了启动器数据目录之外（{path}）",
    ),
    (
        "AdoptFailureWriteSurfaceInGameTree",
        "The launcher's data folder overlaps the game folder ({path})",
        "启动器数据目录与游戏目录重叠（{path}）",
    ),
    (
        "AdoptFailureVersionsUnreadable",
        "The versions folder exists but cannot be read ({path})",
        "versions 目录存在但读不出来（{path}）",
    ),
    (
        "AdoptProblemPathMissing",
        "The target path is empty or unusable; reopen the version list and try again",
        "目标路径为空或不可用；请重新打开版本列表后再试",
    ),
    (
        "AdoptFailurePathMissing",
        "The target path is empty or unusable; reopen the instance and try again",
        "目标路径为空或不可用；重新打开实例后再试",
    ),
];
