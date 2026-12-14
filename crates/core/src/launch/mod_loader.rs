//! 模组加载器派生：装配链给 `AdapterOptions.mod_loader` 填值的那一处判据。
//!
//! # 为什么必须有这一层
//!
//! `ModLoaderKind` 在 presenter / CLI 两条真启动路径上曾经**从来没被填过**
//! （`AdapterOptions::strict()` 的默认值就是 [`ModLoaderKind::Vanilla`]），于是
//! [`jvm_args`](crate::launch::jvm_args) 的 `is_fml_like` 分支与
//! [`defaults::environment`](crate::launch::defaults::environment) 的加载器环境变量对真实实例
//! **恒不命中**——代码写了、单测也绿（单测自己给 `LaunchRequest.mod_loader` 赋值），产品路径
//! 却永远走不到。判据挪到这里，两条装配链只负责「把继承链清单交进来」。
//!
//! # 判据：先看清单里的 Maven 坐标，再看版本 id
//!
//! 1. **清单是权威事实**（M112 定案：拆 `<mc>-<loader>-<ver>` 字符串是猜）。继承链各层
//!    `libraries[]` 里加载器的 Maven 坐标：
//!    `net.fabricmc:fabric-loader`、`org.quiltmc:quilt-loader`、
//!    `net.minecraftforge:forge` / `fmlloader`、`net.neoforged:neoforge` / `forge`
//!    （NeoForge 1.20.1 是"还叫 forge"那代，见 `addon/loader/maven.rs::layout`）、
//!    `com.mumfrey:liteloader`。同一张坐标表也由 `addon/export/snapshot.rs` 用来导出实例快照；
//!    两份表的一致性由 `crates/core/tests/launch/mod_loader_cases.rs` 的交叉用例钉住
//!    （那个文件对同一份磁盘清单同时调 [`detect`] 与 `addon::export::read_instance_snapshot`）。
//! 2. **清单看不出来时才退回版本 id**：`game/loader.rs::InstanceLoader::parse` 是全仓唯一的
//!    id 解析入口（UI 磁贴的 `LoaderInfo` 与 CLI `--json` 的 `loader.kind` 用的是同一个），
//!    生成端与解析端的一致性由那边的往返用例守着。目前只有 OptiFine 走这条：本仓库没有它的
//!    清单样本，`optifine:OptiFine` 之类坐标在仓内没有证据，宁可按 id 认，也不在这里编一个。
//!
//! # 清单里同时认出多家
//!
//! 一个清单可以同时带 Forge 与 OptiFine（或 Forge 上叠 LiteLoader），而 `ModLoaderKind` 是
//! 单值。这里按 `rank` 取最靠前的一家：**FML 系（NeoForge → Forge）优先**，因为它们门控的
//! `-Dfml.*` 参数对启动有实际影响；Fabric / Quilt 只门控一个 `*_INSTALL` 环境变量。
//! OptiFine 不参与竞争（它根本没有库坐标这一路），所以「Fabric + OptiFine」判成 Fabric，
//! `INST_OPTIFINE` 不会下发——这是已知取舍，不是漏判。
//!
//! # 抓得住 / 抓不住
//!
//! - **抓得住**：本启动器生成或导入的实例（id 与清单至少一处带加载器事实）；整包导入后被
//!   重命名成 `我的整合包`、但清单里还留着加载器库的实例（id 无痕迹也认得出）。
//! - **抓不住**：清单与 id 都没有加载器痕迹、只有主类/`tweakClass` 能看出来的魔改包——会判成
//!   原版（少两条 `-Dfml.*` 与一个 `*_INSTALL` 环境变量，不会拦启动）。
//! - **有意不碰**：主类。`net.minecraft.launchwrapper.Launch` 同时覆盖 ≤1.12 的
//!   Forge / LiteLoader / OptiFine 三家，`cpw.mods.bootstraplauncher.BootstrapLauncher`
//!   同时覆盖现代 Forge / NeoForge——按主类判不出该给哪一个 `ModLoaderKind`。

use crate::game::library::MavenCoordinate;
use crate::game::loader::{InstanceLoader, LoaderKind};
use crate::game::manifest::VersionJson;
use crate::launch::request::ModLoaderKind;

/// 从继承链解析后的版本清单派生 [`ModLoaderKind`]。
///
/// `resolved` 必须是 `game::resolve` 的产物（各层库表已合并、父在前子在后）；`version_id`
/// 是这个实例绑定的版本 id，只在清单认不出加载器时当兜底。
#[must_use]
pub fn detect(resolved: &VersionJson, version_id: &str) -> ModLoaderKind {
    resolved
        .libraries
        .iter()
        .flatten()
        .filter_map(|library| {
            let coordinate = MavenCoordinate::parse(&library.name).ok()?;
            kind_of(&coordinate.group, &coordinate.artifact)
        })
        .min_by_key(|kind| rank(*kind))
        .unwrap_or_else(|| from_version_id(version_id))
}

/// Maven 坐标 → 加载器种类（认不出的返回 `None`，不影响别的库）。
///
/// 与 `addon/export/snapshot.rs::loader_kind_of` 是同一张表，多两行（`net.neoforged:forge` 与
/// `com.mumfrey:liteloader`）：那边只导出 mrpack/CF 认的四家，这边要给 LiteLoader 下发
/// `LITELOADER_INSTALL`。
fn kind_of(group: &str, artifact: &str) -> Option<ModLoaderKind> {
    match (group, artifact) {
        ("net.neoforged", "neoforge" | "forge") => Some(ModLoaderKind::NeoForge),
        ("net.minecraftforge", "forge" | "fmlloader") => Some(ModLoaderKind::Forge),
        ("org.quiltmc", "quilt-loader") => Some(ModLoaderKind::Quilt),
        ("net.fabricmc", "fabric-loader") => Some(ModLoaderKind::Fabric),
        ("com.mumfrey", "liteloader") => Some(ModLoaderKind::LiteLoader),
        _ => None,
    }
}

/// 多家同时命中时的取舍顺序（小的胜）：FML 系在前，理由见模块文档。
fn rank(kind: ModLoaderKind) -> u8 {
    match kind {
        ModLoaderKind::NeoForge => 0,
        ModLoaderKind::Forge => 1,
        ModLoaderKind::Quilt => 2,
        ModLoaderKind::Fabric => 3,
        ModLoaderKind::LiteLoader => 4,
        // 这两家不从库坐标产生；真出现了也是「没有证据」，排最后。
        ModLoaderKind::OptiFine | ModLoaderKind::Vanilla => u8::MAX,
    }
}

/// 清单没有加载器库时的兜底：版本 id 的加载器标记（全仓唯一解析入口）。
fn from_version_id(version_id: &str) -> ModLoaderKind {
    match InstanceLoader::parse(version_id).kind {
        LoaderKind::Vanilla => ModLoaderKind::Vanilla,
        LoaderKind::Forge => ModLoaderKind::Forge,
        LoaderKind::NeoForge => ModLoaderKind::NeoForge,
        LoaderKind::Fabric => ModLoaderKind::Fabric,
        LoaderKind::Quilt => ModLoaderKind::Quilt,
        LoaderKind::LiteLoader => ModLoaderKind::LiteLoader,
        LoaderKind::OptiFine => ModLoaderKind::OptiFine,
    }
}
