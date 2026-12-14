//! 命令的取锁策略（M662）：哪条命令算「会写数据根」、dispatcher 什么时候取锁。
//!
//! 从 `model.rs` 拆出来守 400 行硬线（`model.rs` 是纯数据，这里是策略 + 用例）。
//! 分类是**单点**：`commands::run` 只问 [`Command::locks_before_dispatch`] 一次，别在别处再判断。

use super::model::Command;

impl Command {
    /// 这条命令**会不会写数据根**——决定要不要取独占锁（M662）。
    ///
    /// 判据刻意偏保守：错判成「只读」的代价是两个实例静默互相覆盖（M661 存在的理由），
    /// 错判成「写」的代价只是多拿一次锁（另一个实例开着时这条命令会被结构化拒绝）。
    /// 所以只有**明确只读**的命令返回 `false`：
    ///
    /// - 纯读取：`instances list/scan`、`instances launch-args`（没带任何写参数时）、`sessions`、
    ///   `logs`、`diag`、`config get`、`java list/vendors`、`accounts list`、`agent config`、
    ///   `mods list`、`saves list`、`update check` 与元命令。其中 `update check` / `java vendors`
    ///   会用下载引擎的只读变体（`RegionCache::ReadOnly`，不落 `cache/region.json`）——它们是
    ///   「不写可变状态」，不是「一个字节都不碰」；
    /// - `agent serve --readonly` 是显式只读（M616），不取锁；它**仍会写 append-only 审计**，但
    ///   审计按进程命名空间化（`audit-readonly-<pid>-<date>.jsonl`，见 `agent::audit`），
    ///   多个只读实例各写各的 inode，不构成覆盖。锁保护的是可变状态，审计是登记例外。
    ///   没写 `--readonly` 时按写者处理（设置里的只读档也照样落审计）。
    ///
    /// `--dry-run` 变体里只有 `instances adopt --dry-run` 与 `instances import --dry-run` 是明确
    /// 只读（"只检查、不写任何文件"，由 `crates/cli/tests/adopt_test.rs::dry_run_writes_nothing`
    /// 与 `crates/cli/tests/import_test.rs` 守着）；`install` / `launch` / `java install` 的
    /// dry-run 仍算写者——它们照样解析版本清单、登记进 `launcher.log`。
    #[must_use]
    pub fn writes_data_root(&self) -> bool {
        match self {
            Self::Welcome
            | Self::Version
            | Self::Help(_)
            | Self::InstancesList
            | Self::InstancesScan
            | Self::SessionsList { .. }
            | Self::Logs(_)
            | Self::Diag(_)
            | Self::ConfigGet(_)
            | Self::JavaList
            | Self::JavaVendors
            | Self::AccountsList
            | Self::AgentConfig { .. }
            | Self::ModsList(_)
            | Self::SavesList(_)
            | Self::UpdateCheck(_) => false,
            Self::InstancesAdopt(args) => !args.dry_run,
            Self::InstancesImport(args) => !args.dry_run,
            Self::InstancesLaunchArgs(args) => !args.is_read_only(),
            Self::AgentServe(args) => !args.readonly,
            _ => true,
        }
    }

    /// `commands::run` 是否要在**命令执行前**取数据根锁。默认等同 [`Self::writes_data_root`]。
    ///
    /// 唯一例外是 `instances adopt` 与 `instances import`：它们有一段**零写盘校验**
    /// （`adopt::plan` / `adopt::import(&request{dry_run:true})`），被拒绝的请求连
    /// `<launcher_home>/.lock` 这个锚点都不该建（`adopt_test::not_adoptable_version_exits_one…`
    /// 守着「失败之后路径集合不变」）。所以它们的锁在命令体内、校验通过之后取。
    /// `import` 的第二次幂等调用因此在**校验那一拍**就返回，一个字节都不写（含锁锚点）。
    #[must_use]
    pub fn locks_before_dispatch(&self) -> bool {
        self.writes_data_root()
            && !matches!(self, Self::InstancesAdopt(_) | Self::InstancesImport(_))
    }
}

#[cfg(test)]
mod tests {
    //! M662：取锁判据的单点回归。行为面证据在 `runner/lock_tests.rs`（真子进程持锁），
    //! 这里钉的是「哪些命令算写者」这条策略本身。

    use super::*;
    use crate::cli::model::{
        AccountsAddArgs, AccountsAddKind, AgentAskArgs, AgentServeArgs, ConfigGetArgs,
        ConfigSetArgs, InstallArgs, InstanceLaunchArgs, LocalListArgs, ModsToggleArgs,
        ScreenshotsOpenArgs, UpdateApplyArgs, UpdateCheckArgs,
    };

    #[test]
    fn only_commands_that_write_the_data_root_take_the_lock() {
        // 纯读取。
        for command in [
            Command::Welcome,
            Command::Version,
            Command::Help(None),
            Command::InstancesList,
            Command::InstancesScan,
            Command::SessionsList { limit: 10 },
            Command::ConfigGet(ConfigGetArgs {
                key: None,
                show_secret: false,
            }),
            Command::JavaList,
            Command::JavaVendors,
            Command::AccountsList,
            Command::AgentConfig { port: None },
            Command::ModsList(LocalListArgs {
                instance: "x".to_string(),
            }),
            Command::SavesList(LocalListArgs {
                instance: "x".to_string(),
            }),
            Command::UpdateCheck(UpdateCheckArgs::default()),
        ] {
            assert!(!command.writes_data_root(), "{command:?} 是只读命令");
        }

        // 写者（含 `--dry-run`：它们仍会解析清单 / 写启动日志）。
        for command in [
            Command::ConfigSet(ConfigSetArgs {
                key: "ui.language".to_string(),
                value: "en_us".to_string(),
            }),
            Command::Install(InstallArgs {
                version: "1.20.1".to_string(),
                loader: None,
                loader_version: None,
                name: None,
                dry_run: true,
                progress: false,
                json_progress: false,
            }),
            Command::AccountsAdd(AccountsAddArgs {
                kind: AccountsAddKind::Offline,
                name: Some("Steve".to_string()),
            }),
            Command::AccountsRemove {
                name: "x".to_string(),
            },
            Command::UpdateApply(UpdateApplyArgs::default()),
            Command::AgentAsk(AgentAskArgs {
                prompt: "hi".to_string(),
                allow_write: false,
            }),
            // M695：启停会改名、打开截图目录会补建目录，都按写者处理（保守：多拿一次锁）。
            Command::ModsToggle(ModsToggleArgs {
                instance: "x".to_string(),
                file: "sodium.jar".to_string(),
                enabled: false,
                dry_run: true,
            }),
            Command::ScreenshotsOpen(ScreenshotsOpenArgs {
                instance: "x".to_string(),
            }),
        ] {
            assert!(command.writes_data_root(), "{command:?} 会写数据根");
        }
    }

    #[test]
    fn launch_args_and_agent_serve_depend_on_their_flags() {
        let read = InstanceLaunchArgs {
            instance: "x".to_string(),
            ..InstanceLaunchArgs::default()
        };
        assert!(!Command::InstancesLaunchArgs(read.clone()).writes_data_root());
        let write = InstanceLaunchArgs {
            jvm_args: Some("-Xmx2G".to_string()),
            ..read
        };
        assert!(Command::InstancesLaunchArgs(write).writes_data_root());

        assert!(!Command::AgentServe(AgentServeArgs {
            readonly: true,
            ..AgentServeArgs::default()
        })
        .writes_data_root());
        assert!(Command::AgentServe(AgentServeArgs::default()).writes_data_root());
    }

    /// `instances adopt --dry-run` 是**明确只读**：它连 `.ULL` 空目录都不许建
    /// （`adopt_test::dry_run_writes_nothing`），自然也不该取锁（锁会建 `.ULL/.lock`）。
    #[test]
    fn adopt_dry_run_does_not_take_the_lock() {
        use unlucky_core::game::AdoptTarget;

        let args = |dry_run| {
            Command::InstancesAdopt(crate::cli::model::InstancesAdoptArgs {
                version_id: "1.20.1".to_string(),
                name: None,
                target: AdoptTarget::InstanceDir,
                dry_run,
            })
        };
        assert!(!args(true).writes_data_root());
        assert!(args(false).writes_data_root());
        // 非 dry-run 也要写，但锁由命令在校验通过后自己取（被拒绝时不留锚点）。
        assert!(!args(true).locks_before_dispatch());
        assert!(!args(false).locks_before_dispatch());
        // 其余写者仍是 dispatcher 取锁。
        assert!(Command::ConfigSet(ConfigSetArgs {
            key: "ui.language".to_string(),
            value: "en_us".to_string(),
        })
        .locks_before_dispatch());
    }

    /// `instances import` 与 `adopt` 同一条锁策略：`--dry-run` 只读；非 dry-run 的锁在命令体内
    /// （零写盘校验通过之后）。这条让「重复导入第二次零写入」成立——校验那一拍就返回，
    /// 连 `<.ULL>/.lock` 锚点都不建。
    #[test]
    fn import_follows_the_same_lock_policy_as_adopt() {
        use std::path::PathBuf;

        use unlucky_core::game::AdoptTarget;

        let args = |dry_run| {
            Command::InstancesImport(crate::cli::model::InstancesImportArgs {
                path: PathBuf::from("/d/hmcl/.minecraft"),
                version_id: Some("1.20.4".to_string()),
                name: None,
                target: AdoptTarget::InstanceDir,
                dry_run,
            })
        };
        assert!(!args(true).writes_data_root());
        assert!(args(false).writes_data_root());
        assert!(!args(true).locks_before_dispatch());
        assert!(!args(false).locks_before_dispatch());
    }
}
