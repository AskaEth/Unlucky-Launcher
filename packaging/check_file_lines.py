#!/usr/bin/env python3
"""单文件 ≤400 行守门（用户硬约束）：发布前置门与主干守门共用这一套判据（M626）。

## 为什么单独成脚本

`guards.yml` 的 `file-size` job 里原本是一段内联 shell 循环。发布路径（tag 推送）此前**不过任何
门禁**（M626 CI-01），前置门要复用同一条判据，就不能再抄一遍 shell——两段脚本迟早漂成两套真相
（一处改了豁免、另一处没改，发布侧放行的文件照样会红在主干上，反之亦然）。判据搬到这里：
`release.yml` 的 `preflight` job 与 `guards.yml` 的 `file-size` job 跑同一份代码，行数与豁免只有一处。

## 判据（逐字沿用内联版本，**不许放宽**）

- 受检文件 = `git ls-files '*.rs' '*.md' '*.slint' '*.yml' '*.yaml' '*.toml' '*.json' '*.py' '*.sh'`
  （`Cargo.lock` 等机器生成文件刻意不在列，否则一生成就超限）。
- 豁免：`LICENSE` / `LICENSE-*`（任意层）、`CHANGELOG*`（任意层）、**仓库根**的 `README.md` /
  `README.<…>.md`（与 `guards.yml` 内联 case 的 `README.md|README.*.md` 逐字对应——`READMEfoo.md`、
  `README-x.md` **不**豁免；README 是对外介绍而不是可拆分模块，`docs/` 下的长文仍按模块拆分）。
- 行数口径 = `wc -l`（数换行符）。用字节数 `b"\\n"` 判，与 shell 那条 `wc -l` **逐字相同**，
  避免「Python `splitlines()` 会把末尾无换行的最后一行也算一行」这种口径漂移。
- 超过 400 行 ⇒ 每个文件一条 `::error file=…::`，退出码 1。

    python3 packaging/check_file_lines.py             # 全仓（CI 用这条）
    python3 packaging/check_file_lines.py --self-test # 判据自测（豁免面 / 边界 / 计数口径）

`--self-test` 不碰仓库文件：豁免表与 400/401 边界是纯判据，计数用临时文件对拍。
"""

from __future__ import annotations

import argparse
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

#: 行数上限（用户硬约束：单文件 ≤400 行，超出按模块拆分）。
LIMIT = 400

#: 受检扩展名（与 `guards.yml` 的 `git ls-files` 参数逐字一致）。
PATTERNS = ("*.rs", "*.md", "*.slint", "*.yml", "*.yaml", "*.toml", "*.json", "*.py", "*.sh")


def exempt(rel: str) -> bool:
    """该路径是否被行数红线豁免（判据见模块 docstring）。

    `rel` 是相对仓根的 git 路径（正斜杠）。只看**文件名**判 LICENSE / CHANGELOG；
    根 README 额外要求路径里没有 `/`，且形态必须是 `README.md` 或 `README.<…>.md`
    （= `guards.yml` 内联 case 的 `README.md|README.*.md`，`READMEfoo.md` 不在此列）。
    """
    name = rel.rsplit("/", 1)[-1]
    if name == "LICENSE" or name.startswith("LICENSE-"):
        return True
    if name.startswith("CHANGELOG"):
        return True
    if "/" in rel:
        return False
    return name == "README.md" or (name.startswith("README.") and name.endswith(".md"))


def count_lines(path: Path) -> int:
    """`wc -l` 口径：数换行符（末尾没有换行的最后一行不算）。"""
    return path.read_bytes().count(b"\n")


def verdict(rel: str, lines: int, limit: int = LIMIT) -> str | None:
    """超限时的错误正文；不超限（或被豁免）返回 `None`。"""
    if exempt(rel) or lines <= limit:
        return None
    return f"{rel} 有 {lines} 行，超过 {limit} 行上限，请按模块拆分"


def tracked_files(root: Path) -> list[str]:
    """仓根下的受检文件（git 路径；`git ls-files` 失败即红，不降级成「跳过」）。"""
    proc = subprocess.run(
        ["git", "-C", str(root), "ls-files", *PATTERNS],
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    if proc.returncode != 0:
        raise SystemExit(f"::error::git ls-files 失败（{root}）：{proc.stderr.strip()}")
    return [line for line in proc.stdout.splitlines() if line]


def scan(root: Path, limit: int = LIMIT) -> list[tuple[str, str]]:
    """全仓扫描，返回逐文件的 `(路径, 错误正文)`（空 = 全绿）。"""
    problems: list[tuple[str, str]] = []
    for rel in tracked_files(root):
        lines = count_lines(root / rel)
        message = verdict(rel, lines, limit)
        if message is not None:
            problems.append((rel, message))
    return problems


def self_test() -> int:
    """豁免面（该豁免的豁免、不该豁免的不许放过）+ 400/401 边界 + `wc -l` 计数口径。"""
    failures: list[str] = []

    # ① 豁免面。多豁免 = 红线被绕过；少豁免 = 本来合规的 README/LICENSE 被误红。
    #    README 那几条逐字对 `guards.yml` 内联 case（`README.md|README.*.md`，仅根目录）：
    #    `READMEfoo.md` / `README-x.md` 不豁免，`docs/README.md` 不豁免。
    cases = (
        ("LICENSE", True),
        ("LICENSE-MIT", True),
        ("crates/core/LICENSE", True),
        ("CHANGELOG.md", True),
        ("docs/CHANGELOG-p1.md", True),
        ("README.md", True),
        ("README.zh-CN.md", True),
        ("README..md", True),
        ("READMEfoo.md", False),
        ("README-x.md", False),
        ("docs/README.md", False),
        ("crates/app-iced/README.md", False),
        ("README.txt", False),
        ("crates/core/src/lib.rs", False),
        (".github/workflows/release.yml", False),
    )
    for rel, want in cases:
        got = exempt(rel)
        if got != want:
            failures.append(f"豁免判据不对：{rel} 期望 exempt={want}，实际 {got}")

    # ② 边界：400 行**过**、401 行**红**（贴线的文件不许被这条判据自己放过或误杀）。
    for lines, want_pass in ((LIMIT, True), (LIMIT + 1, False), (1, True)):
        got_pass = verdict("crates/core/src/lib.rs", lines) is None
        if got_pass != want_pass:
            failures.append(f"{lines} 行的文件期望 {'过' if want_pass else '红'}，实际 {'过' if got_pass else '红'}")

    # ③ 计数口径 = `wc -l`：末尾有换行的 3 行文件数出 3；末尾缺换行的只算 2（与 shell 一致）。
    with tempfile.TemporaryDirectory(prefix="ull-check-lines-") as tmp:
        with_nl = Path(tmp) / "with-newline.rs"
        with_nl.write_bytes(b"a\nb\nc\n")
        without_nl = Path(tmp) / "without-newline.rs"
        without_nl.write_bytes(b"a\nb\nc")
        if count_lines(with_nl) != 3:
            failures.append(f"末行有换行时应数出 3 行，实际 {count_lines(with_nl)}")
        if count_lines(without_nl) != 2:
            failures.append(f"末行缺换行时应按 wc -l 数出 2 行，实际 {count_lines(without_nl)}")

    if failures:
        for item in failures:
            print(f"::error::check_file_lines 自测失败：{item}", file=sys.stderr)
        return 1
    print(f"OK: 行数判据自测通过（豁免 {len(cases)} 条 / 边界 {LIMIT}–{LIMIT + 1} / 与 wc -l 同一口径）")
    return 0


def main(argv: list[str]) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(errors="backslashreplace")

    parser = argparse.ArgumentParser(description=f"单文件 ≤{LIMIT} 行守门（用户硬约束）。")
    parser.add_argument("--self-test", action="store_true", help="只跑判据自测（豁免面 / 边界 / 计数口径）")
    parser.add_argument("--limit", type=int, default=LIMIT, help=f"行数上限（默认 {LIMIT}）")
    parser.add_argument("--root", type=Path, default=ROOT, help="仓库根（默认本脚本的上一级）")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()

    problems = scan(args.root, args.limit)
    for rel, message in problems:
        print(f"::error file={rel}::{message}", file=sys.stderr)
    if problems:
        print(f"共 {len(problems)} 个文件超过 {args.limit} 行上限", file=sys.stderr)
        return 1
    print(f"OK: 全部受检文件 ≤{args.limit} 行")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
