//! `store.rs` 的「写不进去」用例（M484 / M486）。从 `store.rs` 拆出：那边贴着 400 行硬线，
//! 而 M640 要给保存路径补备份逻辑。

use super::*;
use crate::setting::keys::launcher_schema;

/// **M484：「写不进去」必须是 `setting.error.io`，不是 `setting.error.platform`。**
///
/// `write_document` 以前用 `?` 把 `write_atomic` 的 `PlatformError::Io` 透成 `SettingError::Platform`，
/// 于是设置页**最常见**的失败在英文界面上是 `Platform layer failure: IO 失败 @ …`——包装句英文、
/// 原因那一半中文。变异：把 `.map_err(platform_error)?` 换回 `?` ⇒ 本条红（实测）。
///
/// M486：`Io` 的码按 `kind` 分化，而两平台在这两条用例里给出的 `kind` 本来就不同（Windows 实测
/// `PermissionDenied(5)`、Unix 落 `IsADirectory`）⇒ 这里只断「属 `Io` 一族」；**「kind → 精确的码」
/// 由 `error/tests.rs` 的 `every_io_kind_paints_the_code_it_claims` 逐档钉死**（无平台因素）。
///
/// ## 为什么用「占位目录」而不是「只读文件/只读目录」造这个失败
///
/// 原子写是「同目录 tmp → 写入 → fsync → rename」。用**权限**造失败时，两套平台挡在**不同**那一步，
/// `{path}` 也就不同：Windows 只能给文件加只读属性（`rename` 覆盖不了只读目标 ⇒ `{path}` 是设置
/// 文件），Unix 只能收目录写位（`File::create(tmp)` 就失败 ⇒ `{path}` 是 `.launcher.json.tmp<pid>-<n>`）。
/// 更麻烦的是 **root 绕过权限检查**：在 WSL 里以 root 实测，那样造出来的「写不进去」**写入成功了**。
///
/// 占位目录让两边都失败在 `rename`（目标是个目录，覆盖不了）⇒ 判据统一、root 下也成立，而且
/// `{path}` 就是用户在英文界面上看到的那个文件。**Windows 的现实权限路径另有专测**（只读属性）。
#[test]
fn a_denied_write_is_an_io_error_and_keeps_the_file_path() {
    let dir = temp_dir("denied-write");
    let path = dir.join("launcher.json");
    let mut store = SettingStore::load(&path, launcher_schema());
    store
        .set("ui.language", "en_us".into())
        .expect("路径还不存在 ⇒ 可写档，改得动内存");
    // 把目标路径占成一个**目录**：`rename(tmp → 它)` 一定失败。
    std::fs::create_dir(&path).expect("占位目录");
    let error = store.save().expect_err("写不进去必须报错");

    assert!(SettingError::is_io_code(error.code()), "{error}");
    // 两条用例造出来的失败在两个平台上都落在**认得**的 kind 上（Windows `PermissionDenied` /
    // Unix `IsADirectory`）⇒ `args` 恰好一个 `{path}`。**别用 `for` 遍历 `args[1..]`**：那里是
    // 空切片，三条断言会一次都不执行（M486 复审 P2-1 的空转假绿）。兜底码的 `{reason}` 由
    // `error/tests.rs` ⑥⑧ 守。
    assert_eq!(
        error.args(),
        vec![("path", path.display().to_string())],
        "认得的 kind 只带 {{path}}；多出 {{reason}} 说明这条失败其实走了兜底码"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// Windows 上那条**现实**的失败（文件只读属性）单独测：仍属 `Io` 一族，`{path}` 仍是设置文件。
///
/// 为什么只在 Windows：Unix 上文件的只读位挡不住 `rename`（原子写写的是同目录 tmp），挡得住的是
/// 目录权限，而 root 又绕过权限检查 ⇒ 那条在 Unix 上没法做成一条稳定的判据（实测见上一条的文档）。
#[cfg(windows)]
#[test]
fn a_read_only_file_is_denied_too_and_still_names_the_settings_file() {
    let dir = temp_dir("read-only");
    let path = dir.join("launcher.json");
    std::fs::write(&path, r#"{"ui":{"language":"zh_cn"}}"#).expect("写配置");
    set_read_only(&path, true);
    let mut store = SettingStore::load(&path, launcher_schema());
    store
        .set("ui.language", "en_us".into())
        .expect("读得进来就改得动内存");
    let error = store.save().expect_err("只读文件必须写不进去");
    assert!(SettingError::is_io_code(error.code()), "{error}");
    assert_eq!(error.args()[0].1, path.display().to_string());
    set_read_only(&path, false);
    std::fs::remove_dir_all(&dir).ok();
}

/// M640：`save_forced` 承诺「覆盖只读文件」。旧实现靠 `rename` 把源文件移走（Windows 允许移动
/// 只读文件），M640 起备份是**拷贝**、源文件留在原地 ⇒ 原子写的 `rename(tmp → 只读目标)` 会被
/// AccessDenied 挡住。这条钉住「强写先摘只读位」。
///
/// 变异：删掉 `save_forced` 里的 `clear_read_only(&self.path)` ⇒ 本用例在 Windows 上红
/// （`save_forced` 报 `Io`）。
#[cfg(windows)]
#[test]
fn a_forced_write_clears_the_read_only_attribute() {
    let dir = temp_dir("forced-read-only");
    let path = dir.join("launcher.json");
    std::fs::write(&path, r#"{"ui":{"language":"zh_cn"}}"#).expect("写配置");
    set_read_only(&path, true);
    let mut store = SettingStore::load(&path, launcher_schema());
    store
        .set("ui.language", "en_us".into())
        .expect("读得进来就改得动内存");

    store
        .save_forced()
        .expect("用户确认过的强写必须能覆盖只读文件");
    assert!(
        !std::fs::metadata(&path)
            .expect("元数据")
            .permissions()
            .readonly(),
        "覆盖后只读位要摘掉（否则下一次保存又是同一个错）"
    );
    let saved = std::fs::read_to_string(&path).expect("读回");
    assert!(saved.contains("en_us"), "强写没落盘: {saved}");
    std::fs::remove_dir_all(&dir).ok();
}

/// 文件只读属性的开关。还回来是必须的：Windows 删不掉只读文件。
#[cfg(windows)]
fn set_read_only(path: &Path, read_only: bool) {
    let mut permissions = std::fs::metadata(path).expect("元数据").permissions();
    permissions.set_readonly(read_only);
    std::fs::set_permissions(path, permissions).expect("改只读属性");
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ull-store-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).expect("建临时目录");
    dir
}
