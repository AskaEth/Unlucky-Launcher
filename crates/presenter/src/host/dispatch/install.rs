//! `dispatch_inner` 的**安装 / 取消 / Java 安装**那一族（M679 从 `dispatch.rs` 整块搬出，
//! 那个文件贴着 400 行硬线）。
//!
//! **纯搬移**：每个分支体与搬移前逐字相同，差别只有模块路径（`super::engine` →
//! `super::super::engine` 这类）。路由在 `dispatch.rs`（一条或模式捕获后交给这里）。

use crate::dto::{AppCommand, CoreEvent, CreateRequest, LoaderKind, PackEvent};
use crate::toast::{ToastKind, INSTALL_ALREADY_RUNNING_CODE};

use super::super::{addon, install, launch, CoreHost};

impl CoreHost {
    /// 安装族指令（`dispatch.rs` 的或模式只把这几条路由过来）。
    pub(super) fn dispatch_install(&mut self, command: AppCommand) {
        match command {
            AppCommand::InstallVersion(version) => {
                // M619：已经有一趟在跑就不接第二单。旧代码每次都会覆盖 `install_cancel` 并换代次，
                // 于是第一条既取消不了、又照旧跑完并登记实例（用户眼里实例凭空出现）。
                // 判据与三条回到可接单的路径见 `install::in_flight`。
                if install::in_flight(self) {
                    self.toast_keyed(ToastKind::Warn, INSTALL_ALREADY_RUNNING_CODE, Vec::new());
                    return;
                }
                let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                self.install_cancel = Some(std::sync::Arc::clone(&cancel));
                let epoch = self.next_install_epoch();
                install::spawn_install(
                    self.env.clone(),
                    self.tx.clone(),
                    CreateRequest {
                        name: version.clone(),
                        version,
                        loader: LoaderKind::Vanilla,
                        loader_version: String::new(),
                    },
                    cancel,
                    epoch,
                );
            }
            AppCommand::CreateInstance(request) => {
                // 同上：安装槽位是共用的，向导与下载页不能各起一趟。
                if install::in_flight(self) {
                    self.toast_keyed(ToastKind::Warn, INSTALL_ALREADY_RUNNING_CODE, Vec::new());
                    return;
                }
                let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                self.install_cancel = Some(std::sync::Arc::clone(&cancel));
                let epoch = self.next_install_epoch();
                install::spawn_install(self.env.clone(), self.tx.clone(), request, cancel, epoch);
            }
            AppCommand::CancelInstall => {
                // 取消的三级语义（M105 实测后定稿，见 `install::CANCELLED`）：
                // ① **面板立刻收回**（不等后台，用户点了就有反应）；
                // ② **作废旧任务的代次**：后台线程是异步停的（取消延迟 = 一个数据块），
                //    它带回来的进度事件一律因代次不符被 `handle` 丢掉——面板不会被重新点亮。
                //    这是「点了没反应」的真根因：以前生效了又被旧事件盖回去；
                // ③ 后台线程经 `install::run` 的取消检查停在段边界、**绝不登记实例**，
                //    core 的 `execute_with_cancel` 还会就地掐断在飞的那个文件。
                //
                // 为什么不在这里 join 后台线程：UI 线程绝不能为了「等它停」而阻塞
                // （一个数据块的延迟在人眼下就是「立刻」，但足以让 UI 卡住一帧以上）。
                if let Some(cancel) = &self.install_cancel {
                    cancel.store(true, std::sync::atomic::Ordering::SeqCst);
                }
                // M619：**当场释放安装槽位**。后台线程是异步停的，它的 `InstallDone` 带着被取消
                // 作废的旧代次、会被 `handle` 丢掉——没人替这里清句柄，槽位就会一直挂着，
                // 下一次安装会被 `install::in_flight` 误判成「重复请求」而拒掉。
                self.install_cancel = None;
                // M113: import/export —— 同一块面板的「取消」对导入也生效：立标记 + 作废 pack 代次。
                // 返回值告诉我们「刚才有没有导入在跑」：有的话**不能**再发 install 那条取消信号
                // （它说的是「安装已取消、实例未创建」，而导入的取消是**管线级**的：core 在检查点
                // 停手并回滚，文案见 `PackCancelled`；M195 之前它会在后台跑完并登记实例）。
                let pack_was_running = addon::cancel_pack(&self.env);
                if pack_was_running {
                    self.send(CoreEvent::Pack(Box::new(PackEvent::Cancelled)));
                }
                self.install_epoch = self.install_epoch.wrapping_add(1);
                self.install = None;
                self.send(CoreEvent::InstallProgress(None));
                // 只发信号、不发文案（复审 P2-2）：presenter 没有 i18n 依赖，
                // 写死的中文会和页面语言打架。提示语由 app 层按 `Key` 现求。
                // 导入在跑时不发这条：下载页那条文案说的是「实例未创建」，对导入是撒谎。
                if !pack_was_running {
                    self.send(CoreEvent::InstallCancelled);
                }
            }
            // M109：把某个内容项目装进指定实例。取消标记与安装面板共用同一条路
            // （`CancelInstall` 会把标记置位，下载在阶段边界收尾）。
            AppCommand::InstallContent(request) => {
                let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                self.install_cancel = Some(std::sync::Arc::clone(&cancel));
                // 代次与版本安装共用同一条路（M105 的形状）：取消/被顶掉之后，旧任务带回来的
                // 进度事件一律被 `handle` 丢掉，内容库种的这次安装不会把面板重新点亮。
                let epoch = self.next_install_epoch();
                addon::spawn_install(self.env.clone(), self.tx.clone(), *request, cancel, epoch);
            }
            // M334：启动被拦下时那个「下载 Java {major}」出口。走**同一条**下载通道
            // （core 的 `java::install` → `HostTask::Java` → `CoreEvent::JavaChanged`），
            // 只是大版本来自**被拦下那条实例**的要求，不是上面那条的「第一条实例」。
            AppCommand::InstallJavaFor { major } => {
                launch::spawn_install_major(self.env.clone(), self.tx.clone(), major);
            }
            other => unreachable!("dispatch_install only takes the install family: {other:?}"),
        }
    }
}
