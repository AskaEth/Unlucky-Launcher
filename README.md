# Unlucky Launcher (ULL)

**English** · [简体中文](README.zh-CN.md)

Unlucky Launcher is a free, open-source **Minecraft: Java Edition** launcher written in Rust
(Apache-2.0). It ships as **one native binary per platform** — no installer, no bundled runtime, no
WebView — and covers the launcher job from installing a version to reading a crash report. Account
tokens stay on your machine.

![The instances page: the local instance list on the left, and on the right the selected instance's
version, loader, isolation mode and last-played time](docs/images/instances-en-light.png)

*The instances page — English UI, light theme. The instance names are test data.*

## Features

- **Instances** — version, loader, isolation mode and last-played time on one page, with Play and Stop.
- **Versions** — install releases, snapshots and ancient versions from the Mojang list.
- **Launch settings** — JVM and game arguments, memory, Java and graphics backend, set per instance.
- **Crash diagnosis** — explains a crash locally and suggests a fix; works offline.
- **Mod loaders** — Fabric, Quilt, NeoForge and Forge.
- **Modpacks** — import CurseForge, Modrinth `.mrpack` and MultiMC/Prism packs; export as `.mrpack`
  or a CurseForge manifest.
- **Content library** — browse mods, resource packs and shaders on Modrinth and install them in one
  click. CurseForge search needs an API key of your own.
- **Java** — a managed JDK per instance, with region-aware download mirrors.
- **Accounts** — Microsoft sign-in works out of the box; third-party auth servers and offline
  profiles too.
- **Appearance** — Material 3, light / dark / follow system, background images and transparency.
- **Languages** — English and Simplified Chinese, following the system language.
- **Command line** — installs, launches, modpacks, logs and updates are all scriptable; a smaller
  `ull` binary runs without any display.
- **Updates** — self-update in place after a signature and hash check, or a manual `ull update apply`.
- **Assistant and MCP** — an optional in-app assistant, and an MCP server for external agent tools.

A few buttons on the instance details and settings pages do nothing yet.

## Download and run

Download the file for your platform from
[Releases](https://github.com/AskaEth/Unlucky-Launcher/releases). **There is no installer** — the
release file is the program.

| Platform | File | Notes |
|---|---|---|
| Windows x64 | `unlucky-launcher_<version>_windows_x64.exe` | double-click to run |
| Linux x64 | `unlucky-launcher_<version>_linux_x64.tar.gz` | unpack and run |
| CLI, every published platform | `ull_<version>_<platform>_<arch>` | bare binary, no display needed |

On Linux that is the whole install:

```bash
tar -xzf unlucky-launcher_<version>_linux_x64.tar.gz
cd unlucky-launcher_<version>_linux_x64
./unlucky-launcher                      # add --software-renderer if there is no usable GPU
```

`SHA256SUMS.txt` sits next to the downloads if you want to check them.

## System requirements

- **Windows 10** or newer (x64).
- **Linux x64** with glibc 2.35+; on Debian/Ubuntu,
  `sudo apt-get install libxkbcommon0 libfontconfig1 libgl1 libx11-6 libxcursor1 libxrandr2 libxi6`
  covers the rest.
- **macOS 12** or newer on Apple Silicon and Intel — built from source for now.

Android/Termux is experimental: see [README.termux.md](README.termux.md).

## Build from source

Rust stable is enough; `rust-toolchain.toml` pins the version. On Linux also install
`libxkbcommon-dev libfontconfig1-dev libgl1-mesa-dev libegl1-mesa-dev libwayland-dev libxcb1-dev`.

```bash
git clone https://github.com/AskaEth/Unlucky-Launcher.git
cd Unlucky-Launcher
cargo build --release
```

`target/release/unlucky-launcher-iced` is the GUI, which also answers CLI subcommands;
`target/release/ull` is the CLI-only binary. Official builds carry a Microsoft client id; a local build
does not, and `ULL_MSA_CLIENT_ID=<id> cargo build` bakes one in.

## License and acknowledgements

Apache License 2.0 — see [LICENSE](LICENSE) and [NOTICE](NOTICE). The icons in `assets/branding/`
are not covered by that licence; their terms are in
[assets/branding/LICENSE.txt](assets/branding/LICENSE.txt).

Built with [iced](https://github.com/iced-rs/iced) (MIT), `winit` / `wgpu` (Apache-2.0 / MIT) and
Google Material Color Utilities (Apache-2.0).

Thanks to [HMCL](https://github.com/HMCL-dev/HMCL) and [PCL2](https://github.com/Meloong-Git/PCL)
for years of design lessons.
