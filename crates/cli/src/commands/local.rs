//! 实例运行目录上的本地命令（M658 只读列表；M695 启停与截图目录）。
//!
//! | 命令 | 写/读 | 实现入口 | GUI 侧的同一入口 |
//! |---|---|---|---|
//! | `mods list` | 只读 | [`unlucky_core::addon::mods::scan`] | `presenter::host::mods::list` |
//! | `mods enable/disable` | 改名 | [`unlucky_core::addon::mods::set_enabled`] / [`unlucky_core::addon::mods::plan_set_enabled`] | `presenter::host::mods` |
//! | `saves list` | 只读 | [`unlucky_core::game::saves::scan`] | `presenter::host::saves::list` |
//! | `screenshots open` | 建目录 + 打开 | [`unlucky_core::platform::opener::open_dir`] | 实例详情页「打开文件夹」 |
//!
//! CLI 不依赖 presenter（D18：`unlucky-cli` 只依赖 core + agent + i18n），所以共用的是
//! **core 那一层**，不是 DTO 那一层；结论（收哪些、跳过的具名原因、空目录不是错误、启停只
//! 改名不写配置）与 GUI 完全同一份。
//!
//! ## 运行目录只派生一次
//!
//! `<run_dir>` 走 [`unlucky_core::game::isolation::derive_game_dir`]：实例 `isolation` >
//! 全局 `instances.mode`，与 `ull launch` 的覆盖链同序。列表命令**一个字节都不写**；启停只动
//! `<run_dir>/mods/` 里的文件名；`screenshots open` 只在目录缺失时补建 `<run_dir>/screenshots/`。
//!
//! 已知边界：CLI 的实例清单只看 `profiles.json`（与 `ull instances list` 一致），不扫
//! 第三方启动器的多根目录。那份发现逻辑在 presenter 的 `host::game`，CLI 不复制。

mod instance;
pub mod mods;
pub mod mods_toggle;
pub mod saves;
pub mod screenshots;

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_screenshots;
#[cfg(test)]
mod tests_toggle;
