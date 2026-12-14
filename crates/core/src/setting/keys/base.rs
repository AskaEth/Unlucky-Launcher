//! `core.*` / `instances.mode` / `java.*` 三个基础域（M548 从 `keys.rs` 拆出，那边贴着 400 行硬线）。
//!
//! 登记顺序与拆分前逐项相同：数据目录四键 → 实例默认隔离档 → 下载调优（[`super::download`]）→
//! 代理与 gh-proxy（[`super::proxy`]）→ Java 六键。中间两批仍是各自文件的 `specs()`，这里按原位
//! 拼接，所以整张表的键序与「谁先被登记」都没变。
//!
//! 每条键的语义仍写在它自己的 `doc` 里（那是给界面与 AI 的 JSON Schema `description`，不是本文件的
//! 注释），说明性注释随代码一起搬，一字未改。

use crate::setting::spec::{AiPolicy, SettingSpec};

use super::{download, proxy, DATA_MODES, INSTANCE_MODES, JAVA_INSTALL_ROOT_UNSET, JDK_VENDORS};

/// 三个基础域的全部登记项（主表一行 `.with_all(base::specs())`）。
#[must_use]
pub fn specs() -> Vec<SettingSpec> {
    let mut specs = vec![
        SettingSpec::enumeration(
            "core.data_mode",
            "portable",
            DATA_MODES,
            AiPolicy::sensitive(),
            "数据目录模式：portable（exe 旁）/ standard（系统标准目录）/ custom（自定义）",
        ),
        SettingSpec::path(
            "core.data_custom_root",
            AiPolicy::sensitive(),
            "custom 模式的根目录（必须是绝对路径）",
        ),
        SettingSpec::path(
            "core.launcher_home",
            AiPolicy::sensitive(),
            "显式覆盖启动器数据目录（.ULL 的等价物）",
        ),
        SettingSpec::path(
            "core.game_home",
            AiPolicy::sensitive(),
            "游戏目录（.minecraft），与数据目录分离指定",
        ),
        // D20（research/04 §5.1）：只留一个全局默认档，实例级 override 在
        // `instance_keys::instance_schema`（`isolation`），派生逻辑在 `game::isolation`。
        SettingSpec::enumeration(
            "instances.mode",
            "isolated",
            INSTANCE_MODES,
            AiPolicy::sensitive(),
            "实例默认隔离模式：isolated（运行目录派生 versions/<版本 id>，D20 默认）/ shared（所有实例共用 .minecraft 根）",
        ),
    ];
    // M292：下载调优四键（并发 / 单源尝试次数 / 地区 / 镜像偏好）搬到 [`download`]——主表这一行
    // 代替原先四条 `.with(..)`，登记顺序与搬到那边之前逐项相同。
    specs.extend(download::specs());
    // M197：代理与 gh-proxy 三键（`download.proxy_mode` / `proxy_url` / `gh_proxy`）搬到
    // [`proxy`]——主表这一段的注释也一起搬过去，见那个模块的表格。
    specs.extend(proxy::specs());
    specs.extend([
        SettingSpec::path(
            "java.selected_path",
            AiPolicy::sensitive(),
            "用户选定的 Java 可执行文件路径",
        ),
        SettingSpec::bool(
            "java.auto_install",
            true,
            AiPolicy::audited(),
            // M197：这句会进 AI 工具的 JSON Schema `description`（`catalog.rs` 直接塞 `spec.doc`），
            // 所以必须写**实现真做的事**：缺 Java 时在 Java 页标出推荐版本并可一键安装，
            // 不会自己开始下载（是否下载由用户点「安装」决定）。
            "缺 Java 时在 Java 页标出推荐版本并可一键安装；不会自动下载",
        ),
        // D23：托管 JDK 的落点三模式。语义在 `game::java::location`：
        // 未设置（空串）→ 按 `core.data_mode` 派生（Portable 数据根 / Standard 系统目录）；
        // 设置了 → 覆盖前两者，按 `<vendor>/<version>` 分层。
        SettingSpec::text(
            "java.installRoot",
            JAVA_INSTALL_ROOT_UNSET,
            512,
            AiPolicy::sensitive(),
            "托管 JDK 的自定义安装根（留空 = 按数据目录模式：portable 进数据根、standard 进 %APPDATA%\\Java）；设置后覆盖两者，JDK 落在 <root>/<发行方>/<版本>/",
        ),
        // D23：发行版回退链的用户优先级。空数组 = 按地区默认序
        // （国内 Temurin→Oracle→Microsoft→Zulu；国外 Temurin→Microsoft→Oracle→Zulu）。
        SettingSpec::enum_list(
            "java.vendorPriority",
            JDK_VENDORS,
            AiPolicy::audited(),
            "JDK 发行版优先级（temurin/oracle/microsoft/zulu）；留空按地区默认序，只写几家则其余按默认序补齐",
        ),
        SettingSpec::int(
            "java.default_memory_mb",
            2048,
            (512, 65536),
            AiPolicy::silent(),
            "默认分配给游戏的最大堆内存（MB）",
        ),
        SettingSpec::text(
            "java.extra_args",
            "",
            1024,
            AiPolicy::sensitive(),
            "附加 JVM 参数（原样拼到命令行）",
        ),
    ]);
    specs
}
