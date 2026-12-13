//! M673：presenter 原生 Toast 句 + 两条 NoticeView 标题的目录条目。
//!
//! 域文件的形状见 [`crate::catalog`] 的「域装配」一节。本域**挂在装配链链尾**（`termination_entries`
//! 之后）：这些 key 的逻辑归属横跨实例 / 启动 / 安装，任何一个既有域都在链中间，往那里追加会平移
//! 其后所有 key（金表是 `Key::ALL` 的逐 index 镜像，会整片红）。所以按纪律挂链尾、金表只追加。
//!
//! 与 presenter 的契约是**字符串码**（`crate::toast` 的 `*_CODE` / `dto::notices` 的
//! `*_CODE`）：条目的顺序与 `Key::ALL` 一致即可，码本身不在这张表里。
//!
//! M676 / M678 的实例失败句（闸门 / 删除清单 / 复制失败）同样挂在本域链尾，码住在 presenter 的
//! `dto::instance_reasons`；M681 的启动失败详情（身份 / 装配链 / spawn）码住在
//! `dto::launch_failure_reasons`。新增时**只追加**，否则金表与 `Key::ALL` 会整片红。

macro_rules! toast_entries {
    ($next:ident, $($rest:ident,)* { $($acc:tt)* }) => {
        $next! { $($rest,)* {
            $($acc)*
            // ── 指令回执（dispatch.rs）
            ToastStopRequested => ("Stop requested", "已请求停止游戏进程"),
            ToastInstanceNotRunning => ("This instance is not running", "这个实例当前没有在跑"),
            ToastInstallAlreadyRunning => (
                "An install is already running: wait for it to finish, or cancel it on the Downloads page first",
                "已有安装正在进行：等它完成，或先在下载页取消后再试"
            ),
            ToastIsolationUpdated => ("Isolation mode updated", "隔离档位已更新"),
            ToastLaunchArgsSaved => ("Launch options saved", "启动参数已保存"),
            // ── 实例删除 / 复制（instance_actions*.rs）
            ToastDeleteWhileRunning => ("The game is running; close it before deleting", "游戏正在运行，先退出再删除"),
            ToastDeleteCleanedStale => (
                "Removed the stale entry (the version folder was already gone)",
                "已清理残留清单项（版本目录已不存在）"
            ),
            ToastDeleteNothingToClean => (
                "The version folder is missing, and there is no such instance in the list",
                "版本目录不存在，清单里也没有这条实例"
            ),
            ToastDuplicateWhileRunning => ("The game is running; close it before duplicating", "游戏正在运行，先退出再复制"),
            ToastLaunchAlreadyRunning => ("This instance is already starting or running", "这个实例已经在启动/运行中"),
            // ── 安装（install.rs）
            ToastInstallDone => ("Install finished; the instance is registered", "安装完成，实例已登记"),
            // ── 版本清单 / 加载器版本（handle.rs）
            ToastVersionListFailed => ("Could not fetch the version list: {reason}", "拉取版本清单失败：{reason}"),
            ToastLoaderVersionsFailed => ("Could not fetch {kind} loader versions: {reason}", "取不到 {kind} 的加载器版本：{reason}"),
            // ── 打开文件夹（instance_actions.rs）
            ToastOpenFolderFailed => ("Could not open the instance folder: {reason}", "打开实例目录失败：{reason}"),
            // ── 删除的失败恢复（instance_actions.rs）
            ToastDeletingInProgress => ("Instance {id} is being deleted", "实例 {id} 正在删除中"),
            ToastSharedRemoved => (
                "Only this entry was removed ({name}): another instance ({sharers}) shares the version folder {dir}, so the files were kept. To delete them for good, deal with the other instance first or clean that folder manually.",
                "已只移除本条档案（「{name}」）：另一个实例（{sharers}）共用版本目录 {dir}，文件已保留。要彻底删除请先处理另一个实例，或手动清理该目录"
            ),
            ToastDeleteDirFailed => ("Could not delete the version folder ({path}): {error}", "删除版本目录失败（{path}）：{error}"),
            ToastDeleteProfileFailed => ("The version folder was deleted, but {reason}", "版本目录已删除，但{reason}"),
            ToastDeleted => ("Deleted instance {name}", "已删除实例「{name}」"),
            ToastDuplicated => ("Duplicated the instance; created {name}", "已复制实例，创建了「{name}」"),
            // ── 启动联网三段（startup_net.rs）。M687：`ToastStartupNetFailed` 已退役（无生产者），
            //    条目保留只为金表 index 不变；现用的是本域链尾三条按失败段的码。
            ToastStartupNetFailed => (
                "Startup network checks did not finish: {names}. The launcher still works{hint}.",
                "启动联网检查未完成：{names}。界面照常可用{hint}。"
            ),
            // ── NoticeView 标题（game.rs / launch.rs）。M722 起由实例页顶部的通知条渲染
            //    （`components/notice.rs`）；关闭键 `NoticeDismiss` 也在本域链尾。
            NoticeIsolationSwitched => ("Isolation mode changed", "隔离档位已切换"),
            NoticeLaunchWarning => ("Launch notice", "启动提示"),
            // ── M676：实例闸门 / 删除清单（presenter `dto::instance_reasons` 的码）
            //    中文句逐字等于改前 `gates.rs` 里那几句；`{name}` 的值自带 Rust Debug 引号。
            ToastGateBadSegment => ("Refused: {name} is not a single directory name", "拒绝：{name} 不是单个目录名"),
            ToastGateParentUnavailable => ("Directory unavailable ({path}): {error}", "目录不可用（{path}）：{error}"),
            ToastGateDirMissing => ("Directory does not exist ({path}): {error}", "目录不存在（{path}）：{error}"),
            ToastGateSymlink => ("Refused: {path} is a symbolic link", "拒绝：{path} 是符号链接"),
            ToastGateNotDirectory => ("Refused: {path} is not a directory", "拒绝：{path} 不是目录"),
            ToastGateOutsideParent => ("Refused: {dir} is not under {path}", "拒绝：{dir} 不在 {path} 之下"),
            ToastGateAlreadyExists => ("Refused: {path} already exists", "拒绝：{path} 已存在"),
            ToastGateMetadataFailed => ("Could not read metadata ({path}): {error}", "读元数据失败（{path}）：{error}"),
            ToastGateNotInSnapshot => ("Instance {id} is not in the snapshot (it may have just been deleted)", "实例 {id} 不在快照里（可能刚被删除）"),
            ToastGateStale => ("Instance {id} is not in the list (it may have been deleted elsewhere); the list is out of date", "实例 {id} 不在列表里（可能刚在别处被删除），列表已过期"),
            ToastGateLocateFailed => ("Could not re-check the instance: {reason}", "{reason}"),
            ToastGateProfilesUnreadableDelete => ("Could not read the instance list, so ULL cannot confirm whether the version folder is shared; delete cancelled: {error}", "读实例清单失败，无法确认版本目录是否还被别的实例共用，已取消删除：{error}"),
            ToastGateProfilesUnreadableCopy => ("Could not read the instance list, so ULL cannot tell whether the new instance id or name is taken; copy cancelled: {error}", "读实例清单失败，无法判断新实例的 id / 名字是否已被占用，已取消复制：{error}"),
            ToastDeleteProfilesReadFailed => ("Could not read the instance list: {error}", "读实例清单失败：{error}"),
            ToastDeleteProfilesWriteFailed => ("Could not write the instance list back: {error}", "实例清单写不回去：{error}"),
            ToastDeleteProfilesReadFailedAfterDir => ("The version folder was deleted, but the instance list could not be read: {error}", "版本目录已删除，但读实例清单失败：{error}"),
            ToastDeleteProfilesWriteFailedAfterDir => ("The version folder was deleted, but the instance list could not be written back: {error}", "版本目录已删除，但实例清单写不回去：{error}"),
            // ── M678：复制失败（`host/instance_actions/duplicate/`；码在 `dto::instance_reasons`）
            ToastDuplicateDiscovered => ("This is a discovered instance (it has no profile of its own); duplicating it would lose the game root it belongs to, so it is not supported", "这是盘上发现的实例（没有自己的档案），复制会丢掉它所属的游戏根，暂不支持"),
            ToastDuplicateNotInProfiles => ("Instance {id} is not in the profile list; duplicating it is not supported", "实例 {id} 不在档案清单里，暂不支持复制"),
            ToastDuplicateManifestMissing => ("The version manifest does not exist ({path}); copy cancelled", "版本清单不存在（{path}），已取消复制"),
            ToastDuplicateConfigReadFailed => ("Could not read the instance settings; copy cancelled: {error}", "读实例设置失败，已取消复制：{error}"),
            ToastDuplicateExhausted => ("All {count} candidate names for instance {id} are taken; copy cancelled", "实例 {id} 的 {count} 个候选名都撞车，已取消复制"),
            ToastDuplicateMkdirFailed => ("Could not create the directory ({path}): {error}", "建目录失败（{path}）：{error}"),
            ToastDuplicateReadDirFailed => ("Could not read the directory ({path}): {error}", "读目录失败（{path}）：{error}"),
            ToastDuplicateMetadataFailed => ("Could not read metadata ({path}): {error}", "读元数据失败（{path}）：{error}"),
            ToastDuplicateCopyFileFailed => ("Could not copy the file ({path}): {error}", "复制失败（{path}）：{error}"),
            ToastDuplicateReadManifestFailed => ("Could not read the version manifest ({path}): {error}", "读版本清单失败（{path}）：{error}"),
            ToastDuplicateManifestInvalidJson => ("The version manifest is not valid JSON ({path}): {error}", "版本清单不是合法 JSON（{path}）：{error}"),
            ToastDuplicateManifestNotObject => ("The version manifest is not a JSON object ({path})", "版本清单不是 JSON 对象（{path}）"),
            ToastDuplicateManifestSerializeFailed => ("Could not serialize the version manifest ({path}): {error}", "版本清单序列化失败（{path}）：{error}"),
            ToastDuplicateWriteManifestFailed => ("Could not write the version manifest ({path}): {error}", "写版本清单失败（{path}）：{error}"),
            ToastDuplicateRemoveOldManifestFailed => ("Could not remove the old version manifest ({path}): {error}", "删旧版本清单失败（{path}）：{error}"),
            ToastDuplicateRenameJarFailed => ("Could not rename the jar file ({path}): {error}", "改 jar 文件名失败（{path}）：{error}"),
            ToastDuplicateWriteConfigFailed => ("Could not write the instance settings: {error}", "写实例设置失败（{error}）"),
            ToastDuplicateWriteProfilesFailed => ("Could not write the instance list back: {error}", "实例清单写不回去（{error}）"),
            ToastDuplicateRolledBack => ("The half-copied folder was rolled back", "副本已回滚"),
            ToastDuplicateRollbackFailed => ("Could not roll back the half-copied folder ({error}); delete {path} manually", "副本回滚失败（{error}），请手动删除 {path}"),
            // ── M679：启动受理 / 复核 与 打开 / 运行目录（码在 `dto::host_reasons`）
            //    中文句逐字等于改前 `launch/target.rs` / `game/refresh/live.rs` /
            //    `opener.rs` / `game/run_dir.rs` 里那几句。
            ToastLaunchSnapshotScanning => ("The instance list is still being scanned; try again in a moment (scanning instances…)", "实例列表还在扫描中，稍等一下再点（正在扫描实例…）"),
            ToastLaunchNotInSnapshot => ("The instance list has no {name} (it may have just been changed elsewhere)", "实例列表里没有 {name}（可能刚在别处被改过）"),
            ToastLaunchAmbiguousName => ("{count} instances are all named {name}, so ULL cannot guess which one you mean — pick that one from the list", "有 {count} 个实例都叫 {name}，不能替你猜——请从列表里点那一条"),
            ToastLaunchProfilesUnreadable => ("Could not read the instance list: {error}", "读实例清单失败：{error}"),
            ToastLaunchInstanceGone => ("Instance {name} is no longer in the instance list (it may have just been deleted elsewhere); the list is out of date", "实例 {name} 已不在实例清单里（可能刚在别处被删掉），列表已过期"),
            ToastLaunchVersionChanged => ("The version bound to instance {name} was changed to {version} (the list still shows {listed}); the list is out of date", "实例 {name} 绑的版本已被改成 {version}（列表里还是 {listed}），列表已过期"),
            ToastLaunchVersionUnavailable => ("Version {version} of instance {name} is no longer usable ({error}); the list is out of date", "实例 {name} 的版本 {version} 已不可用（{error}），列表已过期"),
            ToastLaunchRootGone => ("The game folder that instance {name} belongs to is gone (moved, renamed, or the drive is not mounted); the list is out of date", "实例 {name} 所属的游戏目录已不在（被移走 / 改名 / 盘没挂上），列表已过期"),
            ToastOpenUrlInvalid => ("Not a URL that can be opened: {url}", "不是可打开的网址：{url}"),
            ToastOpenUrlFailed => ("Could not start the browser ({program}): {error}", "拉起浏览器失败（{program}）：{error}"),
            ToastRunDirConfigReadFailed => ("Could not read the instance settings: {error}", "读实例设置失败：{error}"),
            ToastRunDirDeriveFailed => ("Could not derive the game folder: {error}", "派生运行目录失败：{error}"),
            // ── M681：启动失败详情（`dto::launch_failure_reasons` 的码）
            //    中文句逐字等于改前 `host/identity.rs` / `host/launch/build.rs` / `host/launch.rs`
            //    里那几句；`{error}` 是 core / io 的原话，`{name}`/`{key}` 是用户数据。
            //    唯一偏离：`account_not_found` 去掉旧句的反引号（渲染层无内联代码通道，反引号会原样
            //    上屏；与 M679 同一口径），其余逐字相同。
            LaunchFailureAccountNotFound => ("No such account: {key}", "找不到账户 {key}"),
            LaunchFailureAccountsAmbiguous => (
                "There are {count} accounts; pick one on the Accounts page before launching",
                "有 {count} 个账户，请在账户页选一个再启动"
            ),
            LaunchFailureOfflineParse => ("Could not resolve the offline account: {error}", "离线账户解析失败：{error}"),
            LaunchFailureMsCredentialsMissing => (
                "The Microsoft credentials for account {name} are missing or of the wrong type; sign in again",
                "账户 {name} 的微软凭据缺失或类型不符，请重新登录"
            ),
            LaunchFailureMsUnavailable => ("Microsoft sign-in is unavailable: {error}", "微软登录不可用：{error}"),
            LaunchFailureMsTokenRefresh => ("Could not refresh the Microsoft token: {error}", "微软令牌刷新失败：{error}"),
            LaunchFailureMsIdentityConvert => ("Could not convert the Microsoft identity: {error}", "微软身份转换失败：{error}"),
            LaunchFailureAuthlibCredentialsMissing => (
                "The third-party credentials for account {name} are missing or of the wrong type",
                "账户 {name} 的第三方凭据缺失或类型不符"
            ),
            LaunchFailureAuthlibIdentityConvert => ("Could not convert the third-party identity: {error}", "第三方身份转换失败：{error}"),
            LaunchFailureManifestRead => ("Could not read the version manifest ({path}): {error}", "{path}：{error}"),
            LaunchFailureManifestParse => ("Could not parse the version manifest ({path}): {error}", "{path}：{error}"),
            LaunchFailureInheritance => ("The inheritance chain is broken: {error}", "{error}"),
            LaunchFailureInstanceConfig => ("The instance settings could not be read: {error}", "{error}"),
            LaunchFailureIsolation => ("The isolated game folder could not be prepared: {error}", "{error}"),
            LaunchFailureSpawn => ("The game process could not be started: {error}", "{error}"),
            // ── M683：内容安装摘要 / 依赖计划失败（`dto::content_reasons` 的码）
            //    中文句逐字等于改前 `host/addon/plan.rs`（report / describe / unresolved_note /
            //    summary）与 `host/addon/install.rs`（run 的三条本地失败）里那几句；`{message}`
            //    是 core 的原话，其余是计数 / 项目键 / 路径等用户数据。
            //    旧 `detail` 是多句用「：」「；」拼的一行，这里每句一条；界面换行画。
            ContentInstallReportIncompatible => (
                "Not available for this version/loader ({count})",
                "不兼容所选版本/加载器 {count} 个"
            ),
            ContentInstallReportUnreachable => (
                "Could not fetch (network or missing project): {count}",
                "取不到（网络 / 项目不存在）{count} 个"
            ),
            ContentInstallReportAlreadyInstalled => (
                "Installed {count} files (already downloaded files are kept)",
                "已装入 {count} 个文件（已下好的不回滚）"
            ),
            ContentInstallReportSkippedPresent => (
                "Skipped {count} files that already existed",
                "跳过 {count} 个已存在的文件"
            ),
            ContentInstallReportTruncated => (
                "Dependency depth exceeded the limit; not expanded: {items}",
                "依赖层数超过上限，未展开：{items}"
            ),
            ContentInstallReportRetryOnly => (
                "You can retry just these {count}: {items}",
                "可只重试这 {count} 个：{items}"
            ),
            ContentInstallDescribe => ("{project} ({message})", "{project}（{message}）"),
            ContentInstallDescribeRequired => (
                "{project} ({message}; required by {required_by})",
                "{project}（{message}；被 {required_by} 要求）"
            ),
            ContentInstallVersionMissing => (
                "no version given (required by {parent})",
                "未给版本（被 {parent} 要求）"
            ),
            ContentInstallUnresolvedItem => (
                "{what} (required by {parent})",
                "{what}（被 {parent} 要求）"
            ),
            ContentInstallUnresolvedNote => (
                "{count} required dependencies only gave a version/file name and no project id, so they cannot be resolved automatically",
                "有 {count} 条必备前置只给了版本/文件名、没有项目 id，无法自动解析"
            ),
            ContentInstallNothing => ("Nothing to install", "没有要装的文件"),
            ContentInstallDependencyLine => (
                "{file} (dependency, required by {required_by})",
                "{file}（前置，被 {required_by} 要求）"
            ),
            ContentInstallInstalled => ("Installed {count} files", "装了 {count} 个文件"),
            ContentInstallInstalledWithDeps => (
                "Installed {count} files (including {dependencies} dependencies)",
                "装了 {count} 个文件（含 {dependencies} 个前置）"
            ),
            ContentInstallSkipped => (
                "Skipped {count} (already present in the folder; not downloaded again): {names}",
                "跳过 {count} 个（目录里已存在，没有重复下载）：{names}"
            ),
            ContentInstallKindUnsupported => (
                "This content type cannot be installed as a single file",
                "该内容类型不支持单文件装入"
            ),
            ContentInstallMkdirFailed => (
                "Could not create the directory {path}: {error}",
                "建目录 {path} 失败：{error}"
            ),
            ContentInstallCurseforgeUnsupported => (
                "CurseForge file resolution is not wired up (it needs the keyed file endpoint; see “What was not verified” in the report)",
                "CurseForge 的文件解析未接通（要带 key 的文件端点；见报告「没验的部分」）"
            ),
            ContentInstallNothingToDownload => ("Nothing to download", "没有要下载的文件"),
            ContentInstallDownloadPlan => (
                "{count} files (including {dependencies} dependencies)",
                "{count} 个文件（含 {dependencies} 个前置）"
            ),
            ContentInstallFile => ("Installed {file}", "装了 {file}"),
            // ── M684：版本安装（`dto::install_reasons` 的码）
            //    中文句逐字等于改前 `host/install.rs` / `install/routes.rs` /
            //    `install_processors.rs` 里那几句；`{error}` / `{message}` / `{hint}` 是
            //    core / io 的原话，`{name}`/`{version}`/`{path}`/`{label}`/`{loader}` 是用户数据。
            InstallCancelled => (
                "Cancelled: the remaining files were not started; finished files are kept (a reinstall resumes), and no instance was registered",
                "已取消：剩下的文件没有开始下载，已下好的文件保留（重装续用），实例未登记"
            ),
            InstallNoVersion => ("No version selected", "没有选择版本"),
            InstallUnsupportedLoader => (
                "{loader} does not have an install pipeline yet (currently supported: vanilla + Fabric/Quilt/Forge/NeoForge/LiteLoader); if another launcher has already installed this version, you can import it read-only from the Instances page (“Import existing version”, no files copied); otherwise switch to a supported loader.",
                "{loader} 还没有接入安装管线（目前支持原版 + Fabric/Quilt/Forge/NeoForge/LiteLoader）；如果别的启动器已经装好了这个版本，可以在实例页用「导入已有版本」把它只读接进来（不复制文件），否则请换成受支持的加载器。"
            ),
            InstallMeterLock => ("The progress lock failed", "进度锁失效"),
            InstallStagePlanning => ("Resolving the version manifest…", "正在解析版本清单…"),
            InstallStageRegistering => ("Registering the instance…", "正在登记实例…"),
            InstallFinished => ("Installed {name} ({loader})", "已安装 {name}（{loader}）"),
            InstallRegisterFailed => ("Could not register the instance: {error}", "登记实例失败：{error}"),
            InstallError => ("Install failed: {error}", "{error}"),
            InstallErrorHint => ("{error} ({hint})", "{error}（{hint}）"),
            InstallIncomplete => (
                "{failed} files failed to download (out of {total}): {details}",
                "{failed} 个文件没下成（共 {total} 个）：{details}"
            ),
            InstallLogHint => ("Log: {path}", "日志：{path}"),
            InstallPlanIncomplete => (
                "Version {version} cannot be installed completely: {warnings}",
                "版本 {version} 装不全：{warnings}"
            ),
            InstallStageDownloading => (
                "Starting download of {count} files…",
                "开始下载 {count} 个文件…"
            ),
            InstallUnknownLoader => ("Unknown loader {loader}", "未知加载器 {loader}"),
            InstallStageLoaderDownloading => (
                "Starting download of loader libraries ({count} files)…",
                "开始下载加载器库（{count} 个文件）…"
            ),
            InstallProcessorsPlanning => (
                "Building the installer processor plan…",
                "正在组 installer 处理器计划…"
            ),
            InstallProcessorsLibraries => (
                "Downloading installer libraries ({count} files)…",
                "下载 installer 依赖库（{count} 个文件）…"
            ),
            InstallProcessorsRunning => (
                "Running installer processors 0/{total} ({java})…",
                "运行 installer 处理器 0/{total}（{java}）…"
            ),
            InstallProcessorsDone => (
                "Installer processors finished ({executed} steps run, {skipped} skipped); writing the version manifest…",
                "installer 处理器完成（执行 {executed} 步、跳过 {skipped} 步），正在写入版本清单…"
            ),
            InstallProcessorsStep => (
                "Installer processor {index}/{total}: {label} ({ms} ms)",
                "installer 处理器 {index}/{total}：{label}（{ms} ms）"
            ),
            InstallProcessorsStepSkipped => (
                "Installer processor {index}/{total}: {label} (output already present, skipped)",
                "installer 处理器 {index}/{total}：{label}（产物已就绪，跳过）"
            ),
            InstallProcessorsError => ("{message} ({kind})", "{message}（{kind}）"),
            InstallProcessorsErrorHint => (
                "{message} ({kind}); suggestion: {hint}",
                "{message}（{kind}）；建议：{hint}"
            ),
            InstallJavaMissing => (
                "Running the installer needs {required}, but no usable Java runtime was found; install a managed JDK on the Java page, or point JAVA_HOME at a usable JDK (managed folder {managed})",
                "跑 installer 需要 {required}，但一个可用的 Java 运行时都没找到；请到「Java」页安装托管 JDK，或把 JAVA_HOME 指向可用的 JDK（托管目录 {managed}）"
            ),
            InstallLibrariesFailed => (
                "Installer libraries did not all download ({failed} failed out of {total}): {details}",
                "installer 依赖库没下全（{failed} 个失败，共 {total} 个）：{details}"
            ),
            InstallMetadataMissing => (
                "{loader} {version} needs installer processors, but no install profile / installer path was available; run it again (the metadata cache may be incomplete)",
                "{loader} {version} 需要跑 installer processors，但没拿到 install profile / installer 路径；重跑一次即可（元数据缓存可能不完整）"
            ),
            // ── M685：设置页写盘 / 类型转换与自更新开关（`dto::settings_reasons` 的码）
            //    中文句逐字等于改前 `host/settings.rs` / `host/update_state.rs` 里那几句；
            //    `{error}` 是语言中立机器串（io 走 kind+errno），`{key}`/`{value}`/`{path}` 是用户数据。
            SettingWriteFailed => ("Could not write {key}: {error}", "设置 {key} 失败：{error}"),
            SettingSaveFailed => ("Could not save settings: {error}", "保存设置失败：{error}"),
            SettingValueBoolRequired => (
                "{key} needs true or false, got {value}",
                "{key} 需要布尔值：{value}"
            ),
            SettingValueIntRequired => (
                "{key} needs an integer, got {value}",
                "{key} 需要整数：{value}"
            ),
            SettingValueFloatRequired => (
                "{key} needs a finite number, got {value}",
                "{key} 需要有限数字：{value}"
            ),
            SettingRegionCacheClearFailed => (
                "Could not clear the region cache: {error}",
                "清地区缓存失败：{error}"
            ),
            UpdateAutoCheckWriteRefused => (
                "Writing update.auto_check was refused: {error}",
                "写 update.auto_check 被拒：{error}"
            ),
            UpdateAutoCheckNotSaved => (
                "update.auto_check was not saved (the config is read-only or the file is untrusted)",
                "update.auto_check 没有落盘（配置只读或文件不可信）"
            ),
            UpdateConfigWriteFailed => (
                "Could not write {path}: {error}",
                "写 {path} 失败：{error}"
            ),
            // ── M686：版本清单 / 加载器版本的失败类别（`dto::versions_reasons` 的码）
            //    改前这两条把 core 的中文整句塞进 `{reason}`（模板外面还再拼一次前缀）。现在失败
            //    类别由 key 承载，参数只剩 ASCII 数据（`{kind}` 是品牌名、`{version}` 是版本号），
            //    `{reason}` 不再承载中文；旧中文整句只留在 `prose`（认不出码时画它）。
            ToastVersionListFailedNetwork => (
                "Could not fetch the version list: the network is unreachable",
                "拉取版本清单失败：网络不可用"
            ),
            ToastVersionListFailedContent => (
                "Could not fetch the version list: the manifest content is unusable",
                "拉取版本清单失败：清单内容不可用"
            ),
            ToastVersionListFailedIo => (
                "Could not fetch the version list: the local cache could not be read or written",
                "拉取版本清单失败：本地缓存读写失败"
            ),
            ToastLoaderVersionsFailedNetwork => (
                "Could not fetch {kind} loader versions: the network is unreachable",
                "取不到 {kind} 的加载器版本：网络不可用"
            ),
            ToastLoaderVersionsFailedContent => (
                "Could not fetch {kind} loader versions: the loader metadata is unusable",
                "取不到 {kind} 的加载器版本：加载器元数据不可用"
            ),
            ToastLoaderVersionsFailedNotFound => (
                "Could not fetch {kind} loader versions: none are available for game version {version}",
                "取不到 {kind} 的加载器版本：没有适配 {version} 的版本"
            ),
            ToastLoaderVersionsFailedIo => (
                "Could not fetch {kind} loader versions: the local cache could not be read or written",
                "取不到 {kind} 的加载器版本：本地缓存读写失败"
            ),
            ToastLoaderVersionsFailedUnsupported => (
                "Could not fetch {kind} loader versions: this loader is not supported for that game version",
                "取不到 {kind} 的加载器版本：这个加载器不支持该游戏版本"
            ),
            ToastLoaderVersionsNoGameVersion => (
                "Pick a game version first",
                "没有选择原版版本"
            ),
            // ── M687：启动联网失败按「哪一段」拆成三条码（`dto::startup_net_reasons`）
            //    句子比旧模板短：不再有 `{names}` / `{hint}`，两条重试入口逐条写进模板；参数为空。
            ToastStartupNetVersions => (
                "The startup network check did not finish: the version list could not be fetched. The launcher still works; to retry, open Version management and click Refresh.",
                "启动联网检查未完成：版本清单没取到。界面照常可用；重试请在「版本管理」页点「刷新」"
            ),
            ToastStartupNetUpdate => (
                "The startup network check did not finish: the update check did not complete. The launcher still works; to retry, open Settings → Update and click Check now.",
                "启动联网检查未完成：自更新检查没跑完。界面照常可用；重试请在设置 → 更新里点「立即检查」"
            ),
            ToastStartupNetBoth => (
                "The startup network check did not finish: the version list could not be fetched and the update check did not complete. The launcher still works; to retry, click Refresh on the Version management page, or Check now under Settings → Update.",
                "启动联网检查未完成：版本清单没取到，自更新检查也没跑完。界面照常可用；重试请在「版本管理」页点「刷新」，或在设置 → 更新里点「立即检查」"
            ),
            // ── M722：通知条上的关闭按钮（与标题两条 Notice* 同一族，挂链尾）。
            NoticeDismiss => ("Got it", "知道了"),
        } }
    };
}

pub(crate) use toast_entries;
