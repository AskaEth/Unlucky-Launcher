//! M737：「额外游戏根」一节的用例（真设置文件 + 真临时目录）。
//!
//! 抓得住：校验漏一门（非法路径落盘）、添加/删除没写盘、删除误伤别的根、错误句不是人话。
//! 抓不住：真开窗点按钮（同一套状态与写盘函数；控件树由 `general` 的渲染器覆盖）。

use std::path::PathBuf;

use unlucky_i18n::catalog::Catalog;
use unlucky_i18n::Lang;

use super::*;

/// 一棵临时树：`<root>/cfg/config/launcher.json` + 两个真目录。
struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ull-m737-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("cfg").join("config")).expect("建 config");
        for name in ["a/.minecraft", "b/.minecraft"] {
            std::fs::create_dir_all(root.join(name)).expect("建根");
        }
        Self { root }
    }

    fn config(&self) -> PathBuf {
        self.root.join("cfg").join("config").join("launcher.json")
    }

    fn root_at(&self, name: &str) -> String {
        self.root.join(name).display().to_string()
    }

    fn text(&self) -> String {
        std::fs::read_to_string(self.config()).unwrap_or_default()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn state(fixture: &Fixture) -> State {
    State::fresh_at(Some(fixture.config()))
}

fn add(state: &mut State, path: &str) -> bool {
    state.set_draft(path.to_string());
    state.add()
}

/// 合法目录：进列表、写进真文件、从磁盘读得回来。
#[test]
fn a_valid_folder_is_added_and_persisted() {
    let fixture = Fixture::new("add");
    let mut state = state(&fixture);
    assert!(state.paths().is_empty(), "开局没有额外根");

    let path = fixture.root_at("a/.minecraft");
    assert!(add(&mut state, &path), "合法目录必须能加进去");
    assert_eq!(state.draft(), "", "加成功后清空草稿");
    assert_eq!(state.problem(), None);
    assert_eq!(state.paths(), std::slice::from_ref(&path));

    let disk = extra_roots_store::read(Some(&fixture.config()));
    assert_eq!(disk, [path], "文件里读回来的列表与内存里那份一致");
    assert!(fixture.text().contains("\"extra_roots\""));
}

/// 五类非法输入各自给出**各自**的原因，且文件一个字节都不变。
#[test]
fn every_invalid_input_is_refused_without_writing() {
    let fixture = Fixture::new("invalid");
    let mut state = state(&fixture);
    let baseline = fixture.text();

    let file = fixture.root.join("a-file");
    std::fs::write(&file, b"x").expect("写文件");

    for (input, want) in [
        ("   ", Problem::Empty),
        ("relative/.minecraft", Problem::Relative),
        (
            fixture.root.join("missing").to_str().expect("utf-8"),
            Problem::Missing,
        ),
        (file.to_str().expect("utf-8"), Problem::NotDir),
    ] {
        assert!(!add(&mut state, input), "{input} 不该被接受");
        assert_eq!(state.problem(), Some(want), "{input}");
        assert_eq!(fixture.text(), baseline, "{input} 被拒后文件不该变");
    }

    // 重复：大小写/尾斜杠不同也算同一个根（`key_of` 的判据）。
    let path = fixture.root_at("a/.minecraft");
    assert!(add(&mut state, &path));
    let before_duplicate = fixture.text();
    assert!(!add(&mut state, &format!("{path}/")), "同一个根不许加两次");
    assert_eq!(state.problem(), Some(Problem::Duplicate));
    assert_eq!(fixture.text(), before_duplicate, "重复被拒后文件不该变");
}

/// 删除只拿掉那一条；配置根（不在这个列表里）不受影响。
#[test]
fn remove_drops_only_the_selected_folder() {
    let fixture = Fixture::new("remove");
    let mut state = state(&fixture);
    let a = fixture.root_at("a/.minecraft");
    let b = fixture.root_at("b/.minecraft");
    assert!(add(&mut state, &a));
    assert!(add(&mut state, &b));
    assert_eq!(state.paths().len(), 2);

    assert!(state.remove(&a));
    assert_eq!(state.paths(), std::slice::from_ref(&b));
    assert_eq!(extra_roots_store::read(Some(&fixture.config())), [b]);
    assert!(!state.remove(&a), "删一条不在列表里的不许报成功");
}

/// 错误句真的从目录里来（不是 `⟪missing⟫`，也不是另一条的错误）。
#[test]
fn problem_sentences_come_from_the_catalog() {
    let catalog = Catalog::of(Lang::En);
    let empty = problem_text(&catalog, Problem::Empty);
    assert!(empty.contains("folder path"), "{empty}");
    let duplicate = problem_text(&catalog, Problem::Duplicate);
    assert!(duplicate.contains("already"), "{duplicate}");
    assert_ne!(empty, duplicate);
}

/// 产品构造函数不 panic：**没有设置文件**（`None`）时添加必须被拒为 `Storage`。
#[test]
fn a_missing_config_refuses_with_storage() {
    let fixture = Fixture::new("missing-config");
    let mut state = State::fresh_at(None);
    assert!(state.paths().is_empty());
    state.set_draft(fixture.root_at("a/.minecraft"));
    assert!(!state.add(), "没有设置文件时添加必须被拒");
    assert_eq!(state.problem(), Some(Problem::Storage));
}
