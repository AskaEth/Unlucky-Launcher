//! M709 复审 P2：写路径清洗后为空时使用缺参码（从 `tests/write.rs` 拆出守 400 行）。

use std::path::PathBuf;

use unlucky_core::game::saves::{SavesWriteError, SavesWriteKind};

use super::super::super::write::write_failure;
use super::super::ID;
use crate::dto::{SavesFailureOp, SAVES_WRITE_PATH_MISSING_CODE};

/// 清洗后路径为空 ⇒ 缺参码；`args()` 不再输出 `path`，模板不含 `{path}`。
#[test]
fn empty_write_path_uses_the_missing_path_code() {
    let error = SavesWriteError {
        path: PathBuf::new(),
        kind: SavesWriteKind::Boundary,
        detail: "boundary".to_string(),
        prose: "落点目录需要绝对路径".to_string(),
    };
    let failure = write_failure(ID, SavesFailureOp::Backup, "Taken", &error);
    let reason = failure.reason.as_deref().expect("失败必须有 reason");
    assert_eq!(reason.code.as_deref(), Some(SAVES_WRITE_PATH_MISSING_CODE));
    assert!(
        reason.args.iter().all(|(name, _)| name != "path"),
        "缺参码不该再输出 path：{:?}",
        reason.args
    );
}
