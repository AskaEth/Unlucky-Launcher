//! `ModError` 的码 / 参数 / `Display` 判据（`error.rs` 贴 400 行后拆出）。

use super::*;

fn all() -> Vec<ModError> {
    vec![
        ModError::UnsafeName {
            file: "a/b.jar".into(),
            detail: "含分隔符".into(),
        },
        ModError::ModsDirUnusable {
            dir: PathBuf::from("D:/ULL/run/mods"),
            detail: "不是目录".into(),
        },
        ModError::NotFound {
            file: "sodium.jar".into(),
            dir: PathBuf::from("D:/ULL/run/mods"),
        },
        ModError::NotARegularFile {
            file: "config".into(),
            detail: "是目录".into(),
        },
        ModError::Collision {
            file: "sodium.jar".into(),
            target: "sodium.jar.disabled".into(),
            dir: PathBuf::from("D:/ULL/run/mods"),
        },
        ModError::Rename {
            file: "sodium.jar".into(),
            target: "sodium.jar.disabled".into(),
            detail: "被占用".into(),
        },
    ]
}

/// 六条码是稳定字面量（ASCII、点分、`mods.` 前缀）。
#[test]
fn every_variant_keeps_a_stable_ascii_code() {
    let mut codes: Vec<&str> = all().iter().map(ModError::code).collect();
    codes.sort_unstable();
    codes.dedup();
    assert_eq!(codes.len(), 6, "六个变体必须各有自己的码");
    for code in codes {
        assert!(code.is_ascii(), "码必须是 ASCII：{code}");
        assert!(code.starts_with("mods."), "码必须带 mods. 前缀：{code}");
    }
}

/// 参数只放用户数据（文件名 / 路径）；中文文件名与中文路径**必须放行**。
#[test]
fn args_allow_chinese_user_paths_and_file_names() {
    let error = ModError::NotFound {
        file: "我的模组.jar".into(),
        dir: PathBuf::from("D:/游戏/实例/mods"),
    };
    assert_eq!(
        error.args(),
        vec![
            ("file", "我的模组.jar".to_string()),
            ("dir", "D:/游戏/实例/mods".to_string()),
        ]
    );

    let collision = ModError::Collision {
        file: "我的模组.jar".into(),
        target: "我的模组.jar.disabled".into(),
        dir: PathBuf::from("D:/游戏/mods"),
    };
    assert_eq!(
        collision.args(),
        vec![
            ("file", "我的模组.jar".to_string()),
            (
                "path",
                PathBuf::from("D:/游戏/mods")
                    .join("我的模组.jar.disabled")
                    .display()
                    .to_string()
            ),
        ]
    );
}

/// 控制字符 / 不可见格式字符先剥掉；清洗后非空仍进参数，空才丢弃。
#[test]
fn args_clean_control_and_invisible_characters() {
    let error = ModError::Rename {
        file: "bad\u{202e}.jar".into(),
        target: "x.jar.disabled".into(),
        detail: "被占用".into(),
    };
    assert_eq!(
        error.args(),
        vec![("file", "bad.jar".to_string())],
        "RLO 剥掉后文件名仍可用，不该整条丢弃"
    );

    let empty = ModError::UnsafeName {
        file: "\u{202e}".into(),
        detail: "空".into(),
    };
    assert!(empty.args().is_empty(), "只含不可见字符 ⇒ 清洗后为空才丢弃");
}

/// M711：清洗后为空的用户数据位换成缺参码（文件优先于目录）。
#[test]
fn empty_cleaned_user_data_switches_to_the_missing_codes() {
    let file_missing = ModError::UnsafeName {
        file: "\u{200b}".into(),
        detail: "空".into(),
    };
    assert!(file_missing.args().is_empty());
    assert_eq!(file_missing.effective_code(), ModError::CODE_FILE_MISSING);

    let dir_missing = ModError::ModsDirUnusable {
        dir: PathBuf::from("\u{200b}"),
        detail: "空".into(),
    };
    assert!(dir_missing.args().is_empty());
    assert_eq!(dir_missing.effective_code(), ModError::CODE_DIR_MISSING);

    let both = ModError::NotFound {
        file: "\u{200b}".into(),
        dir: PathBuf::from("\u{200b}"),
    };
    assert_eq!(
        both.effective_code(),
        ModError::CODE_FILE_MISSING,
        "文件名与目录同时为空时文件名优先"
    );

    let not_found = ModError::NotFound {
        file: "a.jar".into(),
        dir: PathBuf::from("\u{200b}"),
    };
    assert_eq!(
        not_found.effective_code(),
        ModError::CODE_DIR_MISSING,
        "文件参数还在、目录为空时换目录缺参码"
    );

    let collision = ModError::Collision {
        file: "a.jar".into(),
        target: String::new(),
        dir: PathBuf::new(),
    };
    assert_eq!(
        collision.effective_code(),
        ModError::CODE_DIR_MISSING,
        "`{{path}}` 清洗后为空同样换目录缺参码"
    );

    let cleaned = ModError::UnsafeName {
        file: "\u{200b}a.jar".into(),
        detail: "含格式字符".into(),
    };
    assert_eq!(
        cleaned.effective_code(),
        ModError::CODE_UNSAFE_NAME,
        "清洗后非空仍走原码"
    );
}

/// `Display` 逐字不动（参数是加法，不是替换）。
#[test]
fn display_is_still_the_exact_old_sentence() {
    let error = ModError::NotFound {
        file: "sodium.jar".into(),
        dir: PathBuf::from("D:/ULL/run/mods"),
    };
    assert_eq!(
        error.to_string(),
        "mods 目录里没有 sodium.jar（D:/ULL/run/mods）"
    );

    let collision = ModError::Collision {
        file: "a.jar".into(),
        target: "a.jar.disabled".into(),
        dir: PathBuf::from("D:/ULL/run/mods"),
    };
    assert_eq!(
        collision.to_string(),
        format!(
            "a.jar 改不成 a.jar.disabled：同名文件已存在（{}）——不覆盖，请先处理那个文件",
            PathBuf::from("D:/ULL/run/mods")
                .join("a.jar.disabled")
                .display()
        )
    );
}
