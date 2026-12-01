//! 「数据目录」一节的**迁移口**（M490）：出计划 / 交后台 / 收结果 / 扔掉。
//!
//! 为什么单开一个文件：`data_state.rs` 加完这五支就 402 行（`gate::every_source_file_stays_under
//! _the_line_limit` 当场红）。搬出来的是**纯搬移**：一支都没改语义，只用得到 `State` 的
//! `snapshot`（构造时冻结的那份生效值）与 `migrate`（迁移状态机）两格。
//!
//! 三条纪律落在这里：
//!
//! 1. **出计划只读**：`plan_migration_at` 只调 `data_store::next_root`（读文件 + 解析）与 core 的
//!    `copy::summary`（扫盘），一个字节都不写；
//! 2. **方向不许弄反**：「从哪」= 构造时冻结的生效值（本进程在用的根），「到哪」= 文件里现在存的
//!    那份（下次启动会用的根）。弄反就是拿空的新根去盖有数据的旧根；
//! 3. **复制不在 UI 线程**：`begin_migration` 只把计划取走，真活在
//!    `data/migrate/state.rs::execute_offthread` 里、由 `Task::perform` 在后台线程跑。

use super::super::data::migrate::state::{Outcome, Planned};
use super::super::data_store;
use super::State;

impl State {
    /// 出迁移计划（**只读**）：产品路径把「本进程的根 → 文件里的根」交给 core 扫一遍。
    pub(crate) fn plan_migration(&mut self) {
        let Some(exe) = data_store::exe_dir() else {
            // 连 exe 目录都拿不到：两个根都解析不出来，界面说「数据根没解析出来」。
            self.migrate.plan_at(None, None);
            return;
        };
        let config = data_store::portable_config(&exe);
        self.plan_migration_at(&config, &exe);
    }

    /// [`State::plan_migration`] 的**可注入**版本。
    ///
    /// 「从哪」= **构造时冻结**的那份数据根（本进程真的在用的根 = presenter 的进程口，含
    /// `--data-dir`）；「到哪」= 用**同一个**公共口、同样的钉根现算一次（= 下次启动会用的根）。
    /// 两个方向**不能弄反**：弄反就是拿空的新根去盖有数据的旧根。
    ///
    /// 钉了根（`--data-dir X`）时两边必然是同一个根 ⇒ core 判 `SameRoot`，界面照实说「没东西可搬」。
    pub(crate) fn plan_migration_at(
        &mut self,
        config: &std::path::Path,
        exe_dir: &std::path::Path,
    ) {
        let Some(snapshot) = &self.snapshot else {
            self.migrate.plan_at(None, None);
            return;
        };
        let from = snapshot.root.clone();
        let to = data_store::next_root(config, exe_dir, snapshot.pin.as_deref());
        self.migrate.plan_at(from, to);
    }

    /// 拿去后台执行的那一份计划（产品路径：`Task::perform` 把它整个 move 进闭包）。
    pub(crate) fn begin_migration(&mut self) -> Option<Planned> {
        self.migrate.begin()
    }

    /// 后台复制的结果回来（退出「复制中」，落成结局）。
    pub(crate) fn finish_migration(&mut self, outcome: Outcome) {
        self.migrate.finish(outcome);
    }

    /// 测试用：同步跑完「取计划 → 复制 → 落结局」三步（产品路径把中间那步放进后台线程）。
    #[cfg(test)]
    pub(crate) fn run_migration(&mut self) {
        self.migrate.run_now();
    }

    /// 扔掉计划 / 收据（改草稿与保存成功时也会自动清：它们说的是上一次那份配置）。
    pub(crate) fn dismiss_migration(&mut self) {
        self.migrate.reset();
    }
}
