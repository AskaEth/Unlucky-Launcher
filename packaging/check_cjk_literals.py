#!/usr/bin/env python3
"""守生产代码里的 CJK 字面量：**基线只能减，不能增**（M673 presenter · M694 core）。

    python3 packaging/check_cjk_literals.py                     # 默认只扫 presenter：成功路径与 M694 之前逐字一致，红路径多一行 baseline stale
    python3 packaging/check_cjk_literals.py --tree core         # 只扫 core，用 core 自己的基线
    python3 packaging/check_cjk_literals.py --tree all          # 两棵树都扫（CI 用这条）
    python3 packaging/check_cjk_literals.py --init              # 首次创建**所选树**的基线（全部已存在则拒绝；部分存在时提示缺失树的单树命令）
    python3 packaging/check_cjk_literals.py --update-baseline   # 只剪掉基线里已不存在的行（只会变小）
    python3 packaging/check_cjk_literals.py --self-test         # 判据自测（执行器在 packaging/tests/）
    python3 packaging/check_cjk_literals.py --stats             # 按树打印条数与文件数

## 默认值

`--tree` 默认 `presenter`，理由是**保持兼容**：M694 之前不带 `--tree` 的命令、`--init` 与自测都按
presenter 单树工作，默认改成 `all` 会让旧调用突然多出一个 core 基线的前提。CI 要两棵树都守，就在
`guards.yml` 里显式写 `--tree all`，不必依赖默认值。

## 判据

每棵树只扫自己的生产源码目录（`crates/presenter/src/**` / `crates/core/src/**`），把**字符串字面量**
里含 CJK（汉字 / 假名 / 全角标点）的逐条与自己的基线比对：基线里有的算既存债，**基线里没有的当场红**。
两棵树各有基线文件（`packaging/cjk_literals_baseline.txt` / `packaging/cjk_literals_core_baseline.txt`），
一条水位上涨不会被另一条掩盖。

「生产代码」的边界：

- **不含注释**：`//` 与 `/* */`（含嵌套）整段不算——注释里的中文不随界面语言变化；
- **不含测试**，两个方向都判：
  1. **文件名 / 目录**：`tests.rs` / `tests_*.rs` / `*_tests.rs`、路径里有 `tests*` 目录的整份跳过；
  2. **`#[cfg]` 图**：`#[cfg(test)]` 与 `#[cfg(all(… test …))]`（含 `all(test, not(windows))`）修饰的
     item 整段跳过；`mod name;` / `#[path = "x.rs"] mod name;` 的**目标文件**也整份跳过（并沿它声明的
     子模块递归）。`#[cfg(not(test))]` 是生产分支，**不**跳过。

  判据是 **item 级 + 模块图**，不是「从第一个 `#[cfg(test)]` 到 EOF」；属性按本仓的单行写法解析。
  词法与模块图实现在 `packaging/cjk_literals_scan.py`（本脚本守 ≤400 行，只留 CLI）。

## 为什么是 ratchet 而不是零容忍

既存债登记在基线里，**只许变小**：

- 新增一条中文字面量 ⇒ 不在基线里 ⇒ 红（`--update-baseline` 拒绝把它写进基线）；
- 删掉一条 ⇒ 基线里那行变 stale ⇒ 绿（`--update-baseline` 顺手剪掉，基线随之变小）；
- 基线**不允许**被 `--update-baseline` 隐式创建：首次必须显式 `--init`，否则退非零（否则「基线丢了再跑」就等于悄悄把闸门开到当前水位）。

> 抓得住：生产代码里新写的中文字面量（含 `cfg(not(test))` 分支）。**抓不住**：① 运行时拼出来的
> 中文（`format!` 的参数值、core 透传的 `reason`——不是本仓字面量）；② 注释 / 测试里的中文；③ 同一
> 文件里把一条已有中文挪到另一处（多重集比对，路径 + 文本相同即算既存）；④ `rules.d/*.yaml` 里的
> 3913 汉字单独立项，不进本门禁。

基线一行一条：`相对路径<TAB>JSON 字符串`（JSON 转义让多行 / 含制表符的字面量也只占一行），排序写入。
"""

from __future__ import annotations

import argparse
import sys
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
# BASELINE / SCAN_DIR / is_cjk 是 M673 自测脚手架按 presenter 单树导入的接口，保留 re-export。
from cjk_literals_scan import (  # noqa: E402
    BASELINE,
    BASELINE_PATHS,
    ROOT,
    SCAN_DIR,
    TREES,
    compare,
    count_files,
    is_cjk,
    load_baseline,
    report,
    scan,
    update_baseline,
    write_baseline,
)


def self_test() -> int:
    """脚手架在 `packaging/tests/cjk_literals_selftest.py`（本脚本守 ≤400 行，不塞测试数据）。"""
    sys.path.insert(0, str(Path(__file__).resolve().parent / "tests"))
    from cjk_literals_selftest import run_selftest

    return run_selftest()


def selected_trees(selection: str) -> tuple[str, ...]:
    return TREES if selection == "all" else (selection,)


def tree_label(tree: str, trees: tuple[str, ...]) -> str | None:
    """单树时返回 `None`，让 presenter 的输出与 M694 之前逐字一致；多树才加 `[树名]`。"""
    return tree if len(trees) > 1 else None


def baseline_path(root: Path, tree: str, override: Path | None) -> Path:
    return override or (root / BASELINE_PATHS[tree])


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        description="生产代码 CJK 字面量基线守门（只减不增；presenter / core 各自一条水位）"
    )
    parser.add_argument("--root", type=Path, default=ROOT, help="仓库根（自测之外不用传）")
    parser.add_argument("--baseline", type=Path, default=None, help="基线文件路径（只能配单棵树）")
    parser.add_argument(
        "--tree",
        choices=(*TREES, "all"),
        default="presenter",
        help="扫哪棵树（默认 presenter，保持兼容；CI 用 all）",
    )
    parser.add_argument("--init", action="store_true", help="首次创建所选树的基线（已存在则拒绝）")
    parser.add_argument("--update-baseline", action="store_true", help="只删基线里已不存在的行")
    parser.add_argument("--self-test", action="store_true", help="判据自测（变异）")
    parser.add_argument("--stats", action="store_true", help="按树打印条数与文件数（不改基线）")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()

    trees = selected_trees(args.tree)
    if args.baseline is not None and len(trees) != 1:
        print("拒绝：--baseline 只能与单一 --tree 搭配（两棵树各有自己的基线）", file=sys.stderr)
        return 2
    paths = {tree: baseline_path(args.root, tree, args.baseline) for tree in trees}

    if args.stats:
        for tree in trees:
            current = scan(args.root, tree)
            print(f"{tree}：{sum(current.values())} 条 / {count_files(current)} 个文件")
        return 0

    if args.init:
        existing = [tree for tree in trees if paths[tree].exists()]
        missing = [tree for tree in trees if not paths[tree].exists()]
        if not missing:
            joined = "、".join(str(paths[tree]) for tree in trees)
            print(f"拒绝 --init：基线已存在（{joined}）；缩小用 --update-baseline", file=sys.stderr)
            return 1
        if existing:
            present = "、".join(existing)
            absent = "、".join(missing)
            hint = "；".join(f"--init --tree {tree}" for tree in missing)
            print(
                f"拒绝 --init --tree {args.tree}：{present} 基线已存在；{absent} 缺失，"
                f"请跑 {hint}",
                file=sys.stderr,
            )
            return 1
        for tree in trees:
            current = scan(args.root, tree)
            paths[tree].parent.mkdir(parents=True, exist_ok=True)
            write_baseline(paths[tree], current)
            prefix = f"[{tree}] " if len(trees) > 1 else ""
            print(f"OK: {prefix}初始基线 {sum(current.values())} 条（此后只减不增）")
        return 0

    if args.update_baseline:
        failed = False
        totals: dict[str, int] = {}
        for tree in trees:
            current = scan(args.root, tree)
            totals[tree] = sum(current.values())
            path = paths[tree]
            baseline = load_baseline(path) if path.is_file() else Counter()
            if not update_baseline(path, baseline, current, tree_label(tree, trees), tree):
                failed = True
        if failed:
            return 1
        for tree in trees:
            prefix = f"[{tree}] " if len(trees) > 1 else ""
            print(f"OK: {prefix}基线已收窄到 {totals[tree]} 条（只减不增）")
        return 0

    failed = False
    for tree in trees:
        current = scan(args.root, tree)
        added, stale = compare(current, load_baseline(paths[tree]))
        label = tree_label(tree, trees)
        if added:
            report(added, label, stale_hint=True, tree=tree)
            failed = True
            continue
        prefix = f"[{tree}] " if label else ""
        note = (
            f"（基线里有 {sum(stale.values())} 条已消失，可跑 --update-baseline 收窄）"
            if stale
            else ""
        )
        print(
            f"OK: {prefix}{sum(current.values())} 条生产 CJK 字面量全在基线内，无新增{note}"
        )
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
