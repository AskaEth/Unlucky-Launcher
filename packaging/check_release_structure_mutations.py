#!/usr/bin/env python3
"""发布前置门结构守门的变异自测（M635 r1 拆出）：12 条回归逐条注入，守门必须逐条红。

为什么单独成脚本：`packaging/check_release_structure.py` 判据本体已到 398/400 行（400 是硬红线），
r1 复审的两条修复（接入步自身的 `continue-on-error`、跨 step 拆分后的 `if:`）再往本体里塞必越线。
所以判据一行不删，自测与变异整套搬到这里。

同一份表（`STRUCTURE_MUTATIONS`）经三个入口跑：
- `python3 packaging/check_release_structure_mutations.py`（或 `--self-test`，本机直跑）；
- `python3 packaging/check_release_semantics.py --self-mutation`（CI 走这条，见 `.github/workflows/release-guard.yml`）；
- 基线绿 + 每条变异红 ⇒ exit 0；「注入后仍然绿」或「基线本该绿却红」⇒ exit 1。

每条变异都真改一份临时副本（文本替换，片段不在即报「变异自测自身失效」），再交给判据本体重判。
"""

from __future__ import annotations

import shutil
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from check_release_structure import GUARD_YML, RELEASE_YML, ROOT, check  # noqa: E402

#: `release-guard.yml` 里「语义断言」那一步的 `run:` 行（`--self-mutation` 那行带后缀，不会误命中）。
GUARD_RUN = "        run: python3 packaging/check_release_semantics.py\n"


def _rewrite(root: Path, rel: Path, old: str, new: str) -> None:
    """在 `root` 的副本里做一次文本替换；片段不在 = 变异自测自己失效（不许静默放过）。"""
    path = root / rel
    text = path.read_text(encoding="utf-8")
    if old not in text:
        raise SystemExit(f"::error::变异自测自身失效：{rel} 里找不到 {old!r}（片段被搬走了？）")
    path.write_text(text.replace(old, new, 1), encoding="utf-8")


def mutate_release_needs(root: Path) -> str:
    _rewrite(root, RELEASE_YML, "    needs: [build, preflight]\n", "    needs: [build]\n")
    return "删掉 release.needs 里的 preflight"


def mutate_build_needs(root: Path) -> str:
    _rewrite(root, RELEASE_YML, "    needs: [plan, preflight]\n", "    needs: [plan]\n")
    return "删掉 build.needs 里的 preflight"


def mutate_fmt_echo(root: Path) -> str:
    _rewrite(root, RELEASE_YML, "run: cargo fmt --all --check", 'run: echo "fmt skipped"')
    return "preflight 的 fmt 步换成 echo"


def mutate_preflight_if_false(root: Path) -> str:
    _rewrite(root, RELEASE_YML, "    timeout-minutes: 15", "    if: false\n    timeout-minutes: 15")
    return "给 preflight 挂 if: false"


def mutate_preflight_continue_on_error(root: Path) -> str:
    _rewrite(
        root, RELEASE_YML, "    timeout-minutes: 15", "    continue-on-error: true\n    timeout-minutes: 15"
    )
    return "给 preflight（job 级）挂 continue-on-error: true"


def mutate_preflight_step_continue_on_error(root: Path) -> str:
    _rewrite(
        root,
        RELEASE_YML,
        "        run: cargo fmt --all --check\n",
        "        continue-on-error: true\n        run: cargo fmt --all --check\n",
    )
    return "给 preflight 的 fmt 步（step 级）挂 continue-on-error: true"


def mutate_required_split_if_false(root: Path) -> str:
    _rewrite(
        root,
        RELEASE_YML,
        "          python3 packaging/check_file_lines.py --self-test\n"
        "          python3 packaging/check_file_lines.py\n",
        "          python3 packaging/check_file_lines.py --self-test\n"
        "      - name: 全仓扫描（被条件挂起）\n"
        "        if: false\n"
        "        shell: bash\n"
        "        run: |\n"
        "          python3 packaging/check_file_lines.py\n",
    )
    return "把 400 行全仓扫描拆成 if: false 的独立 step（自测留在原 step）"


def mutate_release_if(root: Path) -> str:
    _rewrite(root, RELEASE_YML, " && needs.preflight.result == 'success'", "")
    return "删掉 release.if 里的 needs.preflight.result 条件"


def mutate_dispatch_default(root: Path) -> str:
    _rewrite(
        root,
        RELEASE_YML,
        '仅在 tag ref 上 dispatch 时才生效）"\n        type: boolean\n        default: false',
        '仅在 tag ref 上 dispatch 时才生效）"\n        type: boolean\n        default: true',
    )
    return "release.yml 的 dispatch 默认值改回 true"


def mutate_guard_wiring(root: Path) -> str:
    _rewrite(root, GUARD_YML, GUARD_RUN, "        run: echo skipped\n")
    return "把 release-guard.yml 的接入步换成 echo（守门自身被停用）"


def mutate_guard_wiring_if_false(root: Path) -> str:
    _rewrite(root, GUARD_YML, GUARD_RUN, "        if: false\n" + GUARD_RUN)
    return "给 release-guard.yml 的接入步挂 if: false"


def mutate_guard_wiring_continue_on_error(root: Path) -> str:
    _rewrite(root, GUARD_YML, GUARD_RUN, "        continue-on-error: true\n" + GUARD_RUN)
    return "给 release-guard.yml 的接入步挂 continue-on-error: true"


STRUCTURE_MUTATIONS = (
    mutate_release_needs,
    mutate_build_needs,
    mutate_fmt_echo,
    mutate_preflight_if_false,
    mutate_preflight_continue_on_error,
    mutate_preflight_step_continue_on_error,
    mutate_required_split_if_false,
    mutate_release_if,
    mutate_dispatch_default,
    mutate_guard_wiring,
    mutate_guard_wiring_if_false,
    mutate_guard_wiring_continue_on_error,
)


def snapshot(dst: Path, root: Path = ROOT) -> None:
    for rel in (RELEASE_YML, GUARD_YML):
        target = dst / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(root / rel, target)


def self_test() -> int:
    with tempfile.TemporaryDirectory(prefix="ull-release-structure-") as tmp:
        baseline = Path(tmp) / "baseline"
        snapshot(baseline)
        if problems := check(baseline):
            for item in problems:
                print(f"::error::变异自测的基线本该是绿的：{item}", file=sys.stderr)
            return 1
        print("OK: 基线绿（门在、没被架空、release-guard 有接入步且没被降级）")

        failures = 0
        for index, mutate in enumerate(STRUCTURE_MUTATIONS):
            root = Path(tmp) / f"mutation-{index}"
            snapshot(root)
            label = mutate(root)
            if not check(root):
                print(f"::error::变异自测失败：注入「{label}」后守门仍然绿（这条守门抓不住它）", file=sys.stderr)
                failures += 1
            else:
                print(f"OK: 注入「{label}」→ 守门红")
        if failures:
            return 1
        print(f"OK: {len(STRUCTURE_MUTATIONS)} 项变异全部被抓红，基线绿")
        return 0


def main(argv: list[str]) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(errors="backslashreplace")

    unknown = [arg for arg in argv if arg not in ("-h", "--help", "--self-test")]
    if unknown:
        print(f"::error::不认识的参数：{unknown}", file=sys.stderr)
        return 2
    return self_test()


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
