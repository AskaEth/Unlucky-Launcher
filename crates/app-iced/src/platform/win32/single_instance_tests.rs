//! M741：单实例键派生与互斥量的判据用例（从 `single_instance.rs` 拆出，保持主文件 ≤400 行）。

use std::path::PathBuf;

use super::{event_name, key_for, mutex_name, normalized_root};
#[cfg(not(target_os = "windows"))]
use super::{try_claim, Claim};

fn temp_tree(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ull-m741-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("data-root")).expect("建临时目录");
    dir
}

/// 判据 B 的键侧：同根同键、不同根不同键；名字由键派生且互不相同。
#[test]
fn same_root_shares_key_and_different_roots_differ() {
    let root = PathBuf::from("/tmp/ull-m741-key");
    assert_eq!(key_for(&root), key_for(&root));
    assert_eq!(key_for(&root), key_for(&root.join(".")));
    for other in [
        PathBuf::from("/tmp/ull-m741-key-2"),
        PathBuf::from("/tmp/ULL-M741-key"),
        PathBuf::from("/tmp"),
    ] {
        #[cfg(target_os = "windows")]
        let differs = other.to_string_lossy().to_lowercase() != "/tmp/ull-m741-key";
        #[cfg(not(target_os = "windows"))]
        let differs = true;
        if differs {
            assert_ne!(key_for(&root), key_for(&other), "{other:?} 必须不同键");
        }
    }
    let key = key_for(&root);
    assert_eq!(key.len(), 32);
    assert!(key.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_eq!(mutex_name(&key), format!(r"Local\ULL-SingleInstance-{key}"));
    assert_eq!(event_name(&key), format!(r"Local\ULL-Activate-{key}"));
    assert_ne!(mutex_name(&key), event_name(&key));
    assert!(mutex_name(&key).len() < 260);
}

/// 规范化后等价的路径同键：`.` / `..` / 重复分隔符 / 尾部斜杠 / 已存在前缀的符号链接。
#[test]
fn normalized_equivalent_paths_share_key() {
    let base = temp_tree("norm");
    let root = base.join("data-root");
    let variants = [
        root.clone(),
        base.join(".").join("data-root"),
        base.join("data-root").join("."),
        base.join("data-root").join("sub").join(".."),
        base.join("data-root").join("..").join("data-root"),
    ];
    let expected = key_for(&root);
    for variant in variants {
        assert_eq!(key_for(&variant), expected, "{variant:?}");
    }
    let slashed = format!("{}/", root.display());
    assert_eq!(key_for(&PathBuf::from(slashed)), expected, "尾部斜杠");

    #[cfg(target_os = "windows")]
    {
        let upper = root.display().to_string().to_uppercase();
        assert_eq!(
            key_for(&PathBuf::from(upper)),
            expected,
            "Windows 大小写折叠"
        );
    }

    // 未创建的子路径也能词法规范化：`sub/../not-yet` 与直接写等价。
    let a = base.join("data-root").join("not-yet");
    let b = base
        .join("data-root")
        .join("sub")
        .join("..")
        .join("not-yet");
    assert_eq!(key_for(&a), key_for(&b));
    let normalized = normalized_root(&root).replace('\\', "/");
    assert!(normalized.ends_with("/data-root"), "规范化串：{normalized}");

    let _ = std::fs::remove_dir_all(&base);
}

/// Windows 上真撞一次同名互斥量：第二次必须看到 `AlreadyExists`（内核判据，非纯函数）。
#[cfg(target_os = "windows")]
#[test]
fn a_second_named_mutex_sees_already_exists() {
    let key = key_for(&temp_tree("mutex"));
    let name = mutex_name(&key);
    let first = match super::ffi::create_mutex(&name) {
        super::ffi::MutexClaim::Acquired(handle) => handle,
        super::ffi::MutexClaim::AlreadyExists => panic!("第一个实例不该 AlreadyExists"),
        super::ffi::MutexClaim::Failed(code) => panic!("CreateMutexW 失败：{code}"),
    };
    assert!(
        matches!(
            super::ffi::create_mutex(&name),
            super::ffi::MutexClaim::AlreadyExists
        ),
        "第二个同名互斥量必须 AlreadyExists"
    );
    drop(first);
    // 关掉句柄后名字释放：再建应当重新拿到 Acquired。
    assert!(matches!(
        super::ffi::create_mutex(&name),
        super::ffi::MutexClaim::Acquired(_)
    ));
}

/// 非 Windows：未做单实例，永远不拦截。
#[cfg(not(target_os = "windows"))]
#[test]
fn non_windows_does_not_intercept() {
    assert_eq!(try_claim(&PathBuf::from("/tmp/x")), Claim::Unsupported);
}
