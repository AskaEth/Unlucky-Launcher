//! 助手组 / MCP 令牌行「写盘失败原因」的**键化**守门（M479 起，M484 扩到 core 的 `SettingError`，
//! M485 换成结构体）。
//!
//! ## 这一组守的是什么
//!
//! 用户可见缺陷：英文界面上点「保存」，磁盘那边拒了，回执里那半句是**中文**。修法有两半：
//! **求值**（[`super::reason`]：码 + args → 目录文案）与**接线**（`store::commit` / `token::write`
//! 交的是 [`super::SettingFailure`]、`view::notice_line` / `mcp::once` 真的过了 [`super::reason`]）。
//!
//! | 用例 | 抓得住 | 抓不住 |
//! |---|---|---|
//! | [`every_skip_code_paints_a_translation`] | 三档 `SkipReason` 有一条漏接线（那档会画码）；目录里漏译文（`⟪missing⟫`）；中英抄串 | `view.rs` 忘了调 `reason`（那一半靠下一条的手工核对 + 复审读 diff） |
//! | [`every_core_error_code_is_wired`] | core 的十六条码有一条没接线（那条会退回 core 原文）；目录里漏一条译文 | core 明天加**第十七条**码（会走兜底画原文，没有编译器能报错） |
//! | `every_io_kind_in_core_paints_a_catalogue_sentence`（在 `keys_io_tests.rs`） | core 的 `IO_CODES` 加了 kind 却忘了加目录 / 忘了接线（M486 的任务书点名那条）；目录里多出一条没人认领的 `SettingsErrorIo*` | `kind` 认不得时的兜底句（那是通用码的事） |
//! | [`the_refused_line_of_a_core_error_is_english_on_one_side_only`] | 标记为「整句都该是英文」的那几条里冒出一个汉字（**M484 任务书 ④ 的变异点**）；码上屏；参数没进句子 | `{reason}` 那一族的债（下一条单列） |
//! | [`the_reason_arg_is_the_only_chinese_part_left`] | 有人把「`{reason}` 还是中文」这条债**藏**起来（那四条必须**只**在 `{reason}` 上有汉字） | `spec.rs` 的那几句中文本身（不在本 crate） |
//! | [`an_unmapped_reason_paints_the_original_text`] | 有人把「不是码的那一类」改成画空 / 画 `⟪missing⟫` / 猜成码 | 那句原话本身是中文 |
//! | [`an_unknown_code_paints_the_core_prose_not_a_blank`] | 有人把「认不出」改成画空 / 画 `⟪missing⟫` / 画码 | core 的原文本身是中文 |
//! | [`the_code_is_ascii_so_it_can_be_grepped_and_logged`] | 码 / 参数名跑出 ASCII（grep 不到、日志里是转义） | 码本身写错（那是 `of()` 查表的事，上面两条守着） |
//! | [`there_is_no_decoder_so_a_wire_looking_sentence_stays_a_sentence`] | 有人把解码请回来（`reason` 又收 `&str` / 给结构体加个 `parse`）：那段「长得像旧码串」的散文会被拆开画；三段不再与 core 的三样逐字相等 | 文案对不对（那是上面几条的事） |
//!
//! ## 与设置行那两条的区别（别照抄「画空」）
//!
//! 设置行迁移后 prose 是**空串** ⇒ 认不出码时画空是契约 (a) 的既定代价。这条通道的「原文」是 core
//! 给的错误句子（非空）⇒ 认不出就**画原文**。两种处置都写在各自模块头，理由不同，不要统一。

use unlucky_core::platform::error::PlatformError;
use unlucky_core::setting::error::SettingError;
use unlucky_core::setting::schema::{SchemaCompat, SchemaVersion};
use unlucky_core::setting::store::SkipReason;
use unlucky_i18n::{Catalog, Key, Lang};

use super::super::store::skip_code;
use super::{
    of, reason, refused_line, SettingFailure, CODE_NOT_DIRTY, CODE_READ_ONLY, CODE_UNREADABLE,
    ERROR_TABLE, SKIP_TABLE,
};

/// 三档 `SkipReason` 都在表里，且每条码在两套语言里都求得出**非码、非缺译、中英不同**的句子。
///
/// 抓得住：① `store.rs` 的 `skip_code` 返回了一个表里没有的码（那档在界面上画码）——逐个档位查；
/// ② 目录里漏译文（`⟪missing⟫`）；③ 中英抄串（两侧一样）；④ 表里多出一条没人用的码。
#[test]
fn every_skip_code_paints_a_translation() {
    let declared = [
        (SkipReason::NotDirty, CODE_NOT_DIRTY),
        (SkipReason::ReadOnly, CODE_READ_ONLY),
        (SkipReason::Unreadable, CODE_UNREADABLE),
    ];
    assert_eq!(
        SKIP_TABLE.len(),
        declared.len(),
        "接线表的条数应当与档位数一致"
    );
    for (row, code) in declared {
        assert_eq!(
            skip_code(row),
            code,
            "store.rs 的 skip_code 与本表的码必须逐字相同"
        );
        assert!(of(code).is_some(), "{code} 不在接线表里");
    }

    let en = Catalog::of(Lang::En);
    let zh = Catalog::of(Lang::ZhCn);
    for &(code, key) in SKIP_TABLE {
        for catalog in [en, zh] {
            let text = catalog.text(key);
            assert_ne!(
                text,
                code,
                "{} 的 {code} 画出来还是码本身",
                catalog.lang().tag()
            );
            assert!(
                !text.starts_with('⟪'),
                "{} 的 {code} 缺译：{text}",
                catalog.lang().tag()
            );
        }
        assert_ne!(
            reason(en, &SettingFailure::skipped(code)),
            reason(zh, &SettingFailure::skipped(code)),
            "{code} 在两套语言里是同一句（抄串或没翻）"
        );
    }
}

/// 每个变体一个样本（穷尽：`ERROR_TABLE` 的条数就是 core 的 `ALL_CODES`）。`Io` 七条按 `kind` 造：
/// 第一条用 `Other` 代表「core 的 `IO_CODES` 里没有的 kind」（引擎里那类叫 `Uncategorized`，但未稳定、
/// 名字不可用）。
fn sample(code: &str) -> SettingError {
    let io = |kind: std::io::ErrorKind| SettingError::Io {
        path: "/tmp/launcher.json".into(),
        source: std::io::Error::new(kind, "denied"),
    };
    match code {
        SettingError::CODE_IO => io(std::io::ErrorKind::Other),
        SettingError::CODE_IO_PERMISSION_DENIED => io(std::io::ErrorKind::PermissionDenied),
        SettingError::CODE_IO_NOT_FOUND => io(std::io::ErrorKind::NotFound),
        SettingError::CODE_IO_DISK_FULL => io(std::io::ErrorKind::StorageFull),
        SettingError::CODE_IO_READ_ONLY_VOLUME => io(std::io::ErrorKind::ReadOnlyFilesystem),
        SettingError::CODE_IO_IS_A_DIRECTORY => io(std::io::ErrorKind::IsADirectory),
        SettingError::CODE_IO_INVALID_FILENAME => io(std::io::ErrorKind::InvalidFilename),
        SettingError::CODE_JSON => SettingError::Json {
            path: "/tmp/launcher.json".into(),
            source: serde_json::from_str::<i32>("\"text\"").expect_err("这不是 i32"),
        },
        SettingError::CODE_READ_ONLY => SettingError::ReadOnly {
            path: "/tmp/launcher.json".into(),
        },
        SettingError::CODE_UNREADABLE => SettingError::Unreadable {
            path: "/tmp/launcher.json".into(),
            compat: SchemaCompat::Invalid,
        },
        SettingError::CODE_UNKNOWN_KEY => SettingError::UnknownKey {
            key: "nope.key".to_string(),
        },
        SettingError::CODE_INVALID_VALUE => SettingError::InvalidValue {
            key: "ai.model".to_string(),
            reason: "文本 99 字符，超过上限 64".to_string(),
            // 生产形状：`SettingSchema::validate` 走 `ValueKind::problem`，两份说法都给。
            // `args()` 只交中文 `reason`；英文中立说法只给 `machine()`（9 句 Toast 用）。
            neutral_reason: Some("text is 99 chars, limit 64".to_string()),
        },
        SettingError::CODE_DEPRECATED_KEY => SettingError::DeprecatedKey {
            key: "old.key".to_string(),
            replaced_by: "new.key",
        },
        SettingError::CODE_CHAIN_BROKEN => SettingError::ChainBroken {
            reason: "缺环 3".to_string(),
        },
        SettingError::CODE_MIGRATION => SettingError::Migration {
            from: SchemaVersion::new(1, 0, 0),
            to: SchemaVersion::new(2, 0, 0),
            reason: "缺一步".to_string(),
        },
        other => {
            assert_eq!(other, SettingError::CODE_PLATFORM, "未知的码：{other}");
            SettingError::Platform(PlatformError::NoExecutableDir)
        }
    }
}

/// core 的十六条码**一条不漏**地接上了目录，且每条都有一条非码、非缺译的句子。
#[test]
fn every_core_error_code_is_wired() {
    assert_eq!(
        ERROR_TABLE.len(),
        SettingError::ALL_CODES.len(),
        "core 的码数变了：这里要跟着加一条（不然那条会退回 core 原文）"
    );
    let en = Catalog::of(Lang::En);
    for code in SettingError::ALL_CODES {
        let key = of(code).unwrap_or_else(|| panic!("{code} 不在接线表里"));
        for catalog in [en, Catalog::of(Lang::ZhCn)] {
            let text = catalog.text(key);
            assert!(
                !text.starts_with('⟪'),
                "{} 缺译：{text}",
                catalog.lang().tag()
            );
            assert_ne!(text, *code, "画出来还是码本身：{text}");
        }
    }
}

/// 整句都该是英文的那六条：**英文侧零 CJK**、**中文侧有汉字**、两侧不同、码不上屏、参数进句子。
///
/// 这是 M484 任务书 ④ 的变异目标：把其中任意一条的英文模板写成一句中文
/// （`catalog/settings/ai.rs` 里 `SettingsErrorReadOnly` 的 en 槽），这条立刻红。
/// `Io` 一族的分化六条在 `keys_io_tests.rs` 里逐个验（那边同时看得见 core 的 `IO_CODES`）。
#[test]
fn the_refused_line_of_a_core_error_is_english_on_one_side_only() {
    const ASCII_ON_EN: [&str; 6] = [
        SettingError::CODE_IO,
        SettingError::CODE_JSON,
        SettingError::CODE_READ_ONLY,
        SettingError::CODE_UNREADABLE,
        SettingError::CODE_UNKNOWN_KEY,
        SettingError::CODE_DEPRECATED_KEY,
    ];
    for code in ASCII_ON_EN {
        let error = sample(code);
        assert_eq!(error.code(), code);
        let failure = SettingFailure::from(&error);
        let en = refused_line(Catalog::of(Lang::En), &failure);
        let zh = refused_line(Catalog::of(Lang::ZhCn), &failure);
        assert_ne!(en, zh, "{code} 两侧是同一句（码没接上目录）");
        assert!(!en.chars().any(is_cjk), "{code} 的英文里还有中文：{en}");
        assert!(zh.chars().any(is_cjk), "{code} 的中文里没有汉字：{zh}");
        assert!(!en.contains(code), "{code} 的码本身上了屏：{en}");
        assert!(!en.contains('{'), "{code} 的英文里还留着占位符：{en}");
        assert!(!zh.contains('{'), "{code} 的中文里还留着占位符：{zh}");
        for (_, value) in error.args() {
            assert!(en.contains(&value), "{code} 的参数没进句子：{en}");
        }
    }
}

/// 剩下的四条**只**在 `{reason}` 上有汉字：M685 起 `args()` 仍交中文原句（AI / MCP / 通用设置页
/// 画的是它），语言中立说法只走 `machine()`（9 句 Toast 的 `{error}`）。
///
/// 这条用例的作用是**把债钉在明处**：谁要是把 `{reason}` 从模板里删掉（让英文看起来「干净」），
/// 或者给别的参数偷偷塞中文，这里就红。
#[test]
fn the_reason_arg_is_the_only_chinese_part_left() {
    const CARRIES_CORE_PROSE: [&str; 4] = [
        SettingError::CODE_INVALID_VALUE,
        SettingError::CODE_CHAIN_BROKEN,
        SettingError::CODE_MIGRATION,
        SettingError::CODE_PLATFORM,
    ];
    for code in CARRIES_CORE_PROSE {
        let error = sample(code);
        let reason_arg = error
            .args()
            .into_iter()
            .find(|(name, _)| *name == "reason")
            .map(|(_, value)| value)
            .expect("这四条都有 {reason}");
        assert!(
            reason_arg.chars().any(is_cjk),
            "{code} 的 {{reason}} 不再是中文了——那这条用例的前提变了，删掉它"
        );
        let failure = SettingFailure::from(&error);
        let en = refused_line(Catalog::of(Lang::En), &failure);
        // 把 `{reason}` 的值整段剔掉之后，英文那一行必须一个汉字都不剩。
        let without_reason = en.replace(&reason_arg, "");
        assert!(
            !without_reason.chars().any(is_cjk),
            "{code} 的英文里除了 {{reason}} 还有中文：{en}"
        );
        assert!(!en.contains(code), "{code} 的码上了屏：{en}");
    }
}

/// 认不出的码**画 core 的原文**（结构体里带着 prose），不画空白、不画 `{path}`。
///
/// 抓得住：①有人把兜底改成画空（错误场景画白，用户不知道保存失败了）；②有人改成画码（用户看到
/// `setting.error.future` 而不是「为什么没写进去」）；③code 换了而 args 还在 ⇒ 模板会印出 `{path}`
/// 这种生占位符——这三条兜底都不许发生。
#[test]
fn an_unknown_code_paints_the_core_prose_not_a_blank() {
    let error = SettingError::ReadOnly {
        path: "/tmp/launcher.json".into(),
    };
    let prose = format!("{error}");
    // core 明天加第十七条码的样子：码换了、原文与 args 都跟着来，而接线表里没有那条码。
    let mut unwired = SettingFailure::from(&error);
    unwired.code = Some("setting.error.future_code");
    assert!(
        of("setting.error.future_code").is_none(),
        "这条用例的前提：表里没有那条假码"
    );
    for lang in Lang::ALL {
        let painted = reason(Catalog::of(*lang), &unwired);
        assert_eq!(painted, prose, "{} 没画 core 的原文", lang.tag());
        assert!(!painted.is_empty(), "{} 把失败吞成了空白", lang.tag());
        assert!(
            !painted.contains('{'),
            "{} 画出了生占位符：{painted}",
            lang.tag()
        );
    }
}

/// **不是码**的那一类（本页自己写的一句原话：内存态设置桥没有文件路径 / 取不到 OS 熵）照原样上屏。
///
/// 抓得住：有人图省事把这一档也接到 `⟪missing⟫` 上，或者去猜它「是不是某个码」（core 的原文会被吞掉）。
#[test]
fn an_unmapped_reason_paints_the_original_text() {
    let raw = "settings 文件被别的写者锁住了";
    let sentence = SettingFailure::prose(raw);
    for lang in Lang::ALL {
        let catalog = Catalog::of(*lang);
        assert_eq!(
            reason(catalog, &sentence),
            raw,
            "{} 改动了他人的原文",
            lang.tag()
        );
    }
    // 空串也是「原文」，不再二次编造（渲染层自己会拼成「Not saved: 」——那是上一层的排版问题）。
    assert_eq!(
        reason(Catalog::of(Lang::En), &SettingFailure::prose("")),
        ""
    );

    // 认不出的那类拼进整行之后，用户看到的仍然是原文（不是空白、不是 `⟪missing⟫`）。
    let line = refused_line(Catalog::of(Lang::En), &sentence);
    assert!(line.contains(raw), "整行里丢了原文：{line}");
    assert!(!line.starts_with('⟪'), "{line}");

    // 反向：认识的码**不许**原样返回（否则等于没接线）。
    assert_ne!(
        reason(
            Catalog::of(Lang::En),
            &SettingFailure::skipped(CODE_READ_ONLY)
        ),
        CODE_READ_ONLY
    );
    assert_ne!(
        of(CODE_READ_ONLY),
        Some(Key::SettingsAiNoStorage),
        "三条 `SkipReason` 各有自己的句子，别拿一条泛泛的顶上"
    );
}

/// 码与参数名都是 ASCII：能 grep、能进日志（M484「码串里零中文码」那条守则换了形状，守的东西不变）。
#[test]
fn the_code_is_ascii_so_it_can_be_grepped_and_logged() {
    for code in SettingError::ALL_CODES {
        let failure = SettingFailure::from(&sample(code));
        let stored = failure.code.expect("core 的错误一定带码");
        assert!(stored.is_ascii(), "{code} 的码不是 ASCII：{stored}");
        assert_eq!(stored, *code, "装进结构体的不是这个码");
        for (name, _) in &failure.args {
            assert!(name.is_ascii(), "{code} 的参数名不是 ASCII：{name}");
        }
    }
}

/// **M485 的结构性收益**：没有解码器，就没有「畸形串」这一类输入。
///
/// 抓得住：①有人把解码请回来（`reason` 又收 `&str`，或者给 [`SettingFailure`] 加个 `parse(&str)`）——
/// 那时下面这段「长得像旧码串」的散文会被拆开、画成目录句子，而不是原样上屏；②三段开始互相推导
/// （比如从 prose 里再拆出 args）——那时它们不再与 core 的三个访问器逐字相等。
///
/// 守的不是文案，是**形状**：`code` / `prose` / `args` 只能由构造点给出（`from(&error)` / `skipped` /
/// `prose`），任何一段都不需要从另一段里拆出来。旧世界那条 `\u{1f}ull-setting-error\u{1f}…` 码串
/// 现在只是一整句话。
#[test]
fn there_is_no_decoder_so_a_wire_looking_sentence_stays_a_sentence() {
    // M484 那套编码器的产物，逐字节照抄（头 + 标记 + 码 + 原文 + 一个 args）。
    let legacy = "\u{1f}ull-setting-error\u{1f}setting.error.read_only\u{1f}文件只读，拒绝保存: /tmp/x\u{1f}path=/tmp/x";
    let sentence = SettingFailure::prose(legacy);
    for lang in Lang::ALL {
        let painted = reason(Catalog::of(*lang), &sentence);
        assert_eq!(painted, legacy, "{} 把一句话当码串拆了", lang.tag());
    }

    // 三段各归各位：装进去的就是 core 交出来的（没有编 / 解码这一步）。
    let error = SettingError::InvalidValue {
        key: "ai.model".to_string(),
        reason: "太长".to_string(),
        neutral_reason: Some("too long".to_string()),
    };
    let failure = SettingFailure::from(&error);
    assert_eq!(failure.code, Some(error.code()));
    assert_eq!(failure.prose, error.to_string());
    assert_eq!(failure.args, error.args());
    assert!(
        failure
            .args
            .iter()
            .any(|(name, value)| *name == "reason" && value == "太长"),
        "args() 必须仍交中文 reason（neutral_reason 只给 machine() 用）"
    );
}

/// CJK 判据（与 `i18n` 的 `bridge::is_cjk` 同一口径的测试副本）。
fn is_cjk(ch: char) -> bool {
    matches!(ch as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// 出图种子（`ULL_AI_STATE=save-write-failed`）种的是**真发起一次写**的结果，不是手搓的句子。
///
/// 这条守的是「M484 的修复**看得见**」：那张截图上的回执必须由目录现求（英文侧那句），而不是回到
/// `store.rs` 以前直接返回的中文。没有设置文件路径时（内存态桥）种子什么都不种——回执空着，
/// 一眼能看出跑错了，而不是偷偷画一句假话。
#[test]
fn the_screenshot_seed_plants_whatever_core_really_said() {
    use crate::pages::settings::ai::state::{SaveNotice, State};

    let seeded = State::screenshot_seed("save-write-failed").expect("种子");
    match &seeded.notice {
        // 只有真拒绝了才会有回执；这条用例的环境（测试进程）里桥可能是内存态的，两种都合法。
        Some(SaveNotice::Failed(planted)) => {
            let code = planted
                .code
                .expect("种子必须种 core 真那条错误（不是本页手写的一句话）");
            assert!(of(code).is_some(), "种出来的码必须接得上目录：{code}");
            assert!(
                !planted.prose.is_empty(),
                "core 的原文必须跟着过来（认不出码时画的就是它）"
            );
            let line = refused_line(Catalog::of(Lang::En), planted);
            assert!(!line.chars().any(is_cjk), "回执里还有中文：{line}");
        }
        None => {}
        other => panic!("save-write-failed 不该种出别的回执：{other:?}"),
    }
}
