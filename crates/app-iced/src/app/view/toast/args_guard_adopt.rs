//! K8：导入已有版本失败的 **args 夹具**（`AdoptProblem` 12 + `AdoptError` 13 + 2 条缺参码；
//! M717 的两条显式 id 码在 13 条失败里）。
//!
//! 判据仍在 [`super::args_guard_extra`]（逐码覆盖 + En 无 CJK + 占位符填全）。
//! 夹具值口径：`version` / `path` / `dir` / `name` 是用户数据（夹具这里仍用语言中立样本，
//! 中文放行由本文件末尾的两条正反例单独证明）；`count` 是诊断参数。

/// 每个码的**真实参数名 + 夹具值**（顺序同 `catalog/adopt_failure.rs`）。
pub(crate) const ADOPT_FIXTURES: &[(&str, &[(&str, &str)])] = &[
    // ── AdoptProblem 十二类
    (
        "manifest_missing",
        &[
            ("version", "1.19.4"),
            ("path", "/game/versions/1.19.4/1.19.4.json"),
        ],
    ),
    ("version_id_invalid", &[("version", "..")]),
    (
        "manifest_unreadable",
        &[("path", "/game/versions/1.20.1/1.20.1.json")],
    ),
    (
        "manifest_invalid_json",
        &[("path", "/game/versions/1.20.1/1.20.1.json")],
    ),
    (
        "manifest_missing_id",
        &[("path", "/game/versions/1.20.1/1.20.1.json")],
    ),
    (
        "manifest_id_mismatch",
        &[
            ("version", "1.20.1"),
            ("path", "/game/versions/1.20.1/1.20.1.json"),
        ],
    ),
    ("directory_unreadable", &[("path", "/game/versions/1.20.1")]),
    ("outside_game_root", &[("path", "/game/versions/1.20.1")]),
    ("symlink_unresolvable", &[("path", "/game/versions/1.20.1")]),
    ("missing_parent", &[("version", "1.20.1"), ("dir", "1.21")]),
    ("circular_inheritance", &[]),
    ("inheritance_invalid", &[]),
    // ── AdoptError 十一类
    ("adopt_io", &[]),
    (
        "adopt_version_not_found",
        &[("version", "1.20.1"), ("dir", "/game/versions/1.20.1")],
    ),
    (
        "adopt_not_adoptable",
        &[("version", "1.19.4"), ("count", "2")],
    ),
    ("adopt_duplicate_name", &[("name", "survival")]),
    (
        "adopt_already_registered",
        &[("version", "1.20.1"), ("name", "survival")],
    ),
    (
        "adopt_target_not_empty",
        &[("path", "/ull/data/instances/1.20.1")],
    ),
    ("adopt_target_invalid", &[]),
    (
        "adopt_no_free_run_dir",
        &[("dir", "/ull/data/instances/1.20.1")],
    ),
    ("adopt_config_surface_unsafe", &[("path", "/game/config")]),
    (
        "adopt_write_surface_in_game_tree",
        &[("path", "/game/.ULL/data")],
    ),
    ("adopt_versions_unreadable", &[("path", "/game/versions")]),
    // ── M711 缺参码（模板不含占位符）
    ("adopt.problem.path_missing", &[]),
    ("adopt.failure.path_missing", &[]),
    // ── M717 显式 id 导入（模板不含占位符）
    ("adopt_import_id_conflict", &[]),
    ("adopt_import_root_not_discovered", &[]),
];

#[cfg(test)]
mod tests {
    use super::ADOPT_FIXTURES;

    /// 中文用户路径（`{path}` / `{version}`）必须放行：它们是用户机器上的真实字符串。
    #[test]
    fn a_chinese_user_path_in_adopt_args_is_not_a_violation() {
        let fixture: &[(&str, &[(&str, &str)])] = &[(
            "manifest_missing",
            &[
                ("version", "樱落怡然客户端"),
                (
                    "path",
                    "D:/游戏/versions/樱落怡然客户端/樱落怡然客户端.json",
                ),
            ],
        )];
        assert_eq!(
            super::super::violations(fixture),
            Vec::<String>::new(),
            "用户数据参数写中文必须绿（白名单边界）"
        );
    }

    /// `{count}` 是诊断参数：把中文塞进去必须被点名判红。
    #[test]
    fn a_chinese_diagnostic_arg_in_adopt_is_a_violation() {
        let found = super::super::violations(&[(
            "adopt_not_adoptable",
            &[("version", "1.19.4"), ("count", "两个")],
        )]);
        assert!(
            found.iter().any(|item| item.contains("adopt_not_adoptable")
                && item.contains("{count}")
                && item.contains("CJK")),
            "诊断参数含 CJK 必须判红，实际 {found:?}"
        );
    }

    /// 夹具条数钉住：27 = 12 问题变体 + 13 失败变体 + 2 条缺参码（删一条就会在并集断言之外先红）。
    #[test]
    fn the_adopt_fixture_set_covers_every_code() {
        assert_eq!(
            ADOPT_FIXTURES.len(),
            27,
            "12 条问题变体 + 13 条失败变体（含 M717 两导入码）+ 2 条缺参码"
        );
    }
}
