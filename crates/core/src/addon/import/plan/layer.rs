//! 覆盖目录的**叠层顺序**与**同路径遮蔽**：导入计划里"逐文件"那一半的判据（纯计算，无 IO）。
//!
//! 拆成单独一个文件有两个原因：①`plan.rs` 要守 400 行；②这一层的两条规则（先按侧排、
//! 再按路径结算胜负）是导入器里唯一"我们自己定的确定性规则"，值得放在一处被单独读完。

use std::collections::HashMap;

use super::super::error::ImportError;
use super::super::report::{keys, FileSource, ImportIssue};
use super::paths::{suffix_note, suffix_variant};
use super::PlanOverride;
use crate::addon::pack::{PackError, PackManifest, PackOverrides, PackSide};

/// 「这条覆盖条目被同一份包里的另一条声明遮蔽」。
///
/// 为什么不是新的 `FileAction` 变体：`FileAction` / `ConflictReason` / `ConflictChoice` 三个
/// 枚举被 `crates/presenter/src/host/addon/pack/convert.rs` **穷尽 match**（那个 crate 不在
/// `addon` 的作用域里）。所以"遮蔽"这件事走 [`ImportIssue`] 的 note 通道，与
/// `server-overrides/ 被跳过` 完全同一条通道。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shadowed {
    /// 胜出那条的来源侧。
    pub winner: FileSource,
    /// 胜出那条的包内目录名（人读用，例如 `client-overrides`）。
    pub winner_dir: String,
    /// 两条声明的字节是否完全相同（`true` = 遮蔽不丢内容，只是重复了一份）。
    pub same_bytes: bool,
}

/// 覆盖目录按侧排序：`Both`（`overrides/`）先、`Client`（`client-overrides/`）后 = 后者胜。
pub(super) fn ordered(manifest: &PackManifest) -> Vec<&PackOverrides> {
    let mut groups: Vec<&PackOverrides> = manifest.overrides.iter().collect();
    groups.sort_by_key(|group| match group.side {
        PackSide::Both => 0_u8,
        PackSide::Client => 1,
        PackSide::Server => 2,
    });
    groups
}

/// 同一实例路径被本包多份声明命中时：**叠层顺序里最后一条胜**，其余标记为遮蔽并逐条注记。
///
/// # 这是"逐文件"而不是"整包一个策略"的那一步
///
/// research/18 §3.3 的 A 级结论：mrpack 的 `overrides/` 与 `client-overrides/` 之间，
/// **规范层面只有极少数固定路径有优先级**，其余按 zip 条目顺序落盘；HMCL 连顺序都相反。
/// 上一版导入器对此的处理是"按侧排序后逐条写"——结果是对的，但**报告是错的**：同一路径
/// 会出现两条 `Installed`，其中前一条的哈希根本没落地，也没人说得清谁遮蔽了谁。
///
/// 现在把这层算清楚，逐条给出两个事实：
///
/// 1. **赢了的是哪一侧**（叠层顺序 = [`ordered`] 的 `Both → Client`，同组内按路径排序，
///    所以与 zip 条目顺序无关——那是我们自己定死的确定性规则，不是规范）；
/// 2. **两份内容是否逐字节相同**（相同 = 重复声明，遮蔽不丢内容；不同 = 真的换了一份）。
///
/// 判据只看模型里的 `sha1`：M110 扫包时是**现算**的真实内容哈希；手工构造的模型可能撒谎，
/// 但那最多让 `same_bytes` 这句注记不准，**谁落地不受影响**（胜者永远按叠层顺序定）。
pub(super) fn resolve(overrides: &mut [PlanOverride], notes: &mut Vec<ImportIssue>) {
    let mut last: HashMap<String, usize> = HashMap::new();
    for (index, entry) in overrides.iter().enumerate() {
        last.insert(entry.path.clone(), index);
    }
    for index in 0..overrides.len() {
        let path = overrides[index].path.clone();
        let Some(&winner_index) = last.get(&path) else {
            continue;
        };
        if winner_index == index {
            continue;
        }
        let winner_dir = overrides[winner_index].dir.clone();
        let loser_dir = overrides[index].dir.clone();
        let same_bytes = overrides[winner_index].sha1 == overrides[index].sha1;
        let conclusion = if same_bytes {
            "两份内容逐字节相同，只落地一次"
        } else {
            "两份内容不同，以这一条为准"
        };
        notes.push(
            ImportIssue::note(
                keys::NOTE_OVERRIDE_SHADOWED,
                format!(
                    "{loser_dir}/{path} 与 {winner_dir}/{path} 声明同一实例路径：叠层顺序 \
                     overrides/ 在前、client-overrides/ 在后（Modrinth 官方客户端语义），\
                     {conclusion}"
                ),
            )
            .with_path(path),
        );
        overrides[index].shadowed = Some(Shadowed {
            winner: overrides[winner_index].source,
            winner_dir,
            same_bytes,
        });
    }
}

/// 预检：**仅大小写不同**的两条覆盖路径 → **整份计划拒收**（ADDON-01 的第二道）。
///
/// 第一道在包读取（`archive/open.rs` 的 `reject_case_only_duplicates`：整包拒收）。这里守的是
/// 「模型不是从我们自己的读者来的」输入（CF / MultiMC 转换器、手造清单）：`mods/A.jar` 与
/// `mods/a.jar` 在计划里是两条不同 key，落盘时 NTFS 上却是同一个文件——后写的覆盖先写的，
/// 报告仍说两份都装上了。
///
/// **为什么这一层也硬拒而不是告警**（复审 P2-2 改正了上一版的错误理由）：计划是纯计算，
/// 管线在 `Staging::begin` 与 `phase::extract_overrides` **之前**就建好计划（建计划在
/// `probe_and_plan` 里）；计划失败时目标目录还是零字节，不存在「包已经解了一半」的情形。
/// 只发告警则会照旧落盘，等于把「一律拒绝」降级成「事后告知」。错误用 `pack_metadata`
/// 稳定码（与包读取那道同一事实、同一个码），报文点名两个变体。
fn reject_case_only_collisions(overrides: &[PlanOverride]) -> Result<(), ImportError> {
    let mut folded: HashMap<String, &str> = HashMap::with_capacity(overrides.len());
    for entry in overrides {
        // 同一条路径跨层出现两次是**合法的遮蔽**（`resolve` 结算谁赢），不是碰撞；
        // 只有折叠后相同、原文不同的两条才是这里要拒的形状。
        if let Some(previous) = folded.insert(entry.path.to_lowercase(), entry.path.as_str()) {
            if previous != entry.path.as_str() {
                return Err(ImportError::from(PackError::metadata(format!(
                    "包内含仅大小写不同的重名条目：{previous} 与 {}（Windows/macOS 默认文件系统\
                     不分大小写，落地时会互相覆盖；Linux 上本是两个文件，这里也一律拒绝）",
                    entry.path
                ))));
            }
        }
    }
    Ok(())
}

/// 清单 → **逐条覆盖条目**（导入计划里"逐文件"那一半的唯一实现）。
///
/// 从 `plan.rs` 搬来（M337 r1 / 复审 P2-2）：这段是纯计算（只吃 [`PackManifest`] 与 `notes`），
/// 以前长在 `ImportPlan::build` 里——而 `build` 吃一个真 `PackArchive`，于是「真包叠层」那条用例
/// 够不到它，只能自己抄一份同样的循环（复制品与产品分叉时用例照样绿）。搬出来之后 `build` 只调
/// 这一处，用例也调同一处。**规则一个字没改**，只是从函数体挪到了函数。
///
/// 返回 `(条目, 被跳过的 server-overrides 文件数)`：要不要把「跳过 N 个」落成一条注记由调用方定
/// （`plan.rs` 落 `NOTE_SERVER_OVERRIDES_SKIPPED`）。
///
/// # Errors
///
/// 仅大小写不同的重名条目 ⇒ [`ImportError`]（`pack_metadata`），整包拒收；判据见
/// [`reject_case_only_collisions`]。
pub(super) fn plan_overrides(
    manifest: &PackManifest,
    notes: &mut Vec<ImportIssue>,
) -> Result<(Vec<PlanOverride>, usize), ImportError> {
    let mut overrides: Vec<PlanOverride> = Vec::new();
    let mut skipped_server_files = 0_usize;
    for group in ordered(manifest) {
        if group.side == PackSide::Server {
            // Modrinth 官方客户端安装器就不解压 server-overrides/（A 级来源：
            // install_mrpack.rs 的 strip_prefix 链只有 overrides/ 与 client-overrides/）。
            skipped_server_files += group.files.len();
            continue;
        }
        for file in &group.files {
            let variant = suffix_variant(&file.path);
            overrides.push(PlanOverride {
                dir: group.dir.clone(),
                path: file.path.clone(),
                source: FileSource::from_side(group.side),
                sha1: file.sha1.clone(),
                size: file.size,
                disabled: variant.is_disabled(),
                note: suffix_note(variant, &file.path),
                shadowed: None,
            });
        }
    }
    reject_case_only_collisions(&overrides)?;
    resolve(&mut overrides, notes);
    Ok((overrides, skipped_server_files))
}

#[cfg(test)]
mod real_pack;

#[cfg(test)]
mod tests;
