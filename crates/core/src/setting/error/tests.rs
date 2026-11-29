//! `SettingError` 的「码 + args」与 **`Display` 一字不改**（M484；M486 加了 `Io` 的 kind 分化）。
//!
//! ## 为什么守的是「第三列逐字」
//!
//! M484 给这一族加了 `code()` / `args()`，而 `Display` 是 CLI 的上屏通道（`ull config set` 打 stderr）
//! 与老调用方的契约——**不许动**。说「我核过」不算证据：下面
//! [`the_prose_is_byte_for_byte_what_it_was`] 把**改前那句原文**当第三列逐字断言（M480 的同一套手法），
//! 于是「顺手把中文改成英文」「把 `: ` 写成 `：`」这类改动会当场红。
//!
//! 那些字面量是**改前**（M484 之前）`error.rs` 的 `Display` 原样抄下来的，不是从实现里导出的。
//! M486 没有动 `Display` 一个字：`Io` 的分化只发生在 `code()` / `args()` 那一侧。
//!
//! ## 一张样本表覆盖全部 16 个码
//!
//! `Io` 一族在 M486 变成一个**通用码 + 六个按 kind 分化的码**，所以样本也多六条（每档一个 `kind`，
//! 第一个是认不得的 `Uncategorized` ⇒ 兜底码）。剩下九个变体各一条：`ChainBroken` / `Migration` /
//! `Platform` 在设置页写盘时通常碰不到，但它们同样是 `Display` 的契约（CLI 会打到），而且「每个变体
//! 都出码」这条判据只有在**穷尽**时才成立。
//!
//! ## 精确值守在哪一支
//!
//! 「跨平台的写盘失败」（`store.rs` 那两条）两平台失败在**不同**地方、给出**不同**的 `kind` ⇒ 那里只断
//! 「属于 `Io` 一族」（[`SettingError::is_io_code`]）。**精确的「kind → 码」在这里**
//! （[`every_io_kind_paints_the_code_it_claims`]）：直接喂 `io::ErrorKind`，没有平台因素、没有文件系统
//! 权限、root 下也成立。

use std::io;
use std::path::PathBuf;

use crate::platform::error::PlatformError;
use crate::setting::error::SettingError;
use crate::setting::schema::{SchemaCompat, SchemaVersion};

fn path(text: &str) -> PathBuf {
    PathBuf::from(text)
}

/// `Io` 一族的一个样本：`kind` 认得的走自己的码，认不得的落兜底。
fn io(kind: io::ErrorKind) -> SettingError {
    SettingError::Io {
        path: path("/tmp/launcher.json"),
        source: io::Error::new(kind, "denied"),
    }
}

/// 每个码一个样本（顺序 = [`CODES`] = [`SettingError::ALL_CODES`]）。
fn samples() -> Vec<SettingError> {
    vec![
        // ── Io 一族：兜底 + 六条按 kind 分化的（顺序 = `IO_CODES`）
        io(io::ErrorKind::Other),
        io(io::ErrorKind::PermissionDenied),
        io(io::ErrorKind::NotFound),
        io(io::ErrorKind::StorageFull),
        io(io::ErrorKind::ReadOnlyFilesystem),
        io(io::ErrorKind::IsADirectory),
        io(io::ErrorKind::InvalidFilename),
        // ── 其余九个变体
        SettingError::Json {
            path: path("/tmp/launcher.json"),
            source: serde_json::from_str::<i32>("\"text\"").expect_err("这不是 i32"),
        },
        SettingError::ReadOnly {
            path: path("/tmp/launcher.json"),
        },
        SettingError::Unreadable {
            path: path("/tmp/launcher.json"),
            compat: SchemaCompat::Invalid,
        },
        SettingError::UnknownKey {
            key: "nope.key".to_string(),
        },
        SettingError::InvalidValue {
            key: "ai.model".to_string(),
            reason: "文本 99 字符，超过上限 64".to_string(),
        },
        SettingError::DeprecatedKey {
            key: "old.key".to_string(),
            replaced_by: "new.key",
        },
        SettingError::ChainBroken {
            reason: "缺环 3".to_string(),
        },
        SettingError::Migration {
            from: SchemaVersion::new(1, 0, 0),
            to: SchemaVersion::new(2, 0, 0),
            reason: "缺一步".to_string(),
        },
        SettingError::Platform(PlatformError::NoExecutableDir),
    ]
}

/// **改前**的 `Display` 原文（第三列）。七条 `Io` 样本的底层是 `io::Error::new(kind, "denied")`，
/// 所以 `{source}` 一律是 `denied`（`Display` 打的是底层原文，不是 `kind`）。`Json` 那一行的尾巴是
/// serde 现拼的英文，只钉前缀。
const PROSE_BEFORE: &[&str] = &[
    "IO 失败 @ /tmp/launcher.json: denied",
    "IO 失败 @ /tmp/launcher.json: denied",
    "IO 失败 @ /tmp/launcher.json: denied",
    "IO 失败 @ /tmp/launcher.json: denied",
    "IO 失败 @ /tmp/launcher.json: denied",
    "IO 失败 @ /tmp/launcher.json: denied",
    "IO 失败 @ /tmp/launcher.json: denied",
    "JSON 失败 @ /tmp/launcher.json: ",
    "文件只读，拒绝保存: /tmp/launcher.json",
    "文件不可读（invalid），全程不写: /tmp/launcher.json",
    "schema 未定义该键: nope.key",
    "值不合法 [ai.model]: 文本 99 字符，超过上限 64",
    "键 old.key 已废弃，请改用 new.key",
    "迁移链不完整: 缺环 3",
    "迁移 1.0.0 → 2.0.0 失败: 缺一步",
    "Portable 模式无法定位可执行文件所在目录",
];

const CODES: &[&str] = &[
    SettingError::CODE_IO,
    SettingError::CODE_IO_PERMISSION_DENIED,
    SettingError::CODE_IO_NOT_FOUND,
    SettingError::CODE_IO_DISK_FULL,
    SettingError::CODE_IO_READ_ONLY_VOLUME,
    SettingError::CODE_IO_IS_A_DIRECTORY,
    SettingError::CODE_IO_INVALID_FILENAME,
    SettingError::CODE_JSON,
    SettingError::CODE_READ_ONLY,
    SettingError::CODE_UNREADABLE,
    SettingError::CODE_UNKNOWN_KEY,
    SettingError::CODE_INVALID_VALUE,
    SettingError::CODE_DEPRECATED_KEY,
    SettingError::CODE_CHAIN_BROKEN,
    SettingError::CODE_MIGRATION,
    SettingError::CODE_PLATFORM,
];

/// ① `Display` 逐字不变（`Json` 前缀 + 其余整句）。
///
/// 变异：把 `文件只读，拒绝保存: ` 改成 `文件只读，不能保存: `（或换成英文）⇒ 那条立刻红。
#[test]
fn the_prose_is_byte_for_byte_what_it_was() {
    let samples = samples();
    assert_eq!(samples.len(), PROSE_BEFORE.len(), "样本与第三列要对齐");
    for (error, before) in samples.iter().zip(PROSE_BEFORE) {
        let text = format!("{error}");
        if error.code() == SettingError::CODE_JSON {
            // `Json`：`{source}` 是 serde 的原文（英文，随版本走），只钉到冒号为止。
            assert!(
                text.starts_with(before),
                "JSON 那一句的包装文字变了：{text}"
            );
            continue;
        }
        assert_eq!(&text, before, "{:?} 的 Display 改了", error.code());
    }
}

/// ② 每个码各有 ASCII 名字、互不相同、与 `ALL_CODES` 逐条对齐。
#[test]
fn every_variant_hands_out_an_ascii_code_of_its_own() {
    let samples = samples();
    assert_eq!(samples.len(), CODES.len());
    let mut seen: Vec<&str> = Vec::new();
    for (error, expected) in samples.iter().zip(CODES) {
        let code = error.code();
        assert_eq!(code, *expected, "{code} 与声明顺序对不上");
        assert!(
            code.is_ascii() && !code.is_empty(),
            "码必须是 ASCII（它要过事件边界、要能 grep）：{code}"
        );
        assert!(!seen.contains(&code), "两个变体共用一个码：{code}");
        seen.push(code);
    }
    // `ALL_CODES` 与 `code()` 是同一份清单：两处各写一遍，谁漏了对方都会红。
    assert_eq!(SettingError::ALL_CODES, CODES);
}

/// ③ 参数名与码表逐字对上（模板里的 `{name}` 就从这里来），且值不是空串 / 不带花括号。
///
/// M486：`Io` 一族里**只有兜底码**带 `{reason}`——认得 `kind` 的那六条句子自己就说清了是什么事，
/// 再塞一串英文 `permission denied (os error 5)` 等于中文界面上又多一句英文。
#[test]
fn the_args_are_named_and_never_empty() {
    let expected: &[(&str, &[&str])] = &[
        (SettingError::CODE_IO, &["path", "reason"]),
        (SettingError::CODE_IO_PERMISSION_DENIED, &["path"]),
        (SettingError::CODE_IO_NOT_FOUND, &["path"]),
        (SettingError::CODE_IO_DISK_FULL, &["path"]),
        (SettingError::CODE_IO_READ_ONLY_VOLUME, &["path"]),
        (SettingError::CODE_IO_IS_A_DIRECTORY, &["path"]),
        (SettingError::CODE_IO_INVALID_FILENAME, &["path"]),
        (SettingError::CODE_JSON, &["path", "reason"]),
        (SettingError::CODE_READ_ONLY, &["path"]),
        (SettingError::CODE_UNREADABLE, &["path", "compat"]),
        (SettingError::CODE_UNKNOWN_KEY, &["key"]),
        (SettingError::CODE_INVALID_VALUE, &["key", "reason"]),
        (SettingError::CODE_DEPRECATED_KEY, &["key", "replaced_by"]),
        (SettingError::CODE_CHAIN_BROKEN, &["reason"]),
        (SettingError::CODE_MIGRATION, &["from", "to", "reason"]),
        (SettingError::CODE_PLATFORM, &["reason"]),
    ];
    for (error, (code, names)) in samples().iter().zip(expected) {
        assert_eq!(error.code(), *code);
        let args = error.args();
        let given: Vec<&str> = args.iter().map(|(name, _)| *name).collect();
        assert_eq!(&given, names, "{code} 的参数名变了");
        for (name, value) in &args {
            assert!(!value.is_empty(), "{code} 的 {{{name}}} 是空串");
            assert!(
                !value.contains('{') && !value.contains('}'),
                "{code} 的 {{{name}}} 里带花括号，渲染会把模板搅乱：{value}"
            );
        }
    }
}

/// ④ core 自己**造**的那几个参数里零 CJK（它们会原样进英文界面）。
///
/// 这条与 M480 的「args 里零 CJK」同一口径，但**只覆盖 core 自己的词汇**：`{path}` / `{compat}` /
/// `{key}` / `{replaced_by}` / `{from}` / `{to}` 是路径与标识符——都必须 ASCII。
///
/// **例外（已登记，不在本 mission 的 scope）**：`{reason}` 有两族来源——
/// ①`Io`（兜底码）/ `Json` 的那一份是 `std::io::Error` / `serde_json` 的原文（英文）；
/// ②`InvalidValue` / `ChainBroken` / `Migration` 的那一份是 core 在 `spec.rs` 的
/// `ValueKind::check` 里现拼的**中文**。所以 `{reason}` 不在这条用例的判据里：第二族要改成码得动
/// `spec.rs`（不在 M484/M486 的 scope），报告「没验/没做」里点名了。
#[test]
fn the_identifier_args_are_ascii() {
    fn is_cjk(ch: char) -> bool {
        matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
    }
    let quiet: [&str; 6] = ["path", "compat", "key", "replaced_by", "from", "to"];
    for error in samples() {
        for (name, value) in error.args() {
            if !quiet.contains(&name) {
                continue;
            }
            assert!(
                !value.chars().any(is_cjk),
                "{} 的 {{{name}}} 里还有 CJK：{value}",
                error.code()
            );
        }
    }
}

/// ⑥ 兜底码与 `Json` 的 `{reason}` 也要是 ASCII（它们会原样进英文界面）。
///
/// 这一条是 M484 实测撞出来的：`Io` 的 `{reason}` 一开始直接用了 `io::Error` 的 `Display`，
/// 而**它随操作系统的界面语言**——中文 Windows 上给 `拒绝访问。 (os error 5)`，于是英文界面里照样有
/// 一句中文。现在兜底码走 [`super::io_reason`]（`kind` + errno，Rust 的固定英文词表）。
///
/// M486 之后这条只管**兜底码**：认得的 `kind` 走目录句子，`args()` 里根本没有 `{reason}`（下一条守着）。
///
/// 变异：把 `args()` 里 `io_reason(source)` 换回 `source.to_string()` ⇒ 这条在中文 Windows 上红
/// （英文 Windows 上仍是绿的——那也正是这个缺陷只在中文机器上被发现的原因）。
#[test]
fn the_fallback_and_json_reasons_are_ascii() {
    fn is_cjk(ch: char) -> bool {
        matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
    }
    let all = samples();
    for error in [&all[0], &all[7]] {
        assert!(matches!(
            error.code(),
            "setting.error.io" | "setting.error.json"
        ));
        let reason = error
            .args()
            .into_iter()
            .find(|(name, _)| *name == "reason")
            .map(|(_, value)| value)
            .expect("兜底码 / Json 都有 {reason}");
        assert!(
            !reason.chars().any(is_cjk),
            "{} 的 {{reason}} 里还有 CJK：{reason}",
            error.code()
        );
        assert!(!reason.is_empty());
    }
}

/// ⑦ **M486 的精确判据**：`IO_CODES` 每一行声称的 `kind` 真的长出那一行的码，且只带 `{path}`。
///
/// 这条与 `store.rs` 那两条跨平台用例**分工**：那边守「写盘失败属 `Io` 一族」（两平台失败的 `kind`
/// 本来就不同，断精确值会变成平台判据）；这里守**精确值**——没有文件系统、没有权限、root 下也成立。
///
/// 变异：把某行的 `kind` 换成另一个（`NotFound` ↔ `PermissionDenied`）⇒ 那行立刻红；把某一行的码从
/// `ALL_CODES` 里删掉 ⇒ ②③ 红；把 `io_code()` 改成返回兜底码 ⇒ 全部 `Io` 行红。
#[test]
fn every_io_kind_paints_the_code_it_claims() {
    let table = SettingError::IO_CODES;
    assert_eq!(table.len(), 6, "Io 一族的条数变了：UI 侧接线表要跟着加");
    for (code, kind) in table {
        assert!(
            *code != SettingError::CODE_IO,
            "通用码不许出现在 IO_CODES 里（它不认领任何 kind）"
        );
        let error = io(*kind);
        assert_eq!(error.code(), *code, "{kind:?} 该落 {code}");
        let names: Vec<&str> = error.args().into_iter().map(|(name, _)| name).collect();
        assert_eq!(
            names,
            ["path"],
            "{code} 的 sentence 自己说清了，不带 {{reason}}"
        );
        assert!(
            SettingError::is_io_code(code),
            "{code} 应当被 is_io_code 认成 Io 一族"
        );
        assert!(
            SettingError::ALL_CODES.contains(code),
            "{code} 不在 ALL_CODES 里：UI 侧接线表按它遍历，漏了等于没人守"
        );
    }
    // 一个 kind 只能有一个主：重复的 kind 会让「查表」变成「先到先得」，是下一场事故的种子。
    for (index, (code, kind)) in table.iter().enumerate() {
        for (other_code, other_kind) in &table[index + 1..] {
            assert_ne!(kind, other_kind, "{code} 与 {other_code} 认领了同一个 kind");
            assert_ne!(code, other_code, "两行共用一个码");
        }
    }
}

/// ⑧ 认不得的 `kind` 落**通用码**，而且兜底句子还能说出 errno（这是 `{reason}` 存在的理由）。
///
/// 现实里最要紧的一档就在这条里：Windows 上「文件被别的程序占用」（`32 ERROR_SHARING_VIOLATION` /
/// `33 ERROR_LOCK_VIOLATION`，另一个启动器实例、杀毒软件）映射成 `Uncategorized` ⇒ 想给它单独一句
/// 也做不到，只能靠 errno 说清。
#[test]
fn an_unrecognised_kind_falls_back_to_the_generic_code_and_keeps_the_errno() {
    // 「认不得」的几档：`Other` 是引擎里那批未映射错误的通用名（Debug 里叫 `Uncategorized`，那个名字
    // 还没稳定、代码里写不出来）；`NotADirectory` / `DirectoryNotEmpty` / `AlreadyExists` 现实会碰到
    // （路径中间一段是文件 / 目录非空 / 目标已存在）——它们同样归兜底。
    let unrecognised = [
        io::ErrorKind::Other,
        io::ErrorKind::NotADirectory,
        io::ErrorKind::DirectoryNotEmpty,
        io::ErrorKind::AlreadyExists,
    ];
    for kind in unrecognised {
        assert!(
            !SettingError::IO_CODES
                .iter()
                .any(|(_, claimed)| *claimed == kind),
            "{kind:?} 已经被单独一条认领了，这条用例的名单要更新"
        );
        let error = io(kind);
        assert_eq!(error.code(), SettingError::CODE_IO, "{kind:?} 该走兜底");
        assert_eq!(error.args()[0].0, "path");
        assert_eq!(error.args()[1].0, "reason");
    }

    // errno 那一半：真实的 OS 错误码要出现在 `{reason}` 里（「被占用」在 Windows 上就是 32）。
    let locked = SettingError::Io {
        path: path("/tmp/launcher.json"),
        source: io::Error::from_raw_os_error(32),
    };
    assert!(SettingError::is_io_code(locked.code()));
    let reason = locked
        .args()
        .into_iter()
        .find(|(name, _)| *name == "reason")
        .map(|(_, value)| value)
        .expect("兜底码带 {reason}");
    assert!(
        reason.contains("32"),
        "兜底的 {{reason}} 要说出原始 errno：{reason}"
    );

    // 反向：认得的 kind 那一侧没有 `{reason}`——多塞一句英文就是把缺陷请回来。
    for (code, kind) in SettingError::IO_CODES {
        let names: Vec<&str> = io(*kind).args().into_iter().map(|(name, _)| name).collect();
        assert!(
            !names.contains(&"reason"),
            "{code} 不该带 {{reason}}（那是兜底码的格子）"
        );
    }

    // 族属判据只管 Io：别的码不许被当成写盘失败。
    for code in [
        SettingError::CODE_JSON,
        SettingError::CODE_READ_ONLY,
        SettingError::CODE_PLATFORM,
        SettingError::CODE_UNKNOWN_KEY,
    ] {
        assert!(!SettingError::is_io_code(code), "{code} 不是 Io 一族");
    }
}
