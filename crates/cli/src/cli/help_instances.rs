//! `ull help instances` 的主题文案（M718 从 `help.rs` 抽出：那边只剩 22 行余量）。
//!
//! 内容与 `help.rs` 里的其它主题同源同形：纯 `&'static str`，由 [`crate::cli::help::topic`]
//! 按名字取。抽出来只为守 400 行硬线；文案本身**逐字保留**，`instances import` 一节是 M718 新增。

/// `ull help instances`（`list` / `launch-args` / `scan` / `adopt` / `import`）。
pub(super) const INSTANCES: &str = "\
%prog% instances list

列出 profiles.json 里的实例与 versions/ 下已安装的版本。
 --json 输出 {\"data\":{\"instances\":[…],\"installed_versions\":[…],\"data_root\":…}}
 每行实例带 loader:{\"kind\":…,\"version\":…}，由 version_id 解析（core::game::loader 这条唯一入口）：
   kind    vanilla | fabric | quilt | forge | neoforge | optifine | liteloader；
           原版恒为 {\"kind\":\"vanilla\",\"version\":\"\"}（键恒存在、不为 null，脚本不必判空）
   version id 里的加载器版本段；原版、以及 id 里没写版本的（1.12.2-LiteLoader）为空串
 注意：kind 是「认得出」的口径，不是「装得了」的口径 —— optifine 只能由别的启动器装好后
   继承进来，install --loader 不接受它；liteloader 自 M222 起**可以**装
   （install --loader liteloader）。kind=vanilla 只表示 id 里没有加载器痕迹（整包导入被
   重命名的实例也会落成 vanilla），权威结论要读版本 JSON 的 libraries[]。

%prog% instances launch-args <instance> [--jvm T] [--game T] [--memory MB] [--java P] \
[--backend default|opengl|vulkan] [--clear]

读/写实例配置页「启动参数」区（M157）。不带取写选项时只读：
 --jvm <text>     实例级 JVM 参数（空白分隔、支持引号）；与全局 java.extra_args **叠加**，
                  实例这层在最高优先级段（同名选项实例赢，`-Xmx` 也由它赢过内存字段）
 --game <text>    实例级游戏参数（追加在命令行最后，可覆盖前面一切游戏参数）
 --memory <MB>    实例级最大堆（256~65536）；留空/不写 = 跟随全局 java.default_memory_mb
 --java <path>    实例级 Java 可执行文件；留空 = 跟随全局 java.selected_path 再退到自动挑
 --backend <id>   default（不下发）/ opengl / vulkan；只对 MC 26.2-snapshot-2+ 下发，
                  老版本会被版本门槛拦下（启动时给诊断告警，不静默）
 --clear          先把五项清空再应用其它选项（= 全部回「跟随全局」）
 每一项都是「实例 → 全局 → 默认」的独立回落，只填一项不会顶掉别的项。
 值以 `--` 开头时（多数游戏参数都是）写成 `--game=--fullscreen`：单独一个 `--fullscreen`
 会被当成下一个选项（缺少取值），这是全项目 CLI 的既有解析口径。
 --json 输出 {\"data\":{\"launch\":{…实例层…},\"effective\":{…回落后的生效值…}, …}}

%prog% instances scan

列出当前游戏根 versions/ 里已经铺好的版本（可能是别的启动器装的），逐项给结论：
 ✓ 可登记 / 已登记（附父链）；✗ 不可登记 + 每条原因（带稳定 code：manifest_missing /
 manifest_invalid_json / missing_parent / circular_inheritance / outside_game_root …）。
只读：不写文件、不改 mtime。versions/ 不存在 = 空结果；versions/ 读不了 = 报错（不当空列表）。
 --json 输出 {\"data\":{\"game_root\":…,\"versions_dir\":…,\"counts\":{…},\"candidates\":[…]}}
 每个 candidate 带 {\"version_id\",\"jar_present\",\"inherits\",\"registered\",\"adoptable\",\"problems\"}。

%prog% instances adopt <version-id> [--name N] [--isolation shared|isolated|custom]
                       [--game-dir DIR] [--dry-run]

把 versions/<id>/ 登记成实例：只读外部、只写自己的配置——不搬文件、不补清单、不改任何
外部文件的 mtime（versions/ libraries/ assets/ 一个字节都不写）。不读任何启动器的账户凭据。
 运行目录（--gameDir）三档，缺省不沿用全局 isolated（那会把 mods/saves/config 造进
 别人的 versions/<id>/，那是别的启动器的版本目录）：
   不给 --isolation     → <数据根>/.ULL/data/instances/<实例目录名>（新建空目录，隔离档写 custom）
   --isolation shared   → 别人的游戏根（共用其 mods/saves/config；明确选择后才生效）
   --isolation isolated → versions/<version-id>/（第一次启动会在这里新增玩家数据目录）
   --isolation custom --game-dir DIR → 指定目录（DIR 必须是绝对路径；不新建、不改动其中内容）
 拒绝（退出码 1，原因逐条进 error.detail.problems）：
   · 清单坏了 / 读不出来 / 缺 id / id 与目录名不一致
   · 缺父版本 / 父链成环（说清缺哪个、环是什么）
   · 条目解析到游戏根之外（符号链接/目录联接/祖先链接）；versions 入口存在但读不出来（断链）
   · 配置写面被链到 .ULL 之外（config/、config/instances/、profiles.json 的真实落点）
   · 写盘面与游戏树重叠（.ULL / data / 缺省运行目录解析后落进别人的 .minecraft）⇒ 换不重叠的数据目录；
     整体迁移到游戏树之外仍允许
   · 展示名已被别的实例占用；这个版本已经同名登记过（重复执行 = 无副作用失败）
   · 缺省运行目录已存在且非空（空目录可复用；不猜「合并进已有实例」）
   · 缺省目录会撞上别的实例（slug 同名 / 大小写不敏感）⇒ 自动顺延 -2/-3… 并点出撞的是谁；
     撞满 32 个后缀才报错（不会让两个实例共用一个运行目录）
--dry-run：只检查并打印将要用的隔离档/运行目录，不写任何文件、不建目录。
 --json 输出 {\"data\":{\"dry_run\":…,\"instance\":{\"id\",\"name\",\"isolation\",\"run_dir\",
 \"run_dir_source\",\"config_path\",\"created\"},\"notes\":[…]}}。

%prog% instances import <path> [--version <id>] [--name N] [--isolation shared|isolated|custom]
                       [--game-dir DIR] [--dry-run]

把一个**别的启动器**的游戏根里的版本登记成实例（M718）。与 adopt 的分工：
 adopt 只认配置根（<数据根>/.minecraft）里的 versions/<id>，档案 id 是随机 UUID；
 import 收任意**发现表里**的游戏根，档案 id = ext-<哈希(根, 版本)>，与 GUI 懒创建的同一个
 （启动、改设置、读存档都反查回那个根，不会多出一条磁贴）。
 <path> 是游戏根（versions/ 所在目录）时必须配 --version（不猜版本）；是 versions/<id>
 目录时根与版本从路径推出，--version 只用来核对（不一致报用法错误）。
 根必须属于发现表：配置根 / 官方启动器的标准位置 / 配置根的同级 .minecraft / exe 同级的
 .minecraft。不在表里 ⇒ adopt_import_root_not_discovered（导入了也反查不回去，所以拒绝）。
 重复导入同一 (根, 版本) = 成功（退出码 0）：created:false / already_imported:true，零写入
 （连数据根锁都不取）。隔离档与 adopt 同一套（缺省落 ULL 数据区的独立运行目录）。
 外部根的 versions/ libraries/ assets/ 一个字节都不写（只写本启动器的配置与缺省运行目录）。
--dry-run：只检查并打印将要用的根/隔离档/运行目录，不写任何文件。
 --json 输出 {\"data\":{\"dry_run\":…,\"source_root\":…,\"source\":\"configured|official|extra\",
 \"version_id\":…,\"already_imported\":…,\"candidate\":…,\"instance\":{\"id\",\"name\",\"version_id\",
 \"isolation\",\"run_dir\",\"run_dir_source\",\"config_path\",\"created\",\"dir_created\"},\"notes\":[…]}}；
 --dry-run 时 instance.id / config_path 为 null。
";
