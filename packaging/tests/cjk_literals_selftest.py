#!/usr/bin/env python3
"""`packaging/check_cjk_literals.py --self-test` 的执行器（M673 r1）。

为什么单独一份：判据脚本自己要守 ≤400 行硬线，而这里全是「按真实形状手拼夹具、逐条验红/绿」的
脚手架。判据函数从 `check_cjk_literals` 导入（同 `gpu_shot_selftest` 的做法：脚手架不占判据的行数）。

这一版专门钉住 r1 复审的两件事：
1. **测试专用文件**：`#[cfg(test)] mod`（含 `#[path]`）与 `#[cfg(all(test, …))]` 的目标文件不算生产；
2. **`--update-baseline` 不许隐式创建基线**：基线不存在时必须退非零，首次创建只能 `--init`。
"""

from __future__ import annotations

import contextlib
import io
import sys
import tempfile
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import check_cjk_literals as guard  # noqa: E402

GOOD = """//! 中文注释不算。
/// 文档注释里的中文也不算。
const CODE: &str = "toast.stop.requested";
const LOG: &str = "启动器";  // 行尾注释

#[cfg(test)]
mod test_only_helper;

#[cfg(all(test, windows))]
mod win_helper;

#[cfg(test)]
#[path = "nested/path_helper.rs"]
mod path_helper;

#[cfg(not(test))]
const PROD_ONLY: &str = "生产分支的中文";
"""

INLINE_TESTS = """
#[cfg(test)]
mod tests {
    #[test]
    fn works() {
        assert_eq!("中文夹具", "中文夹具");
    }
}

#[cfg(test)]
fn only_in_tests() -> &'static str {
    "测试用中文"
}

pub fn production_clean() -> &'static str {
    "plain ascii"
}
"""


def run_selftest() -> int:
    failures: list[str] = []

    def expect(condition: bool, label: str) -> None:
        if not condition:
            failures.append(label)

    with tempfile.TemporaryDirectory() as raw:
        root = Path(raw)
        tree = root / guard.SCAN_DIR
        (tree / "nested").mkdir(parents=True)
        (tree / "clean").mkdir()
        (tree / "clean.rs").write_text(GOOD, encoding="utf-8")
        (tree / "with_tests.rs").write_text(GOOD + INLINE_TESTS, encoding="utf-8")
        (tree / "nested" / "tests.rs").write_text(
            'const F: &str = "整份测试文件里的中文";\n', encoding="utf-8"
        )
        # 三个测试专用目标文件：只有模块图能认出它们不是生产代码。
        (tree / "clean" / "test_only_helper.rs").write_text(
            'const X: &str = "cfg(test) 目标文件里的中文";\n', encoding="utf-8"
        )
        (tree / "clean" / "win_helper.rs").write_text(
            'const X: &str = "cfg(all(test, windows)) 目标文件里的中文";\n', encoding="utf-8"
        )
        (tree / "nested" / "path_helper.rs").write_text(
            'const X: &str = "cfg(test)+path 目标文件里的中文";\n', encoding="utf-8"
        )

        current = guard.scan(root)
        expected = Counter(
            {
                ("crates/presenter/src/clean.rs", '"启动器"'): 1,
                ("crates/presenter/src/clean.rs", '"生产分支的中文"'): 1,
            }
        )
        expect(
            current == expected,
            "注释 / 内联测试 / 测试文件 / cfg(test) 目标文件都不该被数进来；"
            f"cfg(not(test)) 的生产分支要数：{dict(current)}",
        )

        baseline = root / guard.BASELINE
        baseline.parent.mkdir(parents=True, exist_ok=True)
        guard.write_baseline(baseline, current)
        before = guard.load_baseline(baseline)
        expect(
            guard.compare(current, before) == (Counter(), Counter()),
            "基线等于当前时必须全绿",
        )

        # 测试专用目标文件（cfg(test) mod 目标）里的中文改动：一项都不许影响判据。
        helper = tree / "clean" / "test_only_helper.rs"
        helper.write_text(
            helper.read_text(encoding="utf-8") + 'const Y: &str = "再加一条";\n',
            encoding="utf-8",
        )
        expect(
            guard.compare(guard.scan(root), before) == (Counter(), Counter()),
            "cfg(test) 目标文件里的中文改动不该进入判据",
        )

        # 变异①：生产文件新增一条中文 ⇒ 红。
        (tree / "clean.rs").write_text(
            GOOD + '\nconst NEW: &str = "新增的中文";\n', encoding="utf-8"
        )
        grown = guard.scan(root)
        added, stale = guard.compare(grown, before)
        expect(
            added == Counter({("crates/presenter/src/clean.rs", '"新增的中文"'): 1}),
            f"生产文件新增一条中文必须报出来：{dict(added)}",
        )
        expect(not stale, "没有删东西时 stale 应为空")
        expect(
            not guard.update_baseline(baseline, before, grown),
            "基线增长时 --update-baseline 必须拒绝",
        )
        expect(guard.load_baseline(baseline) == before, "拒绝后基线不许被改写")

        # 变异①（命令级）：--update-baseline 走 CLI 也不许把新增写进基线。
        unchanged = baseline.read_bytes()
        expect(
            guard.main(
                ["--root", str(root), "--baseline", str(baseline), "--update-baseline"]
            )
            != 0,
            "--update-baseline 命令级必须拒绝新增",
        )
        expect(baseline.read_bytes() == unchanged, "命令级拒绝后基线不许被改写")

        # 变异②：删掉一条已有中文 ⇒ 绿；--update-baseline 剪掉 stale（基线变小）。
        (tree / "clean.rs").write_text(
            GOOD.replace('"启动器"', '"launcher"').replace('"生产分支的中文"', '"prod"'),
            encoding="utf-8",
        )
        shrunk = guard.scan(root)
        added, stale = guard.compare(shrunk, before)
        expect(not added, f"删掉中文不该报新增：{dict(added)}")
        expect(sum(stale.values()) == 2, f"两条被删的中文应变成 stale：{dict(stale)}")
        expect(
            guard.update_baseline(baseline, before, shrunk),
            "基线变小时 --update-baseline 应当成功",
        )
        expect(guard.load_baseline(baseline) == Counter(), "剪枝后基线应为空")

        # r1：基线不存在时 --update-baseline 必须退非零；--init 才能创建，重复 --init 拒绝。
        missing = root / "missing-baseline.txt"
        expect(
            guard.main(
                ["--root", str(root), "--baseline", str(missing), "--update-baseline"]
            )
            != 0,
            "基线不存在时 --update-baseline 必须退非零（不允许隐式创建）",
        )
        expect(not missing.exists(), "--update-baseline 不许创建基线文件")
        init = root / "init-baseline.txt"
        expect(
            guard.main(["--root", str(root), "--baseline", str(init), "--init"]) == 0,
            "--init 应创建基线",
        )
        expect(init.is_file(), "--init 之后基线必须存在")
        expect(
            guard.main(["--root", str(root), "--baseline", str(init), "--init"]) != 0,
            "基线已存在时 --init 必须拒绝",
        )

        # M702：--init --tree all 部分存在时，直接点名缺失树的单树命令，不再和 --update-baseline 互踢。
        core_src = root / "crates" / "core" / "src"
        core_src.mkdir(parents=True, exist_ok=True)
        (core_src / "lib.rs").write_text('const S: &str = "核心中文";\n', encoding="utf-8")
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            partial = guard.main(["--root", str(root), "--tree", "all", "--init"])
        expect(partial != 0, "部分基线存在时 --init --tree all 必须拒绝")
        expect(
            "presenter 基线已存在" in stderr.getvalue()
            and "--init --tree core" in stderr.getvalue(),
            f"部分存在时必须点名缺失树的单树命令：{stderr.getvalue()!r}",
        )
        expect(
            not (root / guard.BASELINE_PATHS["core"]).exists(),
            "--init 拒绝时不许顺手创建缺失基线",
        )
        expect(
            guard.main(["--root", str(root), "--tree", "core", "--init"]) == 0,
            "按提示运行 --init --tree core 应能创建 core 基线",
        )

        # M702：core 失败文案同时提到 M694，presenter 文案保持原样。
        message = io.StringIO()
        with contextlib.redirect_stderr(message):
            guard.report(Counter({("x.rs", '"中"'): 1}), tree="core")
        expect("M694" in message.getvalue(), "core 失败文案必须提到 M694")

        expect(is_cjk_samples(), "CJK 判据边界不对")

    for failure in failures:
        print(f"FAIL（自测）：{failure}", file=sys.stderr)
    if failures:
        return 1
    print("OK: check_cjk_literals 自测通过（生产中文会红 / 测试与注释放过 / 基线只减不增 / --init 才建）")
    return 0


def is_cjk_samples() -> bool:
    yes = ["中", "あ", "（", "："]
    no = list("Fabric 1.20.4 NeoForge")
    return all(guard.is_cjk(ch) for ch in yes) and not any(guard.is_cjk(ch) for ch in no)
