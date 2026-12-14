//! 磁贴显示名（从 `roots.rs` 搬出，那边贴着 400 行硬线）。
//!
//! 对外路径不变：`game::roots::display_name` 由父模块 `pub use` 保持。

use super::GameRoot;

/// 磁贴的显示名：配置根里的版本就是版本目录名；**别的根**里的版本带上根路径。
///
/// 为什么非带不可：两个根里都可能有一个叫 `A` 的版本，列表上两条同名磁贴，用户无从分辨点哪一条
/// （而两条的存档在不同的目录里）。路径是**事实**，直接摆出来；只对配置根保持原样是为了不让
/// 绝大多数用户看到一堆长路径。显式导入也用它，避免两个根的同名版本撞 `DuplicateName`。
#[must_use]
pub fn display_name(root: &GameRoot, version_id: &str) -> String {
    if root.configured() {
        return version_id.to_string();
    }
    format!("{version_id} · {}", root.path().display())
}
