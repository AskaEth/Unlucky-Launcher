# Unlucky Launcher (ULL)

[English](README.md) · **简体中文**

Unlucky Launcher 是一个用 Rust 写的免费开源 **Minecraft: Java 版**启动器（Apache-2.0）。每个平台
就是**一个原生二进制**——没有安装包、没有捆绑运行时、没有 WebView——从装一个版本到读懂一次崩溃，
启动器该做的事它都覆盖。账户令牌只留在本机。

![实例页：左侧是本地实例列表，右侧是所选实例的版本、加载器、隔离方式与上次游玩时间](docs/images/instances-en-light.png)

*实例页——英文界面，浅色主题。实例名是测试数据。*

## 功能

- **实例**——版本、加载器、隔离方式与上次游玩时间在同一页，带 Play / Stop。
- **版本**——从 Mojang 版本清单安装正式版、快照与远古版。
- **启动设置**——JVM 与游戏参数、内存、Java、图形后端，逐实例配置。
- **崩溃诊断**——在本地解释崩溃原因并给出修复动作；断网可用。
- **加载器**——Fabric、Quilt、NeoForge、Forge。
- **整合包**——导入 CurseForge 清单、Modrinth `.mrpack`、MultiMC/Prism 实例；导出为 `.mrpack` 或
  CurseForge 清单。
- **内容库**——在 Modrinth 上浏览 Mod、资源包与光影，一键装入实例。CurseForge 检索需要自备 API key。
- **Java**——逐实例的托管 JDK，下载镜像按地区选择。
- **账户**——微软登录开箱即用；也支持第三方认证服与本地离线档案。
- **外观**——Material 3，浅色 / 深色 / 跟随系统，背景图与透明度。
- **语言**——英文与简体中文，跟随系统语言。
- **命令行**——安装、启动、整合包、日志与更新都能脚本化；更小的 `ull` 二进制不需要任何显示环境。
- **更新**——验签与校验摘要后就地自更新，或手动 `ull update apply`。
- **助手与 MCP**——可选的内置助手，以及给外部 Agent 工具用的 MCP server。

实例详情页与设置页里还有几个按钮尚未实现，点了不会有反应。

## 下载与运行

从 [Releases](https://github.com/AskaEth/Unlucky-Launcher/releases) 下载你那个平台的文件。
**没有安装包**——发布文件本身就是程序。

| 平台 | 文件 | 说明 |
|---|---|---|
| Windows x64 | `unlucky-launcher_<版本>_windows_x64.exe` | 双击运行 |
| Linux x64 | `unlucky-launcher_<版本>_linux_x64.tar.gz` | 解压即用 |
| 已发布平台的 CLI | `ull_<版本>_<平台>_<架构>` | 裸二进制，不需要显示环境 |

Linux 上的安装就是这三条：

```bash
tar -xzf unlucky-launcher_<版本>_linux_x64.tar.gz
cd unlucky-launcher_<版本>_linux_x64
./unlucky-launcher                      # 没有可用 GPU 时加 --software-renderer
```

想核对下载，`SHA256SUMS.txt` 就在文件旁边。

## 系统要求

- **Windows 10** 或更新（x64）。
- **Linux x64**，glibc 2.35+；Debian/Ubuntu 上
  `sudo apt-get install libxkbcommon0 libfontconfig1 libgl1 libx11-6 libxcursor1 libxrandr2 libxi6`
  补齐其余依赖。
- **macOS 12** 或更新，Apple Silicon 与 Intel——目前需从源码构建。

Android/Termux 为试验级：见 [README.termux.md](README.termux.md)。

## 从源码构建

Rust stable 就够；`rust-toolchain.toml` 已固定版本。Linux 上另需
`libxkbcommon-dev libfontconfig1-dev libgl1-mesa-dev libegl1-mesa-dev libwayland-dev libxcb1-dev`。

```bash
git clone https://github.com/AskaEth/Unlucky-Launcher.git
cd Unlucky-Launcher
cargo build --release
```

`target/release/unlucky-launcher-iced` 是 GUI，同时也响应 CLI 子命令；`target/release/ull` 是纯 CLI
二进制。官方构建内置微软客户端 id，本地构建没有；`ULL_MSA_CLIENT_ID=<id> cargo build` 可在构建时写入一个。

## 许可证与致谢

Apache License 2.0——见 [LICENSE](LICENSE) 与 [NOTICE](NOTICE)。`assets/branding/` 下的图标不在该
许可范围内，条款见 [assets/branding/LICENSE.txt](assets/branding/LICENSE.txt)。

用 [iced](https://github.com/iced-rs/iced)（MIT）、`winit` / `wgpu`（Apache-2.0 / MIT）与 Google
Material Color Utilities（Apache-2.0）构建。

感谢 [HMCL](https://github.com/HMCL-dev/HMCL) 与 [PCL2](https://github.com/Meloong-Git/PCL)
多年来的设计经验。
