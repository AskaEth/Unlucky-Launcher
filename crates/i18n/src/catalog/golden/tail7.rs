//! 金表的第 七 段（tail6.rs 之后，M692 的导入告警 / 致命失败原因句）。
//!
//! 为什么新开一段：`tail6.rs` 收在 333 行，24 条导入句子追加进去会越 400 行硬线。口径与前面六段
//! 完全一致——**只追加、不改既有行**，顺序即 `Key::ALL` 的续段；拼装见 `golden.rs` 的 `rows()`。
//!
//! 本段内容：`catalog/pack_import.rs` 链尾那 24 条（4 条导入告警 + 10 类致命失败的各两条：
//! 大类名 + 具体原因）。这些行**不是手抄**：由 `pack_import_entries` 的声明顺序机械导出，
//! 判据是逐字节相等，抄漏一个全角括号就会红。
//!
//! M697：`catalog/net_startup.rs` 的 5 条（两个开关的标题/说明 + 更新开关的适用范围）追加在本段
//! 末尾——它挂在装配链最后的 `pack_import_entries` 之后，所以 `Key::ALL` 的末五行就是它们。

pub(super) const ROWS: &[(&str, &str, &str)] = &[
    (
        "PackImportIssueBaselineUnreadable",
        "The pack baseline at {path} could not be read; this import treats existing files as the user's own.",
        "整合包基线读不出来（{path}），本次按「没有基线」处理：磁盘上已有的同名文件一律算用户自己的。",
    ),
    (
        "PackImportIssueBaselinePackMismatch",
        "The pack baseline belongs to a different pack; this import treats existing files as the user's own.",
        "整合包基线属于另一个整合包，本次按「没有基线」处理：磁盘上已有的同名文件一律算用户自己的。",
    ),
    (
        "PackImportIssueInstanceBound",
        "The instance's run directory now points at {target}.",
        "实例的运行目录已指向 {target}。",
    ),
    (
        "PackImportIssueInstanceBindingFailed",
        "The instance was registered, but its run directory could not be pointed at {target}; point it there before launching.",
        "实例已登记，但没能把运行目录指到 {target}；启动前请手动指过去。",
    ),
    (
        "PackFatalLabelUnsupported",
        "Unsupported pack format",
        "格式不支持",
    ),
    (
        "PackFatalUnsupported",
        "The launcher does not recognise this pack format.",
        "启动器认不出这个整合包的格式。",
    ),
    ("PackFatalLabelMetadata", "Broken manifest", "清单损坏"),
    (
        "PackFatalMetadata",
        "The pack manifest is missing or malformed.",
        "整合包清单缺失或损坏。",
    ),
    (
        "PackFatalLabelTraversal",
        "Path traversal",
        "路径穿越",
    ),
    (
        "PackFatalTraversal",
        "The pack contains a path that escapes the instance directory.",
        "包里有一条会跳出实例目录的路径。",
    ),
    (
        "PackFatalLabelSymlink",
        "Symlink entry",
        "符号链接条目",
    ),
    (
        "PackFatalSymlink",
        "The pack contains a symbolic link entry.",
        "包里含符号链接条目。",
    ),
    (
        "PackFatalLabelLimits",
        "Safety limit exceeded",
        "超出安全限额",
    ),
    (
        "PackFatalLimits",
        "The pack exceeds the launcher's safety limits.",
        "这个包超出了启动器的安全限额。",
    ),
    (
        "PackFatalLabelIo",
        "Local I/O failure",
        "本地 IO 失败",
    ),
    (
        "PackFatalIo",
        "The launcher could not read or write a local file.",
        "启动器读写本地文件失败。",
    ),
    (
        "PackFatalLabelIntegrity",
        "Content does not match the manifest",
        "内容与清单不符",
    ),
    (
        "PackFatalIntegrity",
        "A downloaded file does not match the hash declared in the manifest.",
        "下载到的文件与清单声明的哈希不符。",
    ),
    (
        "PackFatalLabelFetch",
        "Remote fetch failed",
        "远端补全失败",
    ),
    (
        "PackFatalFetch",
        "A required file could not be fetched from the network.",
        "有一个必需文件没能从网上补全。",
    ),
    (
        "PackFatalLabelLoader",
        "Missing loader information",
        "加载器信息不足",
    ),
    (
        "PackFatalLoader",
        "The manifest does not say enough to install its mod loader.",
        "清单里的加载器信息不足以完成安装。",
    ),
    (
        "PackFatalLabelInstance",
        "Instance registration failed",
        "实例登记失败",
    ),
    (
        "PackFatalInstance",
        "The instance could not be registered.",
        "实例没能登记成功。",
    ),
    // ── M697：启动联网三开关（`catalog/net_startup.rs`，链尾）
    (
        "SettingsGeneralSkinFetchLabel",
        "Fetch account skins",
        "抓取账户皮肤",
    ),
    (
        "SettingsGeneralSkinFetchHint",
        "Fetches skins from third-party skin servers on startup and when accounts refresh. Off means no new avatar requests go out; requests already in flight may still finish, and cached skins stay visible.",
        "启动时与账户刷新时从第三方皮肤站抓取皮肤。关掉 = 不再发起新的头像请求；已在途的请求可能仍会完成，已抓到的皮肤仍照常显示。",
    ),
    (
        "SettingsDownloadsPrefetchLabel",
        "Prefetch the version list on startup",
        "启动时预取版本清单",
    ),
    (
        "SettingsDownloadsPrefetchHint",
        "Fetches the version list once at startup (12-hour cache, so a hit sends no request). Off means it is fetched when you first open the Versions page.",
        "启动时先拉一次版本清单（12 小时缓存，命中时不发请求）。关掉 = 第一次打开版本管理页时再拉。",
    ),
    (
        "SettingsUpdateAutoCheckScope",
        "Turning this off stops only the silent update check on startup. The version list and account skins are still fetched, each with its own switch.",
        "关掉只停掉启动时的自更新静默检查；版本清单与账户皮肤仍会按各自的开关抓取。",
    ),
    // ── K6c：诊断包导出失败（`catalog/crash_bundle.rs`，链尾）
    (
        "CrashBundleDirFailed",
        "Could not create the folder {path}: {reason}",
        "无法创建目录 {path}：{reason}",
    ),
    (
        "CrashBundlePackFailed",
        "Could not create the bundle {path}: {reason}",
        "无法创建诊断包 {path}：{reason}",
    ),
    (
        "CrashBundleFinalizeFailed",
        "Could not finish the bundle: {reason}",
        "诊断包收尾失败：{reason}",
    ),
    (
        "CrashBundleEntryFailed",
        "Could not write {entry} into the bundle: {reason}",
        "无法写入 {entry}：{reason}",
    ),
];
