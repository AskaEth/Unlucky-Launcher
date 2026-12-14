//! `HostTask` → `CoreEvent` 的翻译（从 `host/mod.rs` 拆出，守 400 行硬限）。
//!
//! 父模块的私有字段对子模块可见，所以这里直接读写 `self.tx` / `self.launches` 等。

use crate::dto::{
    AppEvent, CoreEvent, InstanceRuntime, InstanceSummary, LaunchFailureCause, LogOutcome,
    PackEvent, Reason,
};
use crate::toast::ToastKind;

use super::{addon, mods, CoreHost, HostTask, LiveLaunch};

impl CoreHost {
    /// 后台消息 → 事件。
    pub(super) fn handle(&mut self, task: HostTask) {
        match task {
            HostTask::Versions(Ok(versions)) => self.send(CoreEvent::VersionListChanged(versions)),
            // M686：失败是结构化 `Reason`（稳定码 + ASCII 参数）。出口与安装失败同一条
            // （`toast_keyed_reason`），不再在这里拼 `args`——更不会把 core 的中文塞进 `{reason}`。
            HostTask::Versions(Err(reason)) => {
                self.toast_failure_reason(ToastKind::Warn, &reason);
            }
            // M302：实例扫描回程。**代次不符一律丢**（那是纵深防御，正常路径见 `settle_scan`）。
            HostTask::Instances {
                epoch,
                instances,
                elapsed_ms,
            } => {
                self.apply_instances(epoch, instances, elapsed_ms);
                // M505：这一趟的回执 —— 清在飞标记；期间被合并掉的请求**只补一趟**。
                // 放在 `apply_instances` 之后（不是里面）：采纳与丢弃两条路都得走回执。
                self.settle_scan(epoch);
                // 带代次：被放弃那一轮（用户点了「重新扫描」）的迟到结果不许清掉新那趟的闸门。
            }
            HostTask::LoaderVersions {
                kind,
                mc_version,
                result,
            } => {
                // 失败既要落进快照（页面禁用确认 + 显示具名原因），也要一条 Toast：
                // 用户可能正盯着上面的版本列表，下拉那一行的红字容易被忽略。
                //
                // M686：Toast 走结构化原因（同一出口 `toast_keyed_reason`）；页面快照仍是
                // `Result<_, String>`（`state.rs` 的既有形状），所以这里把 `Reason` 收敛回
                // `prose`——页面那一句是 P9 的债，本单不动它的类型。
                if let Err(reason) = &result {
                    self.toast_failure_reason(ToastKind::Warn, reason);
                }
                let page = match result {
                    Ok(items) => Ok(items),
                    Err(reason) => Err(reason.prose),
                };
                self.send(CoreEvent::LoaderVersions {
                    kind,
                    mc_version,
                    result: page,
                });
            }
            // M587：历史会话的后台读取回程（代次在 `apply_log_load` 里判）。
            HostTask::LogSession(load) => self.apply_log_load(*load),
            // M605：崩溃会话的只诊断回程。没有结论时补占位报告（`DiagnosisReady` 不是 Option，
            // 空 rule 的占位是既有契约，见 `host::no_conclusion`）。
            HostTask::Diagnosis { session, report } => self.send(CoreEvent::DiagnosisReady(
                report.map_or_else(|| super::no_conclusion(&session), |report| *report),
            )),
            // M109：内容库检索。`Err` 不弹 toast——页面自己有失败态（四态之一），
            // toast 只做「顺手提一句」会把可重试的错误变成一次性噪音。
            HostTask::Content(result) => match *result {
                Ok(results) => self.send(CoreEvent::ContentResults(Box::new(results))),
                Err(failure) => self.send(CoreEvent::ContentFailed(Box::new(failure))),
            },
            // M162：详情/版本列表（与检索同一套失败分类）
            HostTask::ContentDetail { project, result } => {
                self.send(CoreEvent::ContentDetail { project, result });
            }
            // M113: import/export —— 导入/导出事件带代次，取消后回来的旧事件一律丢掉
            HostTask::Pack { event, epoch } => {
                // pack 用**自己**的代次（复审 r1 P2-7）：共用安装的计数器会让
                // 「关一次导入面板」把下载页正在跑的安装静默丢掉。
                if epoch != addon::pack_epoch(&self.env) {
                    // 唯一例外（M195 r3）：**刚被取消的那一次**交上来的终态报告。取消会把代次
                    // +1，若连报告一起丢，界面就永远学不到"取消太晚、其实已经装完/回滚没做完"
                    // 这个真相——只剩一句无条件的"已停手并回滚"。
                    // 只放行 `Report`、且同一代次只放行一条；进度事件照旧按代次丢。
                    if !(matches!(&*event, PackEvent::Report(_))
                        && addon::take_terminal_epoch(&self.env, epoch))
                    {
                        return;
                    }
                }
                // 导入成功可能登记了新实例：与 `InstallDone` 同一条刷新（复审 r1 P2-1），
                // 否则新实例要等下一次无关的 `RefreshAll` 才出现在实例页与目标 chips 里。
                if matches!(*event, PackEvent::Report(_)) {
                    self.refresh_instances();
                }
                self.send(CoreEvent::Pack(event));
            }
            // M105 的形状（代次丢包）为准：旧任务（已取消 / 被下一轮顶掉）的进度一律丢掉。
            // 这是「点了取消没反应」的根因：取消时 `InstallProgress(None)` 刚把面板收回，
            // 旧任务的下一条「下载中」事件立刻又把它点亮。
            HostTask::Adopt { event, epoch } => self.handle_adopt(*event, epoch),
            HostTask::Install { progress, epoch } => {
                if epoch != self.install_epoch {
                    return;
                }
                self.install = Some(*progress.clone());
                self.send(CoreEvent::InstallProgress(Some(*progress)));
            }
            HostTask::InstallDone {
                progress,
                result,
                epoch,
            } => {
                // 收尾同样看代次：取消之后那次「已取消」的收尾不该再动面板（面板早就回弹了），
                // 也不该清掉**新一轮**安装的取消句柄。
                if epoch != self.install_epoch {
                    return;
                }
                self.install_cancel = None;
                self.install = Some(*progress.clone());
                self.send(CoreEvent::InstallProgress(Some(*progress)));
                match result {
                    Ok(_) => {
                        self.refresh_instances();
                        self.publish_log_sessions();
                    }
                    // M683：只弹**主句**（稳定码 + args，界面按语言现求）；完整多行段随
                    // `progress.message_reasons` 进面板。没有码的老路径（取消 / 透传）才回退
                    // `detail` 原文并留一行 diag——不允许同一句一处键化、一处拼 prose。
                    Err(failure) => {
                        let reason: Option<Reason> =
                            failure.reason.as_deref().cloned().or_else(|| {
                            if failure.detail.is_empty() {
                                return None;
                            }
                            eprintln!(
                                "[content] install failure has no reason; falling back to detail: {}",
                                failure.detail
                            );
                            Some(Reason::prose(failure.detail.clone()))
                        });
                        if let Some(reason) = reason {
                            self.toast_keyed_reason(ToastKind::Error, &reason);
                        }
                    }
                }
            }
            // M722：版本安装成功登记后的**新实例 id**（取消 / 失败不经过这里）。
            HostTask::InstanceInstalled { id } => {
                self.send(CoreEvent::InstanceInstalled(id));
            }
            HostTask::Accounts(accounts) => {
                self.accounts = accounts.clone();
                self.send(CoreEvent::AccountsChanged(accounts));
                // M505：**变更之后**的刷新。账户列表换了，快照必须按换完之后的状态重建——所以
                // 这里走 `refresh_instances()`（在飞那趟若读在变更之前，完成时会补一趟），
                // 不能走纯刷新那条（那会把这一趟合并掉、磁贴停在旧状态）。
                self.refresh_instances();
            }
            HostTask::Login(view) => self.send(CoreEvent::DeviceLoginChanged(*view)),
            HostTask::Authlib(view) => self.send(CoreEvent::AuthlibLoginChanged(*view)),
            HostTask::Avatar { id, skin } => {
                // 抓到/没抓到都记下来（`None` = 试过了，不再重试），再把列表盖好发出去
                self.skins.insert(id, skin);
                self.attach_skins();
                self.send(CoreEvent::AccountsChanged(self.accounts.clone()));
            }
            HostTask::Java(page) => self.send(CoreEvent::JavaChanged(*page)),
            HostTask::LaunchStarted {
                id,
                session_id,
                pid,
            } => {
                self.pending.remove(&id);
                self.failed.remove(&id);
                self.launches.retain(|live| live.instance != id);
                self.launches.push(LiveLaunch {
                    instance: id.clone(),
                    session: session_id.clone(),
                    pid,
                });
                // M672：启动即建游标（逐会话游标，不再「只在没有尾随目标时 attach」）。
                // attach 幂等：同一场重复开始不会把 offset 倒回去。
                self.attach_live_tail(&session_id);
                self.send(CoreEvent::InstanceRuntimeChanged {
                    id,
                    runtime: InstanceRuntime::Running { pid },
                });
                // M672：运行中的会话也进选择器（`running=true`）。这里只发布列表，**不**挪
                // 页面、也**不**作废在飞的历史读取——看历史时新场不抢页（产品裁决②）。
                self.publish_log_sessions();
            }
            HostTask::Runtime { id, runtime } => {
                self.send(CoreEvent::InstanceRuntimeChanged { id, runtime });
            }
            HostTask::LaunchEnd(finished) => {
                // 收尾可能发生在 LaunchStarted 之前（build_request / spawn 失败只发
                // LaunchEnd）：pending 必须在这里也清掉，否则 in_flight 恒真、该实例
                // 本会话内再也起不来。
                self.pending.remove(&finished.id);
                self.launches.retain(|live| live.instance != finished.id);
                let runtime = if finished.outcome == LogOutcome::Ok {
                    self.failed.remove(&finished.id);
                    InstanceRuntime::Idle
                } else {
                    // 记住失败：随后的 refresh_instances 会重建快照，
                    // 不记的话磁贴的「失败/重试」外观会被 Idle 盖掉。
                    //
                    // 原因**按形状**组装（复审 P1-1）：`failure` 有值 = 进程没起来（阶段失败）；
                    // 没值 = 跑起来了，那就必须看 `outcome`（崩溃 / 疑似静默失败），
                    // 不许再拿「启动游戏进程失败」去顶——那句话在进程明明起来时说不过去。
                    //
                    // M608：再带上 `killed`（与 Toast / 分离窗 / 失败框同一个权威事实）——
                    // 用户自己点的停止不许在磁贴上落成「游戏崩溃」。
                    let cause = LaunchFailureCause::of(
                        finished.outcome,
                        finished.failure.as_ref(),
                        finished.exit_code,
                        finished.killed,
                        finished.terminated_externally,
                    );
                    self.failed.insert(finished.id.clone(), cause.clone());
                    InstanceRuntime::Failed { cause }
                };
                self.send(CoreEvent::InstanceRuntimeChanged {
                    id: finished.id.clone(),
                    runtime,
                });
                self.send(CoreEvent::LaunchFinished((*finished).clone()));
                // M672：先 drain 最后一拍（`running=false`，含最后一行、不重复），再拆游标。
                // M672 r1：交接改由页面发起（app 收尾后发 `OpenLogSession(最近仍在跑场)`），
                // host 不再无条件 `reread` 兄弟场——那会把它的游标推到 EOF，页面又不一定收。
                self.drain_live_tail(&finished.session);
                // A 收尾后这一行的 `running=false`（drain 之后它已不在启动表里），
                // `stopped` / `terminated_externally` 仍由 M671 的落盘语义派生。
                self.publish_log_sessions();
                self.refresh_instances();
            }
            HostTask::Notice(notice) => self.push_notice(*notice),
            // M159：更新回报（检查结论 / 应用结局）→ 快照整体替换
            HostTask::Update(report) => {
                self.update.adopt(*report);
                self.publish_update();
            }
            // M224：本地 Mod 列表 / 启停。列表成功 ⇒ 整份快照替换；失败 ⇒ 具名原因给 app 求文案。
            // 启停**不做乐观回显**：开关跟着这一份快照翻（与启动/停止同一条纪律）。
            HostTask::Mods(report) => {
                let mods::Report {
                    instance,
                    list,
                    toggled,
                } = *report;
                if let Some(toggled) = toggled {
                    // 只留一行日志：开关自己会跟着快照翻，再弹 Toast 是噪音。
                    eprintln!(
                        "[mods] {instance}: {} → {} ({})",
                        toggled.from,
                        toggled.to,
                        if toggled.enabled {
                            "enabled"
                        } else {
                            "disabled"
                        }
                    );
                }
                self.send(CoreEvent::Mods(Box::new(list)));
            }
            // M235：实例存档 / 截图的只读列表。成功 ⇒ 整份快照；失败 ⇒ 具名原因给 app 求文案。
            // 「打开文件夹」也是这条：拉起文件管理器之后再回一份新鲜快照（用户在那边删了世界，
            // 切回来这一拍就跟上）。
            HostTask::Saves(report) => {
                self.send(CoreEvent::Saves(Box::new(report.list)));
            }
            HostTask::Toast(toast) => self.events.push_back(AppEvent::Toast(*toast)),
        }
    }

    /// 把一条结构化失败上屏（M686）。
    ///
    /// 有码：目录按语言现求（与安装失败、启动失败同一条出口 [`CoreHost::toast_keyed_reason`]）。
    /// 无码（老事件 / 还没接线的透传）：`Reason` 的画法退回 `prose`，并留一行 diag——不静默空白，
    /// 也不把中文悄悄塞回参数位。
    fn toast_failure_reason(&mut self, kind: ToastKind, reason: &Reason) {
        if reason.code.is_none() {
            eprintln!(
                "[versions] failure has no stable code; falling back to prose: {}",
                reason.prose
            );
        }
        self.toast_keyed_reason(kind, reason);
    }

    /// 把一份**当代次**的扫盘结果落地：丢旧代次 → 盖运行时态 → 记账 → 发快照。
    ///
    /// ## 运行时态为什么在这里盖（M302）
    ///
    /// `game::instances` 只读盘，每条都是 `Idle`；在跑的实例必须按 host 自己的启动表覆写
    /// `Running{pid}`/`Busy`/`Failed`，否则任意一次刷新（装版本成功、加删账户、另一实例收尾）
    /// 都会把磁贴打回 Idle：停止键与「运行中」条消失，进程还在跑却再也停不下来。
    ///
    /// 盖的时机是**结果回来那一刻**而不是「发请求那一刻」：扫描期间发生的启动/收尾已经落在
    /// host 上了，这一读就是最新的（老实现同步扫，两件事本来就是同一刻）。所以异步化没有改变
    /// 这条结论——`launch_state_tests` 的 Running/Busy/Failed 三条照旧成立。
    ///
    /// ## 代次
    ///
    /// 不符就整份丢掉并计数：那份结果的盘面已经过期，采纳它会让「删掉的实例又回来」。
    /// 丢完就 return，**不发事件**——界面上的旧快照原样留着（清空再重填只是把卡顿换成白屏）。
    ///
    /// **M505 r1 之后这条丢弃路径会正常出现**，成因两种（下面那行日志逐字写着）：
    ///
    /// 1. **被放弃那一轮迟到了**（**正常路径**）：用户点过「扫描超时 · 重新扫描」，或在飞那趟超过
    ///    `SCAN_STALL` 被 `request_scan` 的自愈放掉 ⇒ 新一轮领了新代次，旧那趟回来时就对不上。
    ///    代价是那一份白扫的 CPU，换来的是「挂死的扫描不把会话冻住」——这是设计，不是回归；
    /// 2. **有人绕过了闸门**：在别处又 `spawn_scan` 了一条（那是回归，要查调用点）。
    ///
    /// （M302 时期的第三种成因「冷启动双刷新必然丢 1 份」已被 M505 的合并消掉。）
    fn apply_instances(
        &mut self,
        epoch: u64,
        mut instances: Vec<InstanceSummary>,
        elapsed_ms: u64,
    ) {
        if !self.instances_scan.admit(epoch) {
            // 丢掉的那一份也记一行：真的发生时，光看「采纳」那一行是看不出来的。
            // **耗时也要记**（M505 量的就是「白扫了多少」）：只数「丢了几份」量不出成本，
            // 被丢的那一趟照样把整个盘读了一遍。
            //
            // 两种成因（M505 r1 起这两种都可能）：①**被放弃那一轮迟到了**——用户点过「重新扫描」，
            // 或在飞那趟超过 15 s 被自愈放掉；旧那趟回来时代次已经 +1，那是恢复路径的正常代价。
            // ②**闸门被绕过**——有人在别处又 `spawn_scan` 了一条，那是回归，要查调用点。
            // 两者只影响读日志的人怎么解读，不影响行为。
            eprintln!(
                "[instances] 丢弃旧代次扫描（epoch {epoch} ≠ 当代次 {}，累计丢 {} 份，\
                 这一份白扫 {elapsed_ms} ms；成因两种：被放弃那一轮迟到了（点过「重新扫描」\
                 或在飞超过 15 s 被自愈放掉），或者有人绕过了去重闸门——后者要查 `spawn_scan`\
                 的调用点）",
                self.instances_scan.epoch(),
                self.instances_scan.dropped(),
            );
            return;
        }
        for instance in &mut instances {
            if let Some(live) = self
                .launches
                .iter()
                .find(|live| live.instance == instance.id)
            {
                instance.runtime = InstanceRuntime::Running { pid: live.pid };
            } else if self.pending.contains(&instance.id) {
                instance.runtime = InstanceRuntime::Busy {
                    stage: crate::dto::LaunchStage::Launch,
                    progress: crate::dto::Progress { done: 0, total: 1 },
                };
            } else if let Some(cause) = self.failed.get(&instance.id) {
                instance.runtime = InstanceRuntime::Failed {
                    cause: cause.clone(),
                };
            }
        }
        let count = instances.len();
        self.instances_scan.adopt(epoch, count, elapsed_ms);
        // M302 的可观测口径：一次刷新一行（前缀与 `[mods]` / `[auth]` 同一种形状，好 grep）。
        // 「扫了几条、扫了多久、丢过几份」三样都在这一行里——回归时它比"感觉快了"硬。
        eprintln!(
            "[instances] {count} 个实例 · 扫盘 {elapsed_ms} ms · epoch {epoch} · 丢旧代次 {} 份",
            self.instances_scan.dropped()
        );
        self.send(CoreEvent::InstancesChanged(instances));
    }
}

// M672：逐会话游标 + 运行中选择器的宿主用例（拆文件守线；不注册进 `mod.rs`）。
#[cfg(test)]
#[path = "logs_multi_tail_tests.rs"]
mod multi_tail_tests;
