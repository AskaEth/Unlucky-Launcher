//! `mcp/token.rs` 的守门（M483）。
//!
//! | 用例 | 抓得住 | 抓不住 |
//! |---|---|---|
//! | [`a_generated_token_is_64_lowercase_hex_and_differs_every_time`] | 随机源没接上（常量/空串）、编码写错（大写/带分隔符） | OS 熵的真实强度（那是 `getrandom` 的事） |
//! | [`the_secret_masks_itself_in_debug_output`] | `Secret` 被换成裸 `String`（一次 `{:?}` 就把明文打进日志/断言） | 有人手写 `expose()` 进日志（那要人读） |
//! | [`writing_the_token_lands_in_launcher_json`] | 写盘没真发生（`save()` 被删 / 键名写错）、写成了别的键 | 外部客户端能不能拿它连上（那是 `crates/agent` 的事） |

use unlucky_core::setting::keys::launcher_schema;
use unlucky_core::setting::store::SettingStore;

use super::*;

/// 一份临时 `launcher.json` 的路径（父目录建好、文件不建 = 首次启动）；行号取**调用点**（M517）。
#[track_caller]
fn temp_config(label: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "ull-m483-token-{label}-{}-{}",
        std::process::id(),
        std::panic::Location::caller().line()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("config")).expect("config 目录");
    let config = dir.join("config/launcher.json");
    (dir, config)
}

/// **M517 判据**：同 label 的两个调用点必须拿到两个目录（`line!()` 留在函数体里 ⇒ 同一个，
/// 而本夹具一开头就 `remove_dir_all` ⇒ 后一条会把前一条正在用的目录整个抹掉）。
#[test]
fn two_call_sites_with_the_same_label_do_not_share_a_dir() {
    let (first, _first_config) = temp_config("same-label");
    let (second, _second_config) = temp_config("same-label");
    assert_ne!(first, second, "两个调用点拼出了同一个目录：{first:?}");
    std::fs::remove_dir_all(&first).ok();
    std::fs::remove_dir_all(&second).ok();
}

/// 32 字节 → 64 位小写十六进制，且每次不同。
#[test]
fn a_generated_token_is_64_lowercase_hex_and_differs_every_time() {
    let first = generate().expect("OS 熵必须拿得到");
    let second = generate().expect("OS 熵必须拿得到");

    for token in [&first, &second] {
        let text = token.expose();
        assert_eq!(text.len(), 64, "32 字节 = 64 个十六进制字符：{text}");
        assert!(
            text.chars()
                .all(|ch| ch.is_ascii_hexdigit() && !ch.is_ascii_uppercase()),
            "只许小写十六进制（大小写混排会让粘贴出错）：{text}"
        );
    }
    assert_ne!(
        first.expose(),
        second.expose(),
        "两次生成必须不同：相同就是随机源没接上（常量 / 时间戳风格）"
    );
}

/// `Debug` 掩码：明文一个字都不许出现在 `{:?}` 里。
#[test]
fn the_secret_masks_itself_in_debug_output() {
    let token = Secret::new("0123456789abcdef0123456789abcdef");
    let debug = format!("{token:?}");
    assert_eq!(debug, "Secret(***)");
    assert!(
        !debug.contains("0123456789abcdef"),
        "Debug 串里出现了明文：{debug}"
    );
    assert_eq!(format!("{:?}", Secret::default()), "Secret(空)");
    // 上屏 / 落盘走的那一个口子仍然是明文（否则令牌没法抄走）。
    assert_eq!(token.expose(), "0123456789abcdef0123456789abcdef");
}

/// 写盘：真落到 `launcher.json`，而且写的是 `agent.mcp.token` 这一个键。
#[test]
fn writing_the_token_lands_in_launcher_json() {
    let (dir, config) = temp_config("write");
    let token = Secret::new("deadbeefdeadbeef");

    write(&config, &token).expect("写盘必须成功");

    let raw = std::fs::read_to_string(&config).expect("写盘之后文件必须存在");
    // 文件里是嵌套的 JSON（`agent` → `mcp` → `token`），所以断的是**值**与 schema 读回来的键；
    // 「`agent.mcp.token` 这串字出现在文件里」永远不会成立——这是 schema 的键路径，不是磁盘上的写法。
    assert!(raw.contains("\"token\": \"deadbeefdeadbeef\""), "{raw}");

    // 读回来（同一个 `SettingStore` 口径）= 刚写的那一份。
    let store = SettingStore::load(&config, launcher_schema());
    assert_eq!(
        store.doc().effective_str(KEY),
        Some("deadbeefdeadbeef"),
        "写进去的必须是 schema 认的那一个键"
    );

    std::fs::remove_dir_all(&dir).ok();
}
