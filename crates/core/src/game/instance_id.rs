//! 外部实例 id：`ext-<fnv64(根键 ‖ 0 ‖ 版本 id)>`（M273/M274 的公式，M717 搬进 core）。
//!
//! 这里的函数是**唯一真相**：presenter 的 GUI 懒创建档案与 CLI 的显式导入必须算出同一个 id，
//! 否则同一个物理实例会出现两条磁贴、或两条档案指向同一个版本目录。公式的等价性由两侧各自的
//! 字面量用例交叉钉住（`crates/presenter/src/host/game/tests.rs` 与本文件的
//! `the_released_literals_are_unchanged`）。
//!
//! # 为什么是 FNV-1a 64
//!
//! 只需要「同一输入稳定、不同输入尽量分散、实现只有十几行」。它不是密码学哈希，也**不**用来
//! 防碰撞攻击：输入是用户自己机器上的路径与版本 id。
//!
//! # 段分隔符
//!
//! 多段输入之间插一个 `0` 字节（`hash ^= 0` 是恒等，留下的痕迹只有一次乘法）。于是
//! `("ab", "c")` 与 `("a", "bc")` 不会撞；`fnv64` 的段序也是公式的一部分，改动它会让所有存量
//! `ext-` id 换值（`profiles.json` 里旧的档案一律反查不到）。
//!
//! 前缀常量 [`DISCOVERED_ID_PREFIX`] 与 presenter 的 `dto::DISCOVERED_ID_PREFIX` 同字面量：
//! 它是**稳定契约**（判别「这条实例是不是从盘上自动发现的」），不是可随手改的显示细节。

/// 自动发现实例的 id 前缀。
pub const DISCOVERED_ID_PREFIX: &str = "ext-";

/// FNV-1a 64 的偏移基。
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a 64 的素数。
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// FNV-1a 64 的多段哈希：段之间插一个 `0` 分隔符。
///
/// 分隔符**本身**不单独进哈希：它等价于多乘一次素数（`hash ^= 0` 是恒等）。因此「分隔符」与
/// 「那一次乘法」是同一件事，不是两处可分别改动的输入。
#[must_use]
pub fn fnv64(parts: &[&str]) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            hash = hash.wrapping_mul(FNV_PRIME);
        }
        for byte in part.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
    }
    hash
}

/// 外部实例的视图 id（= 懒创建时写进 `profiles.json` 的档案 id）。
///
/// `root_key` 必须是 [`super::roots::key_of`] 的规范化比较键（同一个物理目录的所有写法给同一个键）。
/// 两个根里的同名版本因此是两个 id。
#[must_use]
pub fn external_instance_id(root_key: &str, version_id: &str) -> String {
    format!(
        "{DISCOVERED_ID_PREFIX}{:016x}",
        fnv64(&[root_key, version_id])
    )
}

/// **M273 时代的 `ext-` id**：只哈希版本目录名（不含根）。
///
/// M274 之后这种 id 永远反查不到根；保留它只为把「老档案」与「根不见了」分开
/// （presenter 的 `refresh/live.rs` 读它）。新代码不要用它生成 id。
#[must_use]
pub fn legacy_external_instance_id(version_id: &str) -> String {
    format!("{DISCOVERED_ID_PREFIX}{:016x}", fnv64(&[version_id]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 两个**已发布**的字面量（M304 r1 起钉在 presenter 的
    /// `crates/presenter/src/host/game/tests.rs::instance_id_hashes_are_the_released_ones`）。
    ///
    /// 抓得住：漏掉段间那次乘法、改动段序或字节序——那时所有存量 `ext-` id 都会换值。
    /// 抓不住：哈希碰撞（概率可忽略，且不是安全边界）。
    #[test]
    fn the_released_literals_are_unchanged() {
        assert_eq!(
            legacy_external_instance_id("1.20.4"),
            "ext-52d6191436663b4e",
            "M273 老档案的 id 公式变了（存量实例会被判成「根不见了」）"
        );
        assert_eq!(
            external_instance_id("c:/mc/.minecraft", "1.20.4"),
            "ext-1e6c24c50b4a95c2",
            "M274 的 id 公式变了（存量 ext- 档案一律反查不到）"
        );
    }

    /// 两个根里的同名版本必须是两个 id，且都是合法实例 id（`[A-Za-z0-9_-]{1,64}`）。
    #[test]
    fn two_roots_with_the_same_version_get_different_ids() {
        let configured = external_instance_id("c:/ull/.minecraft", "1.20.4");
        let official = external_instance_id("c:/users/me/appdata/.minecraft", "1.20.4");
        assert_ne!(configured, official);
        assert!(configured.starts_with(DISCOVERED_ID_PREFIX));
        assert!(crate::platform::layout::is_valid_instance_id(&configured));
        assert!(crate::platform::layout::is_valid_instance_id(&official));
    }

    /// 段分隔符真的把相邻段分开（`("ab","c")` 与 `("a","bc")` 不能撞）。
    #[test]
    fn the_separator_keeps_segments_apart() {
        assert_ne!(fnv64(&["ab", "c"]), fnv64(&["a", "bc"]));
        assert_ne!(fnv64(&["", "1.20.4"]), fnv64(&["1.20.4"]));
    }

    /// legacy 只吃版本 id：给它一个根键它不可能「碰巧」等于新公式。
    #[test]
    fn legacy_hashes_only_the_version_id() {
        assert_ne!(
            legacy_external_instance_id("1.20.4"),
            external_instance_id("c:/mc/.minecraft", "1.20.4")
        );
        assert_eq!(
            legacy_external_instance_id("1.20.4"),
            format!("{DISCOVERED_ID_PREFIX}{:016x}", fnv64(&["1.20.4"]))
        );
    }
}
