//! 金表：`Key::ALL` 顺序 × (en, zh-CN) 的**逐字节快照**（第一列是 `Key::name()`）。
//!
//! ## 它是什么
//!
//! M99 把 `catalog.rs` 的单张条目表按域拆到 `catalog/<域>.rs` 之后，这张表就是「拆分前那一份」
//! 的原样导出：由拆分前的 `Catalog::of(En)` / `Catalog::of(ZhCn)` 逐条 `println!` 出来，
//! 再原封不动抄进来（生成方式见 `tests.rs` 里 `split_keeps_every_translation` 的注释）。
//! M108 在它上面改了 3 条（`NavDownload` / `DownloadTitle` / `DownloadSubtitle`）、追加了 1 条
//! （`NavDownloadExpanded`）；M105/M106/M107 各自追加的条目也都在。金表后来按 400 行硬线拆成
//! 多段（见 [`rows`]），所以**条数以 `Key::ALL` 的 `len()` 为准**——这里不写死数字
//! （写死的那个数已经漂过好几轮）。
//!
//! ## 为什么不是「数条数」
//!
//! 条数相等抓不住任何一种真会发生的坏法：某条译文在搬移时被漏掉、另一条被复制两次，条数照旧。
//! 这张表比的是**全量、逐字节、按声明顺序**的三元组，于是下面四种坏法都会红：
//!
//! | 坏法 | 红在哪 |
//! |---|---|
//! | 某个 key 整条被搬丢 | 条数不等 / 该行 key 名对不上 |
//! | 两条 key 的译文互抄（同 key 被覆盖到别的译文） | 该行 en 或 zh 不等 |
//! | 某条译文改了一个字符 | 该行不等（`assert_eq!` 带原文） |
//! | 域的顺序被调换（`Key` 的 `Ord` 与导出表顺序都靠它） | 该行 key 名对不上 |
//!
//! **抓不住**：译文本身翻得对不对（金表是「拆分前」的快照，它只能证明「没变」）。
//!
//! ## M108 更新了三条、新增了一条（版本管理改名）
//!
//! 用户令（2026-11-04）把这页的显示名从「下载 / Downloads」改成「版本管理 / Version management」：
//! `NavDownload` / `DownloadTitle` / `DownloadSubtitle` 三条译文按令改掉，并**新增**
//! `NavDownloadExpanded`（240 展开态的全标签，88 轨放不下 18 字符的英文，见 `catalog/nav.rs`
//! 的「两条 key」一节）。
//!
//! 其余各行仍逐字节等于拆分前那份快照——也就是说这张表现在证明的是「除这几条按令改过的，
//! 其余一字未动」，不再是「整表一字未动」。
//!
//! ## M120 动了实例页那一族（1 条改译文 + 1 条删除 + 28 条新增）
//!
//! 实例页的文案以前是英文基线字面量，M120 全搬进 `catalog/instances.rs`。那一族在装配链
//! **第 2 位**（紧跟 nav），所以这批行是**插在中间**的，不是文件末尾追加：
//!
//! | 动作 | 条目 |
//! |---|---|
//! | 改译文 | `InstancesEmptyBody`（换成详情列真正画的那句） |
//! | 删除 | `InstancesLastPlayed`（M117 加的整句，从未接线；页面是「标签 + 值」的元信息卡） |
//! | 新增 | `InstancesTitle` … `InstancesStageWindow`（页头 / 动作 / 空态 / 元信息标签与值 / 隔离档位 / 运行状态 / 阶段，共 28 条） |
//!
//! 位置跟着族走这个事实本身就是判据：金表是 `Key::ALL` 的逐 index 镜像，
//! 「为把新 key 排到文件末尾而去重排别人的族」会让这里整片红。
//!
//! ## 表数据
//!
//! 下面是第一段（`GOLDEN`）；其余段见 [`rows`] 链里的 `tail*`。
pub(super) const GOLDEN: &[(&str, &str, &str)] = &[
    ("NavInstances", "Instances", "实例"),
    ("NavDownload", "Versions", "版本管理"),
    ("NavDownloadExpanded", "Version management", "版本管理"),
    ("NavLogs", "Logs", "日志"),
    ("NavSettings", "Settings", "设置"),
    ("NavCollapse", "Collapse the navigation rail", "折叠导航轨"),
    ("NavExpand", "Expand the navigation rail", "展开导航轨"),
    ("InstancesNew", "New instance", "新建实例"),
    ("InstancesImport", "Import", "导入"),
    ("InstancesBack", "Back to instances", "返回实例列表"),
    ("InstancesPlay", "Play", "启动"),
    ("InstancesEmptyTitle", "No instance selected", "未选择实例"),
    ("InstancesEmptyBody", "Pick an instance on the left to see its version, loader and launch options.", "在左侧选择一个实例，查看它的版本、加载器与启动选项。"),
    ("InstancesTitle", "Instances", "实例"),
    ("InstancesSubtitle", "Local versions and their mod loaders", "本地版本与它们的模组加载器"),
    ("InstancesAllTitle", "ALL INSTANCES", "全部实例"),
    ("InstancesStop", "Stop", "停止"),
    ("InstancesDuplicate", "Duplicate", "复制"),
    ("InstancesOpenFolder", "Open folder", "打开文件夹"),
    ("InstancesDelete", "Delete", "删除"),
    ("InstancesNarrowNote", "Below 840 px the list and the detail share one column, so opening an instance replaces this screen (full-page switch). Widen the window to see both panes again.", "窗口窄于 840 像素时，列表与详情共用一列：打开一个实例会整页替换这一屏（整页切换）。把窗口拉宽就能重新同时看见两栏。"),
    ("InstancesMetaVersion", "VERSION", "版本"),
    ("InstancesMetaLoader", "LOADER", "加载器"),
    ("InstancesMetaMemory", "MEMORY", "内存"),
    ("InstancesMetaJava", "JAVA", "Java"),
    ("InstancesMetaMods", "MODS", "模组"),
    ("InstancesMetaIsolation", "ISOLATION", "隔离方式"),
    ("InstancesMetaVersionId", "VERSION ID", "版本标识"),
    ("InstancesMetaFiles", "FILES", "文件"),
    ("InstancesMetaLastPlayed", "LAST PLAYED", "上次游玩"),
    ("InstancesPresentOnDisk", "Present on disk", "已在磁盘上"),
    ("InstancesMissing", "Missing", "缺失"),
    ("InstancesNeverPlayed", "Never", "从未游玩"),
    ("InstancesIsolationIsolated", "Isolated", "独立目录"),
    ("InstancesIsolationShared", "Shared", "共用目录"),
    ("InstancesRunning", "Running · pid {pid}", "运行中 · pid {pid}"),
    ("InstancesFailed", "Launch failed · {reason}", "启动失败 · {reason}"),
    ("InstancesCrashed", "the game crashed (exit {code})", "游戏崩溃（退出码 {code}）"),
    ("InstancesSilentFailed", "exit 0, but never started", "退出码 0，没起来"),
    ("InstancesStageDownload", "Downloading", "下载中"),
    ("InstancesStageVerify", "Verifying", "校验中"),
    ("InstancesStageLaunch", "Starting", "启动中"),
    ("InstancesStageWindow", "Waiting for window", "等待游戏窗口"),
    ("InstancesLaunchTitle", "LAUNCH OPTIONS", "启动参数"),
    ("InstancesLaunchJvm", "JVM arguments", "JVM 参数"),
    ("InstancesLaunchJvmHint", "Space separated, quotes allowed. Empty = follow the global extra JVM arguments (both are sent; on duplicates the instance wins).", "空格分隔、支持引号。留空 = 跟随全局附加 JVM 参数（两者叠加下发，同名选项实例赢）。"),
    ("InstancesLaunchGame", "Game arguments", "游戏参数"),
    ("InstancesLaunchGameHint", "Appended last, so they override earlier game arguments. Empty = nothing appended.", "追加在命令行最后，可覆盖前面的游戏参数。留空 = 不追加。"),
    ("InstancesLaunchMemory", "Max memory (MiB)", "最大内存（MiB）"),
    ("InstancesLaunchMemoryHint", "Empty = follow the global default ({default} MiB).", "留空 = 跟随全局默认（{default} MiB）。"),
    ("InstancesLaunchJava", "Java executable", "Java 可执行文件"),
    ("InstancesLaunchJavaHint", "Empty = follow the global setting, then auto-pick (managed > JAVA_HOME > PATH).", "留空 = 跟随全局设置，再退到自动挑选（托管 > 环境变量 > 系统路径）。"),
    ("InstancesLaunchBackend", "Graphics backend", "图形后端"),
    ("InstancesLaunchBackendGated", "Requires MC {min}+ (this instance: {version}). The flag is not sent on this version.", "需游戏版本 {min} 及以上（本实例 {version}），这个版本不会下发该参数。"),
    ("InstancesLaunchEffective", "Effective: {value}", "生效：{value}"),
    ("InstancesBackendDefault", "Default", "默认"),
    ("InstancesBackendOpengl", "OpenGL", "OpenGL 后端"),
    ("InstancesBackendVulkan", "Vulkan", "Vulkan 后端"),
    ("InstancesLaunchSave", "Save", "保存"),
    ("InstancesLaunchReset", "Reset to global", "恢复跟随全局"),
    ("AdoptTitle", "Import an existing version", "导入已有版本"),
    ("AdoptSubtitle", "Register versions another launcher already installed. Nothing is copied: versions, libraries and assets stay where they are.", "把别的启动器已经装好的版本登记成实例。不复制任何东西：versions / libraries / assets 原地不动。"),
    ("AdoptScanning", "Scanning versions/…", "正在扫描 versions/…"),
    ("AdoptEmpty", "No version found under {dir}. Install one here, or point the game folder at the .minecraft another launcher uses.", "在 {dir} 下一个版本都没找到。可以用本启动器装一个，或者把游戏目录指向别的启动器用的那个 .minecraft。"),
    ("AdoptSelectLabel", "Pick a version", "选择版本"),
    ("AdoptReady", "Ready", "可导入"),
    ("AdoptBlocked", "{count} problem(s)", "{count} 个问题"),
    ("AdoptRegistered", "Already used by {name}", "已被 {name} 使用"),
    ("AdoptTargetLabel", "Where should the game run?", "游戏在哪个目录里跑"),
    ("AdoptTargetInstanceDir", "New folder in ULL data (default)", "ULL 数据区新建目录（缺省）"),
    ("AdoptTargetInstanceDirHint", "mods, saves and config stay out of the other launcher's .minecraft", "mods / saves / config 不会落进别人的 .minecraft"),
    ("AdoptTargetShared", "Share the game folder", "共用游戏目录"),
    ("AdoptTargetSharedHint", "mods, saves and config are written into the other launcher's .minecraft", "mods / saves / config 会写进别人的 .minecraft"),
    ("AdoptTargetVersionDir", "Use the version folder", "用版本目录"),
    ("AdoptTargetVersionDirHint", "player data grows inside versions/<id>", "玩家数据会长在 versions/<id> 里"),
    ("AdoptNameLabel", "Instance name (empty = version id)", "实例名（留空 = 版本 id）"),
    ("AdoptPreview", "Check", "预检"),
    ("AdoptConfirm", "Import", "导入"),
    ("AdoptBack", "Back", "返回"),
    ("AdoptClose", "Close", "关闭"),
    ("AdoptPlanTitle", "Ready to import", "可以导入"),
    ("AdoptPlanRunDir", "Game folder", "运行目录"),
    ("AdoptPlanIsolation", "Isolation", "隔离方式"),
    ("AdoptFailureTitle", "Import failed", "导入失败"),
    ("AdoptProblemCount", "Every reason is listed below:", "全部原因如下："),
    ("AdoptInstanceName", "Instance name", "实例名"),
    ("AdoptDoneTitle", "Imported", "已导入"),
    ("AdoptDoneHint", "It is in the instance list now. Player data will live in the game folder below.", "它已经出现在实例列表里；玩家数据会落在下面这个运行目录。"),
    ("InstancesModsTitle", "MODS", "模组"),
    ("InstancesModsCount", "{enabled} enabled · {disabled} disabled", "{enabled} 启用 · {disabled} 禁用"),
    ("InstancesModsLoading", "Reading mods/…", "正在读取 mods/…"),
    ("InstancesModsEmpty", "No mods here yet — put jars into mods/ and they show up.", "这里还没有模组——把模组文件放进 mods/ 就会出现在这里。"),
    ("InstancesModsMissingDir", "This instance has no mods/ directory yet.", "这个实例还没有 mods/ 目录。"),
    ("InstancesModsRunning", "The game is running — toggles are read-only until it exits.", "游戏正在运行——退出前开关只读。"),
    ("InstancesModsOldBadge", "legacy file", "旧版本残留"),
    ("InstancesModsSkipped", "{count} entries skipped", "跳过 {count} 项"),
    ("InstancesModsFailed", "Could not read mods/: {reason}", "读取 mods/ 失败：{reason}"),
    ("InstancesModsToggleFailed", "Could not toggle {file}: {reason}", "启停 {file} 失败：{reason}"),
    ("InstancesModsReasonRunning", "the game is running", "游戏正在运行"),
    ("InstancesModsReasonInstance", "the instance is gone", "实例已不存在"),
    ("InstancesModsReasonName", "the file name is not usable", "文件名不可用"),
    ("InstancesModsReasonDirectory", "there is no usable mods/ directory", "没有可用的 mods/ 目录"),
    ("InstancesModsReasonMissing", "the file is gone", "文件已不在"),
    ("InstancesModsReasonNotFile", "that is not a regular file", "那不是普通文件"),
    ("InstancesModsReasonCollision", "a file with that name already exists", "同名文件已存在"),
    ("InstancesModsReasonRename", "the rename failed", "改名失败"),
    ("InstancesSavesTitle", "SAVES", "存档"),
    ("InstancesSavesCount", "{worlds} worlds · {shots} screenshots", "{worlds} 个世界 · {shots} 张截图"),
    ("InstancesSavesLoading", "Reading saves/…", "正在读取 saves/…"),
    ("InstancesSavesEmpty", "No worlds or screenshots yet — play once and they show up here.", "还没有世界或截图——玩一次就会出现在这里。"),
    ("InstancesSavesMissingDir", "This instance has no saves/ or screenshots/ directory yet.", "这个实例还没有 saves/ 或 screenshots/ 目录。"),
    ("InstancesSavesWorlds", "WORLDS", "世界"),
    ("InstancesSavesScreenshots", "SCREENSHOTS", "截图"),
    ("InstancesSavesNoWorlds", "No worlds yet.", "还没有世界。"),
    ("InstancesSavesNoScreenshots", "No screenshots yet.", "还没有截图。"),
    ("InstancesSavesWorldIcon", "has icon", "有图标"),
    ("InstancesSavesTimeUnknown", "time unknown", "时间未知"),
    ("InstancesSavesSkipped", "{count} entries skipped", "跳过 {count} 项"),
    ("InstancesSavesOpenFolder", "Open saves folder", "打开存档文件夹"),
    ("InstancesSavesRetry", "Retry", "重试"),
    ("InstancesSavesFailed", "Could not read saves/: {reason}", "读取 saves/ 失败：{reason}"),
    ("InstancesSavesOpenFailed", "Could not open the folder: {reason}", "打开文件夹失败：{reason}"),
    ("InstancesSavesReasonDir", "the directory is not usable", "目录不可用"),
    ("InstancesSavesReasonInstance", "the instance is gone", "实例已不存在"),
    ("InstancesSavesReasonOpen", "the file manager did not start", "文件管理器没起来"),
    ("InstancesSavesRename", "Rename", "重命名"),
    ("InstancesSavesBackup", "Back up", "备份"),
    ("InstancesSavesDelete", "Delete", "删除"),
    ("InstancesSavesRenamePlaceholder", "New name for this world", "这个世界的新名字"),
    ("InstancesSavesRenameConfirm", "Rename", "改名"),
    ("InstancesSavesCancel", "Cancel", "取消"),
    ("InstancesSavesBusy", "Working…", "正在处理…"),
    ("InstancesSavesDeleteTitle", "Delete this world?", "删除这个世界？"),
    ("InstancesSavesDeleteBody", "{dir} and everything inside it will be deleted. This cannot be undone.", "{dir} 和它里面的全部内容都会被删除，且不能撤销。"),
    ("InstancesSavesDeleteConfirm", "Delete world", "删除世界"),
    ("InstancesSavesRenamed", "Renamed {from} → {to}.", "已把 {from} 改名为 {to}。"),
    ("InstancesSavesDeleted", "Deleted {dir}.", "已删除 {dir}。"),
    ("InstancesSavesBackedUp", "Backed up {dir} to {path} ({size}).", "已把 {dir} 备份到 {path}（{size}）。"),
    ("InstancesSavesBackupSkipped", "{count} symlinks skipped", "跳过 {count} 个符号链接"),
    ("InstancesSavesRenameFailed", "Could not rename {file}: {reason}", "重命名 {file} 失败：{reason}"),
    ("InstancesSavesDeleteFailed", "Could not delete {file}: {reason}", "删除 {file} 失败：{reason}"),
    ("InstancesSavesBackupFailed", "Could not back up {file}: {reason}", "备份 {file} 失败：{reason}"),
    ("InstancesSavesReasonUnsafeName", "the name is not usable", "名字不可用"),
    ("InstancesSavesReasonSymlink", "that path is a symbolic link (not followed)", "那个路径是符号链接（不跟随）"),
    ("InstancesSavesReasonMissing", "the world is gone", "那个世界已不在"),
    ("InstancesSavesReasonNotDir", "that is not a directory", "那不是目录"),
    ("InstancesSavesReasonConflict", "a world with that name already exists", "同名世界已存在"),
    ("InstancesSavesReasonBoundary", "that path is outside saves/", "那个路径落在 saves/ 之外"),
    ("InstancesSavesReasonTooLarge", "the world is too large for one zip", "这个世界太大，一个 zip 装不下"),
    ("InstancesSavesReasonWrite", "the write failed", "写盘失败"),
    ("InstancesSavesReasonRunning", "the game is running (exit it first)", "游戏正在运行（先退出再操作）"),
    ("InstancesSavesPreviewNone", "no preview", "未生成预览"),
    ("InstancesSavesPreviewTooLarge", "too large for a preview (over 8 MiB)", "文件过大，未生成预览（超过 8 MiB）"),
    ("InstancesSavesPreviewUnreadable", "the file could not be read", "读不出这张图"),
    ("InstancesSavesPreviewDecode", "not a decodable image", "解不出这张图（可能已损坏或格式不支持）"),
    ("InstancesEmptyNoneTitle", "No instances yet", "还没有实例"),
    ("InstancesEmptyNoneBody", "Nothing has been registered yet. Import a version that is already on disk to get started.", "这里还没有实例。导入一个已经装在盘上的版本就能开始。"),
    ("InstancesAdoptCta", "Import existing version", "导入已有版本"),
    ("InstancesDiscoveredNote", "Discovered in versions/: where it runs is decided by the files that are already there.", "在版本目录里自动发现：它从哪里启动，由盘上已有的文件决定。"),
    ("InstancesDiscoveredRunShared", "Detected instance: it has no mods/ or saves/ of its own, so this launch uses the .minecraft folder (shared).", "自动发现的实例：它的版本目录里没有 mods/ 或 saves/，这次启动按共用目录运行（.minecraft 根目录）。"),
    ("InstancesDiscoveredRunIsolated", "Detected instance: it already has its own mods/ or saves/, so this launch uses its version folder (isolated).", "自动发现的实例：它的版本目录里已经有 mods/ 或 saves/，这次启动按独立目录运行（它自己的版本文件夹）。"),
    ("InstancesSavesSource", "Saves folder: {dir}", "存档目录：{dir}"),
    ("InstancesScanning", "Scanning instances…", "正在扫描实例…"),
    ("InstancesScanStalled", "The instance scan is taking longer than usual.", "扫描实例比平时久。"),
    ("InstancesScanRetry", "Scan again", "重新扫描"),
    // M312 · MODDUP：重复 mod 与前置缺失（判据在 core 的 `addon::mods::report`）。
    // 这 13 行由临时导出器原样打出（`catalog/tests.rs` 的 `m312_dump_new_rows`，用完即删），
    // 不是手抄——金表的判据是逐字节相等，抄漏一个全角括号就红。
    ("InstancesModsProblemsDuplicates", "Same mod installed more than once", "同一个模组装了多份"),
    ("InstancesModsProblemsMissing", "Missing prerequisites", "缺少前置模组"),
    ("InstancesModsDuplicateKeep", "Keep {file} ({version})", "建议保留 {file}（{version}）"),
    ("InstancesModsDuplicateKeepAny", "Keep {file}", "建议保留 {file}"),
    ("InstancesModsDuplicateMore", "{count} copies in total", "一共 {count} 份"),
    ("InstancesModsMissingDeclaredBy", "declared by {file}", "由 {file} 声明"),
    ("InstancesModsMissingCta", "Find it in the mod library", "去模组库找"),
    ("InstancesModsDuplicateKeepBadge", "duplicate · keep this one", "重复 · 建议保留"),
    ("InstancesModsDuplicateDisableBadge", "duplicate · disable this one", "重复 · 建议禁用"),
    ("InstancesModsUnverifiable", "{count} prerequisites are installed but their version cannot be checked", "{count} 项前置已安装，但版本范围判不了"),
    ("InstancesModsOptional", "{count} optional prerequisites are missing (safe to ignore)", "{count} 项可选前置没装（可以不管）"),
    ("InstancesModsOpaque", "{count} files could not be read, so they were skipped", "{count} 个文件读不出元数据，没参与检查"),
    ("InstancesModsProblemCount", "{count} problem(s)", "{count} 个问题"),
    ("InstancesViewTiles", "Tiles", "磁贴"),
    ("InstancesViewList", "List", "列表"),
    ("InstancesTileSmall", "Small", "小"),
    ("InstancesTileMedium", "Medium", "中"),
    ("InstancesTileLarge", "Large", "大"),
    ("InstancesSearchPlaceholder", "Search instances", "搜索实例"),
    ("InstancesSearchEmptyTitle", "No matching instances", "没有匹配的实例"),
    ("InstancesSearchEmptyBody", "Try a shorter piece of the name, or clear the search to see every instance.", "试试更短的名字片段，或者清空搜索看全部实例。"),
    ("InstancesDeleteBody", "{dir} and everything in it will be deleted; this cannot be undone. If another instance uses this version folder, only this instance is removed and the files are kept.", "{dir} 和它里面的全部内容都会被删除，且不能撤销。如果这个版本目录正被别的实例使用，只会移除本条实例，文件会保留。"),
    ("InstancesFilterAll", "All", "全部"),
    ("InstancesFilterConfigured", "This launcher", "本启动器"),
    ("InstancesFilterOfficial", "Official", "官方"),
    ("InstancesFilterExtra", "Other", "其他"),
    ("InstancesSourceConfigured", "This launcher", "本启动器"),
    ("InstancesSourceOfficial", "Official launcher", "官方启动器"),
    ("InstancesSourceExtra", "Another launcher's folder", "其他启动器目录"),
    ("InstancesMetaSource", "SOURCE", "来源"),
    ("InstancesRootPath", "Folder: {dir}", "目录：{dir}"),
    ("InstancesFilterClear", "Clear filters", "清空筛选"),
    ("InstancesSourceEmptyTitle", "No instances from this source", "这个来源下没有实例"),
    ("InstancesSourceEmptyBody", "Pick another source, or clear the filter to see every instance.", "换一个来源，或者清空筛选看全部实例。"),
    ("InstancesScanBusy", "Scanning…", "扫描中…"),
    ("AdoptRootLabel", "Scan this game folder", "扫描这个游戏目录"),
];

/// 金表的**全量**行（本文件 → [`tail`] → [`tail_ai`] → [`tail2`] → [`tail3`] → [`tail4`] →
/// [`tail5`] → [`tail6`] → [`tail7`] → [`tail8`] → [`tail9`] → [`tail10`] →
/// [`tail11`] → [`tail12`] → [`tail13`] → [`tail14`] → [`tail15`] → [`tail16`] → [`tail17`] →
/// [`tail18`] → [`tail19`] → [`tail20`] → [`tail21`] → [`tail22`] → [`tail23`]，
/// 顺序即 `Key::ALL`）。
///
/// 拆成多段只为守 400 行硬线（M157/M159/M197/M334/M392 往金表追加文案后越线）；对调用方是
/// **一条**序列，`catalog/tests.rs` 的逐字节断言不用关心分段。M392 的 107 条诊断文案一段装不下
/// （547 行），所以拆成了 `tail4`（前 54 条）与 `tail5`（其余 53 条）；M400 的 21 条 hint 另开
/// `tail6`（`tail5` 追加进去会到 443 行）；M692 的导入句另开 `tail7`；K6a 的启动失败码另开 `tail8`；
/// K6b 的自更新失败句另开 `tail9`；K7 的 Java / Termux 十句另开 `tail10`；K8 的导入失败
/// 25 句另开 `tail11`；M707 的 Mod 读写失败 6 句 + 存档目录原因 2 句 + M711 的 2 句另开 `tail12`；
/// K8 安装残留的 12 句另开 `tail13`；M709 的写路径三类失败与两个缺参码另开 `tail14`；
/// M712 的四个域缺参码另开 `tail15`；M713 的三个字段级缺参码另开 `tail16`；
/// M717 的显式 id 导入两码另开 `tail17`；M714 的 update / install 四个字段级缺参码另开 `tail18`；
/// M725 的两颗外链按钮另开 `tail19`；M730 的存档写操作三句另开 `tail20`，实例缺参兜底两句另开 `tail21`；
/// M734 的版本行「无版本号」兜底另开 `tail22`；M735 的 CurseForge API Key 六句另开 `tail23`；
/// M737 的设置页额外游戏根十三句另开 `tail24`；M740 的设置页关闭按钮 / 启动页文案另开 `tail25`。
///
/// ⚠️ 加段时**必须**在这里也 chain 上：条数与内容都只能从这一条序列导出（见 [`len`]）。
pub(super) fn rows() -> impl Iterator<Item = &'static (&'static str, &'static str, &'static str)> {
    GOLDEN
        .iter()
        .chain(tail::ROWS.iter())
        .chain(tail_ai::ROWS.iter())
        .chain(tail2::ROWS.iter())
        .chain(tail3::ROWS.iter())
        .chain(tail4::ROWS.iter())
        .chain(tail5::ROWS.iter())
        .chain(tail6::ROWS.iter())
        .chain(tail7::ROWS.iter())
        .chain(tail8::ROWS.iter())
        .chain(tail9::ROWS.iter())
        .chain(tail10::ROWS.iter())
        .chain(tail11::ROWS.iter())
        .chain(tail12::ROWS.iter())
        .chain(tail13::ROWS.iter())
        .chain(tail14::ROWS.iter())
        .chain(tail15::ROWS.iter())
        .chain(tail16::ROWS.iter())
        .chain(tail17::ROWS.iter())
        .chain(tail18::ROWS.iter())
        .chain(tail19::ROWS.iter())
        .chain(tail20::ROWS.iter())
        .chain(tail21::ROWS.iter())
        .chain(tail22::ROWS.iter())
        .chain(tail23::ROWS.iter())
        .chain(tail24::ROWS.iter())
        .chain(tail25::ROWS.iter())
}

/// 金表总行数（`Key::ALL` 的条数）。
///
/// **定义成 `rows().count()`，不是各段 `len()` 相加**：r3 复审实测过一条假绿——把
/// [`rows`] 里的 `chain(tail2::ROWS)` 删掉，`catalog/tests.rs` 仍全绿，因为条数来自一处手工
/// 聚合（仍有 tail2）而内容只遍历 `rows()`（少了 tail2），于是 213/459 行无人看守。
/// 现在条数与内容同源：漏挂一段 ⇒ 条数当场对不上 ⇒ 用例必红。
pub(super) fn len() -> usize {
    rows().count()
}

mod tail;
mod tail2;
mod tail3;
mod tail4;
mod tail5;
mod tail6;
// M692：导入告警 / 致命失败原因句（tail6 已 333 行，24 条追加会越 400）。
mod tail7;
// K6a：启动失败链的 27 条文案（25 条码 + 看门狗两条子句；tail7 已有 177 行）。
mod tail8;
// K6b：自更新失败 17 个 kind 的通用句（tail8 已有 142 行）。
mod tail9;
// K7：Java / Termux 回退链与安装失败的 10 条文案（tail9 已有 92 行）。
mod tail10;
// K8：导入已有版本失败的 25 条文案（tail10 已有 87 行）。
mod tail11;
// M707 + M711：Mod 读写失败 6 条 + 存档目录原因 2 条 + 缺参码 2 条（tail11 已有 133 行）。
mod tail12;
// K8：安装残留的 InstallError 6 条 + ProcessorError 6 条（tail12 已有 56 行）。
mod tail13;
// M709：写路径三类可达失败 + 两个缺参码（tail13 已有 67 行）。
mod tail14;
// M712：launch / crash_bundle / update / pack_import 四个缺参码（tail14 已有 32 行）。
mod tail15;
// M713：`{program}` / `{log_path}` / `{entry}` 三个字段级缺参码（tail15 已有 28 行）。
mod tail16;
// M717：显式 id 导入两码（`adopt_import_entries` 挂在链尾；tail16 已有 20 行）。
mod tail17;
// M714：update 的 `{version}` / `{url}` / `{key}` 与 install 的 `{version}` 缺参码（tail17 之后）。
mod tail18;
// M725：内容详情页的两颗外链按钮（tail18 之后）。
mod tail19;
// M730：存档写操作的三句可操作文案（tail19 之后）。
mod tail20;
// M730：实例闸门 / 清单 / 复制的两个缺参兜底句（tail20 之后）。
mod tail21;
// M734：内容详情页版本行的「无版本号」兜底（tail21 之后）。
mod tail22;
// M735：设置页 CurseForge API Key 行的六句（tail22 之后）。
mod tail23;
// M737：设置页额外游戏根一节的十三句（tail23 之后）。
mod tail24;
// M740：设置页关闭按钮两档 + 启动页两键的文案（tail24 之后）。
mod tail25;
mod tail_ai;
