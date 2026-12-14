//! 帮助文案（`ull --help` / `ull help <命令>`）。
//!
//! 命令集与 `10-cli-design.md` 对齐；`agent serve|config`（M39 的 MCP server）、`agent ask`
//! （M658 的内置对话 headless 形态）、`mods list|enable|disable` / `saves list` /
//! `screenshots open`（M658 只读列表；M695 启停与截图目录）都在下表。命令面已全部接入
//! （`instances import` 由 M718 补齐）。
//!
//! `instances` 主题的文案在 [`help_instances`]（M718 抽出去守 400 行硬线）。

// `help.rs` 的兄弟文件（不是 `help/` 子目录）：`#[path]` 让模块路径与文件落点一致。
#[path = "help_instances.rs"]
mod help_instances;

/// 总帮助。
#[must_use]
pub const fn general() -> &'static str {
    "\
%prog% · Unlucky-Launcher 命令行（D18）

用法:
  %prog% [全局选项] <命令> [参数]

命令:
  instances list                      列出实例与已安装版本
  instances launch-args <instance> [--jvm T] [--game T] [--memory MB] [--java P]
                     [--backend default|opengl|vulkan] [--clear]
                                      读/写实例级启动参数（不带选项 = 只读；--clear = 全部回跟随全局）
  instances scan                      列出 versions/ 里已铺好的版本（含别的启动器装的）：能不能登记 + 原因
  instances adopt <version-id> [--name N] [--isolation shared|isolated|custom] [--game-dir DIR]
                [--dry-run]           把已铺好的版本登记成实例（只读外部、不搬文件；缺省运行目录
                                      落 ULL 数据区的独立目录；--dry-run 只检查不写盘）
  instances import <path> [--version ID] [--name N] [--isolation …] [--game-dir DIR] [--dry-run]
                                      把别的启动器的游戏根里的版本登记成实例（根必须在发现表里；
                                      重复导入 = 成功且零写入；--dry-run 只检查不写盘）
  mods list <instance>                列出实例运行目录 mods/ 里的文件（只读；含 .disabled / .old）
  mods enable <instance> <file> [--dry-run]
                                      启用一个 mod（去掉 .disabled 后缀；幂等：没改动也退 0）
  mods disable <instance> <file> [--dry-run]
                                      禁用一个 mod（加 .disabled 后缀；--dry-run 只预演不改名）
  saves list <instance>               列出实例运行目录 saves/ 的世界与 screenshots/ 的截图（只读）
  screenshots open <instance>         用系统文件管理器打开实例的 screenshots/（不存在则先建）
  install <version> [--loader X] [--loader-version V] [--name N] [--dry-run]
                                      下载并安装版本本体（--loader fabric|quilt|neoforge|forge|
                                      liteloader 时再叠一层加载器）→ 登记实例；--dry-run 只出计划
  launch <instance> [--dry-run] [--account <name>] [--java <path>] [--username <name>]
                   [--max-memory <MB>] 启动实例；--dry-run 只打印组装后的命令行
  pack import <file> [--target <dir>] [--name N] [--overwrite] [--no-register]
                                      导入整合包（CF manifest.json / Modrinth .mrpack /
                                      MultiMC·Prism 实例）→ 落内容 → 登记实例；
                                      缺文件降级为「部分成功」（退出码 3）
  accounts list                       列出账户（名称 / 轨道 / UUID，**不含凭据**）
  accounts add offline <name>         添加离线账户（HMCL 兼容 UUID）
  accounts add msa                    添加微软账户（设备码交互式登录）
  accounts remove <name>              删除账户（连同凭据）
  sessions list [--limit N]           列出会话记录（倒序）
  logs <sid> [--tail N]               打印会话事件流末尾
  diag <sid> [--tail N]               对会话跑规则引擎诊断
  config get [<key>] [--show-secret]  读配置（生效值；无 key 时输出整份）
  config set <key> <value>            写配置（走 setting schema 校验）
  java list                           列出可用 Java（含每个 JDK 的实际落点）
  java install <major> [--vendor X] [--version V] [--dry-run]
                                      安装托管 JDK（缺省按地区回退链选发行版；
                                      --vendor temurin|oracle|microsoft|zulu|termux 钉死一家；
                                      --version 钉具体版本，--dry-run 只查版本不下载）
  java vendors                        列出各发行版的镜像/支持版本/当前优先级
  agent serve [--stdio] [--port N]    起对外 MCP server（默认 127.0.0.1 的 Streamable HTTP；
                [--allow-write]       --stdio 给 llama.cpp 内置 client 用；默认只读）
  agent config [--port N]             打印 Claude Code / Cursor 的配置样例
  agent ask \"<prompt>\" [--allow-write]
                                      单轮问答（走内置 agent 工具内核；默认只读工具，
                                      --allow-write 才把写工具挂进本次运行）
  update check                        查一次更新（只读：不动任何文件；失败退出码 1）
  update apply [--dest <path>]        下载 → SHA256 校验 → 替换（缺省替换本进程 exe）
  version                             版本 + 系统摘要（同 --version）
  help [命令]                         本帮助

全局选项:
  --json          机器可读输出：成功 {\"ok\":true,\"data\":…}，失败 {\"ok\":false,\"error\":…}
  --data-dir P    覆盖数据根（等价 custom 模式的根目录，即含 .ULL/ 与 .minecraft/ 的父目录）
  --no-color      关闭颜色（v1 输出不含 ANSI，参数保留以兼容脚本）
  --quiet         静默人类可读输出（错误与提示仍进 stderr）
  --help, -h      帮助（有位置参数时按该命令给帮助）
  --version, -V   版本 + 系统摘要（只在子命令**之前**生效：`ull --version`；
                  子命令里的 `--version` 是它自己的旗标，如 `java install <major> --version V`）

退出码: 0 成功（含 mods 启停的幂等 no-op） / 1 用户错误 / 2 内部错误 / 3 部分成功（仅 pack import） / 75 数据根被另一个启动器实例占用（可重试；BSD EX_TEMPFAIL）"
}

/// 单个命令的帮助；未知主题返回 `None`（调用方退回总帮助）。
#[must_use]
pub fn topic(name: &str) -> Option<&'static str> {
    match name {
        "instances" => Some(help_instances::INSTANCES),
        "pack" => Some(
            "\
%prog% pack import <file> [--target <dir>] [--name N] [--overwrite] [--no-register]

导入一个整合包到实例目录。三种格式按优先级探测（形状校验在前，不靠文件名抢）：
  CurseForge  manifestType=minecraftModpack 的 manifest.json + overrides/
  Modrinth    modrinth.index.json + overrides/ client-overrides/（后者胜；
              server-overrides/ 客户端不解压）
  MultiMC     mmc-pack.json（formatVersion 必须为 1）+ instance.cfg + .minecraft/
              （Prism 实例；非加载器 component 会逐项列进报告，不静默丢）

目标目录缺省 = 新实例目录 `<数据根>/.ULL/data/instances/<实例目录名>`（并登记实例，M216 起
  不再落共享 .minecraft 根；目录名是包名/`--name` 经 ASCII 归一化后的结果，如 `Better-MC`）；
  `--target` 可钉到别处（例如某个实例的运行目录）。
两阶段落盘：先 overrides（三方合并：包内原值 / 磁盘现状 / 上次基线），再补远端文件。
  · 用户改过的文件不会被静默覆盖（默认保留，逐条进冲突清单）；`--overwrite` 才用包覆盖
  · 缺文件（断网 / CurseForge files[] 补不出来）可容忍，但结果降级为「部分成功」
  · 目录穿越 / 符号链接 / 清单损坏 / 摘要不符一律整包回滚，目标目录零残留
`--no-register`：只落内容，不写 profiles.json。
退出码：0 成功 / 3 部分成功 / 1 失败（2 内部错误）。
--json：信封恒为 {\"ok\":true,\"data\":{…}}，分流看 data.status 与 data.error.code；
        data.stages 列出实际走过的阶段。",
        ),
        "update" => Some(
            "%prog% update check
%prog% update apply [--dest <path>]

自更新（D50：GitHub Releases 固定清单地址，先只发 stable）。

 check  查一次更新，只读：报告当前版本、渠道、有没有新版（版本号/体积/说明摘要）。
        四种结论分开报，不折叠：up_to_date / available / missing_artifact（有新版但没本平台
        产物，属发布侧漏项）/ 失败（退出码 1，code=update_check_failed）。
 apply  先复查一次（清单只有几 KB），有新版才下载 → 长度 + SHA256 双检 → 原子替换。
        校验不符或替换被占用时**不会**留下暂存文件、也不会破坏现有 exe（自动回滚）。
        缺省替换本进程的 exe：**下次启动生效**（正在跑的这一份仍是旧版本）。
 --dest 钉到别的路径（取证 / 自定义安装位置）。不写 = 本进程 exe。

环境变量 ULL_UPDATE_DIR=<dir> + ULL_UPDATE_TEST_SOURCE=1：改走本地目录源（`<dir>/stable.json`
+ 产物），用于内网手工分发与更新链路的整环取证。**两者都只在带 `update-test-source` feature
编出来的验收构建里生效**（`cargo build --features update-test-source`）；官方发布构建不含这条
路径，设了环境变量也照旧走 GitHub。
--json 输出 {\"data\":{\"status\":…,\"current\":…,\"version\":…}}，脚本按 status 分流。",
        ),
        "install" => Some(
            "\
%prog% install <version> [--loader X] [--loader-version V] [--name N] [--dry-run]

解析版本清单与继承链 → 组下载计划 → 落盘（versions/ assets/ libraries/）→ 登记实例
（profiles.json + config/instances/<id>.json）。已存在且校验通过的文件会跳过，
重复装同一版本不重复下载、不重复建实例。
--dry-run：只输出计划（文件清单 + 总大小 + 每类资源的源选择），不下载、不登记。
--loader：vanilla（缺省）/ fabric / quilt / neoforge / forge / liteloader。装加载器时先生成
versions/<原版>-<加载器>-<版本>/<…>.json（inheritsFrom 父版本 + 主类 + loader 库），
原版没装会先装原版，实例的 versionId 指向 loader 版本。
  optifine 认得出但**没接入安装管线**（要跑外部 Patcher 并原地改 zip），报 loader_unsupported；
  其余认不出的拼法报 loader_unknown —— 两者不是一回事。
  liteloader 的特殊之处：清单是从官方版本表**从零合成**的（mainClass = launchwrapper，
  --tweakClass 追加在父链参数之后），不跑任何外部进程；不叠加载器时只占一个 loader 库。
  <version> 位还可以写**已装的加载器版本 id**（`1.12.2-forge-14.23.5.2860 --loader liteloader`）
  表示「叠在它上面」：原版版本从盘上的继承链读出来，父版本没装会具名报错（不会猜一个原版版本号）。
  只有 liteloader 接受这种叠法，别家给 usage 错误说清「只能叠在原版上」。
--loader-version：加载器版本；缺省取官方默认（Fabric 系首个稳定版，maven 系最新，
  LiteLoader 优先 release 分支、没有则最新快照）。
  Forge 可写 47.2.0 或 1.20.1-47.2.0 两种形态。
  NeoForge/Forge 里需要跑官方 installer processors 的版本会真跑一遍（M35 已实装）：
  缺 Java 时按 D23 的回退链自动装一个托管 JDK；--dry-run 只列出要跑的 processor 与依赖库。
--json：stdout 是单个结果信封 {\"data\":{\"plan\":…,\"result\":…,\"instance\":…}}，
实时进度改走 stderr 的 JSONL（一行一条 {\"event\":\"progress\"|\"file_failed\"}）；
--quiet 时连进度也不打。",
        ),
        "launch" => Some(
            "\
%prog% launch <instance> [--dry-run] [--account <name>] [--java <path>] [--username <name>]
            [--max-memory <MB>]

<instance> 可以是实例 id、实例名，或直接是版本 id。
--dry-run（D18）：只组装命令行并打印，不 spawn 进程、不写会话文件、不刷新令牌，
也不碰版本树（不解压 natives、不建 natives 目录，连缺的目录也不补）；启动器自身的
运行日志（<数据根>/logs/launcher.log）照记，这一点与真实启动一致。
账户：--account <name> 指定账户（玩家名或条目 id）；不给时用唯一账户，一个都没有则回落
离线占位（--username 或 Player），有多个账户会报错并列出候选。
accessToken 一律脱敏（输出里出现的是 <redacted:token>）。",
        ),
        "accounts" => Some(
            "\
%prog% accounts list
%prog% accounts add offline <name>
%prog% accounts add msa
%prog% accounts remove <name>

账户存在 <数据根>/.ULL/data/auth/：accounts.json（可公开元数据）与 credentials.dat（凭据）
**分文件**存放，先写凭据后写元数据、原子写、凭据文件 POSIX 侧 0600。
凭据永不打印：list 只输出名称/轨道/UUID。
add msa 走微软 device-code（用户码打在 stderr，去 https://www.microsoft.com/link 输码）。
微软登录所需配置已内置在官方构建里，装完即可用；仍可用环境变量覆盖（优先于内置值）：
  ULL_MSA_CLIENT_ID=<id> %prog% accounts add msa    每次运行时给（优先于内置值）
  ULL_MSA_CLIENT_ID=<id> cargo build               自己从源码构建时注入，二进制自带
两处都没有时（只有自建且不自带 id 才会这样）命令立刻报「微软登录未配置」（含怎么配），**不会去联网**。
authlib-injector 账户的密码登录留给 GUI（密码进 argv 会泄露，CLI 不开这条通道）。",
        ),
        "sessions" => Some("%prog% sessions list [--limit N]  列出会话索引（按开始时间倒序，缺省 20 条）"),
        "logs" => Some("%prog% logs <sid> [--tail N]  <sid> 允许唯一前缀；输出会话 JSONL 末尾 N 条事件（缺省 200）"),
        "diag" => Some(
            "%prog% diag <sid> [--tail N]  把会话的退出信号与日志喂给规则引擎（内嵌规则集），输出结构化诊断",
        ),
        "config" => Some(
            "\
%prog% config get [<key>] [--show-secret]
%prog% config set <key> <value>

读写 <数据根>/.ULL/config/launcher.json，走 core::setting 的 schema（类型/枚举校验、
原子写）。敏感键 get 时脱敏，--show-secret 才给明文；值先按 JSON 解析，失败按字符串。",
        ),
        "java" => Some(
            "\
%prog% java list                           探测 JAVA_HOME / PATH / 托管目录 / 实例覆盖里的 Java
                                        并打印每个 JDK 的实际落点（managed 项带目录）
%prog% java install <major> [--vendor X] [--version V] [--dry-run]
                                        安装托管 JDK（D13/D23）：回退链查版本 → 下载 → 解压 → 验证
%prog% java vendors                        列出各发行版的镜像/支持版本/当前优先级顺序

指定版本（M280，`--version`）：
  Temurin  temurin  能：打 Adoptium 的「指定版本」端点（不是 latest），版本不存在时列出可用版本
  Oracle   oracle   能：版本串来自镜像目录页（`versions_for` 枚举），选定就用它
  Microsoft microsoft 只能装它内置快照里那一个版本号（当前 21 是 21.0.13.0.2）；写别的版本会报错
  Zulu     zulu     不能：上游只提供 latest；给了 --version 会报错，不会换成别的版本
  Termux   termux   不能：版本由系统包管理器决定
  钉不了的那几家，报错里会写清原因并提示改用 `--vendor temurin`；不会静默回落到最新，
  也不会换一家装个别的版本冒充。`--version` 与 `--vendor` 不匹配时就是「这家没有这个版本」。
  注：全局 `--version`（打印启动器版本）只在子命令**之前**成立：`ull --version` 是版本，
  `ull java install 21 --version 21.0.13+9` 里的是 JDK 版本。
`--dry-run`：只查版本并打印**最终会打哪个版本串 / 哪个 URL**，不下载、不解压、不写盘。

落点（D23 三模式，随 core.data_mode 与设置键 java.installRoot 走）：
  portable（默认）  <数据根>/.ULL/data/java-managed/jdk-<major>-<vendor>/
  standard          Windows %APPDATA%\\Java\\<发行方>\\<版本>\\；macOS ~/Library/Application Support/Java/…
                    Linux $XDG_DATA_HOME/java/…
  custom            设置 java.installRoot 后按 <root>/<发行方>/<版本>/（覆盖前两者）

发行版回退链（D23）：国内 temurin(TUNA) → oracle(华为云→南大) → microsoft(aka.ms)
→ zulu；国外 temurin → microsoft → oracle → zulu。设置 java.vendorPriority 可改顺序
（只写几家也行，其余按默认序补齐）；--vendor 钉死一家、不自动降级。
Termux 上缺省先用系统包（pkg install openjdk-<major>，支持 17/21/25），失败再走归档链；
--vendor termux 只走系统包。每家失败的原因（版本不存在 / 镜像全 4xx / 校验失败）进
--json 的 chain 块与人读的「降级：」行。",
        ),
        "mods" => Some(
            "\
%prog% mods list <instance>
%prog% mods enable <instance> <file> [--dry-run]
%prog% mods disable <instance> <file> [--dry-run]

mods list：列出实例运行目录下 mods/ 里的文件（只读，**不启停、不删改**）。<instance> 可以是
实例 id 或实例名。收条目与跳过原因和 GUI 的实例详情页是同一份 core 扫描：
 · .jar / .jar.disabled / .jar.old 等一律列出（不按扩展名过滤）；.disabled = 禁用；
 · 符号链接 / 非普通文件 / 名字不安全 / 元数据读不出 ⇒ 逐条进 skipped（带稳定 reason）；
 · mods/ 不存在 = 空列表（还没装过 mod，不是错误）；存在但读不了 = 错误。

mods enable/disable：启停 = **在 mods/ 里改名**（.disabled 后缀就是禁用位；不写任何配置）。
改名逻辑在 core::addon::mods::set_enabled，CLI 不重写：
 · 只接受 mods/ 下的裸文件名（不带路径分隔符）；mods/ 是符号链接、目标不是普通文件、
   目标名已被占用（可能是另一个 mod）都拒绝，不覆盖；
 · 已是目标状态是**成功 no-op**：退出码 0，--json 里 changed=false（真改名 changed=true）；
 · --dry-run 跑完同样的守卫并报告 from/to，不落盘（would_change 表示会不会改）。
退出码：0 成功（含 no-op）/ 1 失败。找不到文件时 error.code=mod_not_found；其余失败
error.code=mod_toggle_failed，error.detail.reason 给稳定 id（unsafe_name / mods_dir_unusable /
not_a_regular_file / collision / rename_failed）。
运行目录按实例 isolation > 全局 instances.mode 派生，与 `ull launch` 同一条链（不写盘）。
--json 输出：list 为 {\"data\":{\"instance\",\"name\",\"run_dir\",\"dir\",\"exists\",\"enabled\",
\"disabled\",\"entries\":[…],\"skipped\":[…]}}（entry 带 file/name/enabled/bytes/old）；
enable/disable 为 {\"data\":{\"instance\",\"name\",\"run_dir\",\"dir\",\"file\",\"from\",\"to\",
\"enabled\",\"changed\",\"would_change\",\"already\",\"dry_run\"}}。
",
        ),
        "screenshots" => Some(
            "\
%prog% screenshots open <instance>

用系统文件管理器打开实例运行目录下的 screenshots/。<instance> 可以是实例 id 或实例名。
 · 目录不存在就**先建再开**：新实例还没有截图是常态（游戏第一次按 F2 才建），空文件夹正是
   用户要的答案；创建是幂等、无内容的动作，且与游戏自己的行为一致；
 · 路径已是符号链接 / 被同名文件挡住 ⇒ 拒绝（screenshots_unusable），不跟随链接；
 · 只调 core::platform::opener::open_dir（explorer / open / xdg-open 只在 core 里），CLI
   不写平台分支；不读图片、不删改任何截图；打开失败 error.code=screenshots_open_failed。
 --json 输出 {\"data\":{\"instance\",\"name\",\"run_dir\",\"dir\",\"created\",\"opened\"}}。
",
        ),
        "saves" => Some(
            "\
%prog% saves list <instance>

列出实例运行目录下 saves/ 的世界与 screenshots/ 的截图（只读，**不重命名/删除/备份**）。
 · saves/ 不存在 = 空列表（这个实例还没存过档，不是错误）；不可用（符号链接/读不了）= 错误；
 · 坏条目逐条进 skipped，带 area（saves|screenshots）与稳定 reason；
 · 时间戳是 UTC 毫秒（取不到为 null），人读行显示 RFC-3339。
--json 输出 {\"data\":{\"instance\",\"name\",\"run_dir\",\"dir\",\"exists\",\"worlds\":[…],
\"screenshots_dir\",\"screenshots_exists\",\"screenshots\":[…],\"skipped\":[…],\"counts\":{…}}}。",
        ),
        "agent" => Some(
            "\
%prog% agent serve [--stdio] [--port N] [--host H] [--allow-write|--readonly]
%prog% agent config [--port N]
%prog% agent ask \"<prompt>\" [--allow-write]

把 agent 的工具注册表挂成 **MCP server**（02 文档 §1 的第二形态：同一注册表、同一安全策略、
同一审计）。默认走 Streamable HTTP，只绑回环地址（127.0.0.1，默认端口 47823）；
--stdio 是给 llama.cpp server 的内置 MCP client 用的形态。

写权限默认**关**（只读子集）：要放开需设置键 agent.mcp.allow_write=true 或 --allow-write。
--readonly 是**显式只读**，优先于设置里的 allow_write（只想让它看时用这个）；
两个 flag 互斥（同时给是用法错误）。
敏感键（High 分级）在 MCP 场景**默认拒绝**（外部客户端没有确认弹窗）：让用户去设置页改，
或在设置 → AI 里打开 YOLO（审计照记 yolo=true）。
令牌：设置键 agent.mcp.token；非空时要求 Authorization: Bearer <token>。
`agent config` 直接给出 Claude Code {\"type\":\"http\",\"url\":…} 与 Cursor {\"url\":…} 的样例。

agent ask 用**同一套工具内核**跑一轮问答（不开第二套引擎）：
 · 默认只读：注册表物理上不含写工具（模型看不到 set_config）；
 · --allow-write 才挂写工具；敏感键仍走分级确认，CLI 没有弹窗 ⇒ 默认拒绝并留审计；
 · provider 取设置（ai.provider / ai.base_url / ai.model / ai.api_key）。没配好时退出码 1，
   error.code=ai_not_configured，error.detail.missing 指出缺哪一项（base_url / model / api_key …）；
 · --json 输出 {\"data\":{\"answer\",\"provider\",\"model\",\"read_only\",\"steps\",\"tool_calls\",
   \"stopped_reason\"}}（stopped_reason = completed | step_limit）。",
        ),
        _ => None,
    }
}
