//! `dispatch_inner` 的**设置 / 自更新**那一族（M679 从 `dispatch.rs` 整块搬出，守 400 行）。
//!
//! **纯搬移**：每个分支体与搬移前逐字相同；`super::engine` 这类路径按新模块位置改成
//! `super::super::engine`。路由在 `dispatch.rs`。

use unlucky_core::download::config::KEY_PREFETCH_VERSIONS;

use crate::dto::{AppCommand, CoreEvent, VersionCategory};
use crate::toast::ToastKind;

use super::super::{settings, CoreHost};

impl CoreHost {
    /// 设置 / 自更新族指令（`dispatch.rs` 的或模式只把这几条路由过来）。
    pub(super) fn dispatch_prefs(&mut self, command: AppCommand) {
        match command {
            AppCommand::SetSetting { key, value } => {
                // M697 r1（复审 P1）：写之前记下「预取原来是不是开着」。只在 false→true 时补一次
                // 清单请求——true→true / false→false 都不该多发一条。
                let prefetch_was_on = key == KEY_PREFETCH_VERSIONS
                    && settings::flag(&self.env, KEY_PREFETCH_VERSIONS, true);
                match settings::set(&self.env, &key, &value) {
                    Ok(()) => {
                        // 「重新检测地区」：`settings::set` 已经删了 `region.json` 并让共享引擎失效，
                        // 但自更新的 `Factory` 常驻持有旧引擎 —— 不在这条路径上重建它，自更新会继续
                        // 按旧地区档案跑，直到重启（M165 复审 P2-1）。
                        if key == super::super::engine::DETECT_REGION_ACTION {
                            self.refresh_update_factory();
                        }
                        // M193：下载三键（并发/重试/gh-proxy）改了要立刻换引擎参数。这是**显式**的同步点
                        // ——不藏在任何读函数里。值没变时它一行不动。
                        if settings::download::apply_tuning(&self.env) {
                            self.refresh_update_factory();
                        }
                        // M697：皮肤开关写成功之后立刻刷一次账户——关闭时不发请求（并清空「已抓过」
                        // 集合），重新打开时这一次刷新正好把请求补上。刷新失败不影响开关已落盘的事实。
                        if key == unlucky_core::setting::keys::account::KEY_SKIN_FETCH {
                            self.refresh_accounts();
                        }
                        // M697 r1（复审 P1）：运行中把「启动预取」从关改开时，启动段已经错过、版本页
                        // 又会因为「预取开着」不再补拉——用户只能手动刷新。这里立刻补一次，复用既有的
                        // `ListVersions` 派发（与下载页刷新同一条 `versions::spawn_list`），不新造请求
                        // 路径。启动批还没发车时（`armed`）跳过：那一拍会读到新值、由启动段自己发。
                        if key == KEY_PREFETCH_VERSIONS
                            && !prefetch_was_on
                            && !self.startup_net.armed()
                            && settings::flag(&self.env, KEY_PREFETCH_VERSIONS, true)
                        {
                            self.dispatch_inner(AppCommand::ListVersions(VersionCategory::Release));
                        }
                        self.send(CoreEvent::SettingsChanged(settings::groups(&self.env)));
                        self.java_chain.clear();
                        self.refresh_java();
                    }
                    Err(reason) => self.toast_keyed_reason(ToastKind::Error, &reason),
                }
            }
            // M159: 自更新 —— 检查 / 下载替换 / 拒绝 / 开关
            AppCommand::CheckUpdate => self.start_update_check(true),
            AppCommand::ApplyUpdate => self.start_update_apply(),
            AppCommand::DismissUpdate => {
                self.update.dismiss();
                self.publish_update();
            }
            AppCommand::SetUpdateAutoCheck(on) => match self.update.set_auto_check(on) {
                Ok(()) => self.publish_update(),
                Err(reason) => {
                    // 写不进去也要把这次的选择留在会话里（不把开关弹回去），并说清原因。
                    self.publish_update();
                    self.toast_keyed_reason(ToastKind::Warn, &reason);
                }
            },
            other => {
                unreachable!("dispatch_prefs only takes the settings/update family: {other:?}")
            }
        }
    }
}
