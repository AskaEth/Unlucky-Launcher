//! `adopt::import` 的用例：幂等 / 零写入 / id 冲突 / 根不在发现表 / 两个根同名版本。
//!
//! 全部用临时目录，不碰网络、不碰开发机上的真实 `.minecraft`。

use std::path::{Path, PathBuf};

use super::*;
use crate::game::adopt::AdoptError;
use crate::game::instance_id::external_instance_id;
use crate::game::profiles::{InstanceProfile, ProfileId, ProfileList};
use crate::game::roots::{self, GameRoot, RootSource};
use crate::game::GameLayout;
use crate::platform::layout::LauncherLayout;

struct Fixture {
    base: PathBuf,
    launcher: LauncherLayout,
    configured: GameLayout,
    external: GameLayout,
    roots: Vec<GameRoot>,
}

impl Fixture {
    fn new(tag: &str) -> Self {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let base =
            std::env::temp_dir().join(format!("ull-import-{tag}-{}-{seq}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let launcher = LauncherLayout::new(base.join("data").join(".ULL"));
        let configured_root = base.join("ull").join(".minecraft");
        let external_root = base.join("ull").join("hmcl").join(".minecraft");
        write_version(&configured_root, "1.20.4");
        write_version(&external_root, "1.20.4");
        let configured = GameLayout::new(&configured_root);
        // 规则②从配置根的父目录发现 hmcl/.minecraft（根表与生产同源）。
        let roots = roots::all(&configured, None, None);
        Self {
            base,
            launcher,
            configured,
            external: GameLayout::new(external_root),
            roots,
        }
    }

    fn request(&self, version_id: &str) -> ImportRequest {
        ImportRequest::new(self.external.clone(), version_id)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn write_version(root: &Path, version_id: &str) {
    let dir = root.join("versions").join(version_id);
    std::fs::create_dir_all(&dir).expect("建版本目录");
    std::fs::write(
        dir.join(format!("{version_id}.json")),
        format!(r#"{{"id":"{version_id}"}}"#),
    )
    .expect("写版本清单");
}

/// 目录树快照：路径 + 文件内容（`None` = 目录）。排序后比较。
///
/// 抓得住：内容改写、增删文件、目录结构变化。抓不住：只改 mtime 的写入（本单不涉及这种写）。
fn tree(root: &Path) -> Vec<(PathBuf, Option<Vec<u8>>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                out.push((path.clone(), None));
                stack.push(path);
            } else {
                out.push((path.clone(), Some(std::fs::read(&path).unwrap_or_default())));
            }
        }
    }
    out.sort();
    out
}

fn code(error: &AdoptError) -> &'static str {
    error.code()
}

/// 导入外部根：档案落盘、id = ext(根, 版本)、缺省名带根路径、外部根零写入。
#[test]
fn import_writes_only_under_the_launcher_data_root() {
    let fixture = Fixture::new("create");
    let before = tree(fixture.external.root());

    let outcome = import(
        &fixture.launcher,
        &fixture.roots,
        &fixture.request("1.20.4"),
    )
    .expect("导入应成功");

    assert!(outcome.created);
    assert!(!outcome.already_imported);
    assert_eq!(
        outcome.instance_id,
        external_instance_id(&roots::key_of(fixture.external.root()), "1.20.4")
    );
    assert!(
        outcome
            .name
            .contains(&fixture.external.root().display().to_string()),
        "外部根的缺省名必须带根路径：{}",
        outcome.name
    );
    assert!(outcome.config_path.as_deref().is_some_and(Path::is_file));
    assert_eq!(outcome.source, RootSource::Sibling);
    assert_eq!(
        before,
        tree(fixture.external.root()),
        "外部根一个字节都不许动"
    );

    let profiles =
        crate::game::install::instance::read_profiles(&fixture.launcher).expect("读档案");
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles.profiles[0].id.as_str(), outcome.instance_id);
}

/// 第二次导入同一 `(根, 版本)`：`created:false` / `already_imported:true`，两边都零写入。
#[test]
fn a_second_import_is_idempotent_and_writes_nothing() {
    let fixture = Fixture::new("idempotent");
    let first = import(
        &fixture.launcher,
        &fixture.roots,
        &fixture.request("1.20.4"),
    )
    .expect("第一次导入");

    let launcher_before = tree(&fixture.base.join("data"));
    let external_before = tree(fixture.external.root());
    let second = import(
        &fixture.launcher,
        &fixture.roots,
        &fixture.request("1.20.4"),
    )
    .expect("第二次导入");

    assert!(!second.created);
    assert!(second.already_imported);
    assert_eq!(second.instance_id, first.instance_id);
    assert_eq!(second.name, first.name);
    assert_eq!(
        launcher_before,
        tree(&fixture.base.join("data")),
        "第二次不许写数据根"
    );
    assert_eq!(external_before, tree(fixture.external.root()));
}

/// 同一个 id 换一个展示名再导入 ⇒ `adopt_import_id_conflict`，且零写入。
#[test]
fn a_second_import_with_another_name_is_an_id_conflict() {
    let fixture = Fixture::new("conflict-name");
    let mut first_request = fixture.request("1.20.4");
    first_request.name = Some("survival".to_owned());
    import(&fixture.launcher, &fixture.roots, &first_request).expect("第一次导入");

    let before = tree(&fixture.base.join("data"));
    let mut second = fixture.request("1.20.4");
    second.name = Some("creative".to_owned());
    let error = import(&fixture.launcher, &fixture.roots, &second).expect_err("名字不同应冲突");
    assert_eq!(code(&error), "adopt_import_id_conflict");
    assert_eq!(before, tree(&fixture.base.join("data")), "冲突时不许写盘");
}

/// 同一个 id 在档案里绑定了**另一个版本** ⇒ 冲突（不是静默覆盖）。
#[test]
fn an_existing_id_bound_to_another_version_is_an_id_conflict() {
    let fixture = Fixture::new("conflict-version");
    let id = external_instance_id(&roots::key_of(fixture.external.root()), "1.20.4");
    let mut profiles = ProfileList::default();
    profiles.upsert(InstanceProfile {
        id: ProfileId::new(&id),
        name: "legacy".to_owned(),
        version_id: "9.9.9".to_owned(),
        ..InstanceProfile::default()
    });
    crate::game::install::instance::write_profiles(&fixture.launcher, &profiles).expect("写档案");

    let error = import(
        &fixture.launcher,
        &fixture.roots,
        &fixture.request("1.20.4"),
    )
    .expect_err("版本不同应冲突");
    assert_eq!(code(&error), "adopt_import_id_conflict");
    let profiles =
        crate::game::install::instance::read_profiles(&fixture.launcher).expect("读档案");
    assert_eq!(profiles.len(), 1, "没有长出第二条");
}

/// 根不在发现表里 ⇒ `adopt_import_root_not_discovered`，零写入。
#[test]
fn an_undiscovered_root_is_refused() {
    let fixture = Fixture::new("undiscovered");
    let configured_only = vec![GameRoot::new(
        fixture.configured.root(),
        roots::RootSource::Configured,
    )];
    let before = tree(&fixture.base.join("data"));

    let error = import(
        &fixture.launcher,
        &configured_only,
        &fixture.request("1.20.4"),
    )
    .expect_err("根不在表里应被拒");
    assert_eq!(code(&error), "adopt_import_root_not_discovered");
    assert_eq!(before, tree(&fixture.base.join("data")));
}

/// 两个根里的同名版本：两个不同的 `ext-` id、两条档案，缺省名不撞。
#[test]
fn two_roots_with_the_same_version_coexist() {
    let fixture = Fixture::new("two-roots");
    let configured_request = ImportRequest::new(fixture.configured.clone(), "1.20.4");
    let a = import(&fixture.launcher, &fixture.roots, &configured_request).expect("配置根导入");
    let b = import(
        &fixture.launcher,
        &fixture.roots,
        &fixture.request("1.20.4"),
    )
    .expect("外部根导入");

    assert_ne!(a.instance_id, b.instance_id, "id 必须含根");
    assert_ne!(a.name, b.name, "同名版本要能分辨");
    let profiles =
        crate::game::install::instance::read_profiles(&fixture.launcher).expect("读档案");
    assert_eq!(profiles.len(), 2);
}

/// `dry_run`：计划有、档案无、数据根零写入。
#[test]
fn dry_run_plans_without_writing() {
    let fixture = Fixture::new("dry-run");
    let before = tree(&fixture.base.join("data"));
    let mut request = fixture.request("1.20.4");
    request.dry_run = true;

    let outcome = import(&fixture.launcher, &fixture.roots, &request).expect("预检应成功");
    assert!(outcome.dry_run);
    assert!(!outcome.created);
    assert!(outcome.plan.is_some());
    assert!(outcome.config_path.is_none());
    assert_eq!(before, tree(&fixture.base.join("data")));
    assert!(!fixture.launcher.profiles_config().exists());
}
