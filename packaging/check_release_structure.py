#!/usr/bin/env python3
"""发布前置门结构守门（M635）：`preflight` 被删掉/被架空时必须有东西变红。

M626 给 tag 发布装了 `preflight`（fmt / 注释路径 / 400 行），但装门这件事本身没守门：删掉
`build.needs` 或 `release.needs` 里的 `preflight`、把某个 `run:` 换成 `echo`、给 `preflight` 挂
`if: false` —— 流水线照样一路绿到出包。判据（**真 YAML 解析**，PyYAML，`load_yaml()` 与
`packaging/check_workflows_yaml.py` 同一份：缺失就装一次，装不上则红）：

1. `build.needs` 与 `release.needs` 都含 `preflight`（前者是阻断位，后者是发布位的显式条件）。
2. `release.if` 含 `needs.preflight.result == 'success'`（它的 `if` 以 `always()` 开头，只靠 `needs` 不够）。
3. 三步真在：`cargo fmt --all --check` + `packaging/check_comment_paths.py` + `packaging/check_file_lines.py`，
   后两者各要 `--self-test` **和**全仓两条。只认 `run:` 的**有效行**：注释 / `echo` / `printf` / `true` /
   `:` 开头的行不算（包进 `echo` 等于没跑），带 `|| true` 的算吞码。
4. 没被架空：`preflight` 与判据 step 都不许带 `if:`，也不许 `continue-on-error` 取真值。
5. 守门自己接在 `.github/workflows/release-guard.yml` 的 `release-semantics` job 上（`check_release_semantics.py`
   的真判据步与 `--self-mutation` 步）：job 与**命中 step 自身**都不许 `if:` / `continue-on-error`，
   命中行也不许 `|| true` 之类吞码。本脚本由 `check_release_semantics.py` 的 `run_checks()` 调用，
   所以第 5 条被破坏时它自己先红。
   第 3、5 条都按 `any` 判（M635 r1 P2-1）：判据被拆成两个 step 时，只要其中一个能跳过就是漏。

**PyYAML 的坑**：YAML 1.1 把顶层 `on:` 读成布尔 `True`，键要归一成 `on`，否则
`on.workflow_dispatch.inputs.prerelease.default` 永远读不到。

变异自测（12 条）在 `packaging/check_release_structure_mutations.py`（r1 拆出：本文件判据已贴着 400 行
红线，自测搬走才能一边加判据、一边留余量）；本文件只留判据，一行判据都没删，`--self-test` 转调那个模块。

**不覆盖**：① 整个 `release-guard.yml` 被删掉后没有别的工作流跑本守门（与 `check_publish_verify.py`
同一边界）；② 接入点只在 push main / pull_request / dispatch 上，**tag push 不跑**——只在 tag 上改
`release.yml` 的孤儿提交不会过本守门（tag 路径本身仍真跑 preflight）。

    python3 packaging/check_release_structure.py                     # 真判据（CI 经 check_release_semantics.py 调用）
    python3 packaging/check_release_structure_mutations.py --self-test # 12 项变异逐条必须红
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))  # 与 check_workflows_yaml 共用同一个 load_yaml（PyYAML 只装一次）

from check_workflows_yaml import load_yaml  # noqa: E402

ROOT = HERE.parent
RELEASE_YML = Path(".github/workflows/release.yml")
GUARD_YML = Path(".github/workflows/release-guard.yml")

#: `release.yml` 里 dispatch 的 prerelease 默认值在解析结果里的位置。
DEFAULT_PATH = ("on", "workflow_dispatch", "inputs", "prerelease", "default")

#: 前置门必须真跑的命令：(标签, 命令片段, 是否要求「自测 + 全仓」两条)。
REQUIRED = (
    ("fmt", "cargo fmt --all --check", False),
    ("注释路径守卫", "packaging/check_comment_paths.py", True),
    ("400 行扫描", "packaging/check_file_lines.py", True),
)

#: 守门自己的接入点：(标签, 必须出现在某个 `run:` 里的片段, 该行不许再含的串, 缺了说明什么坏了)。
#: 两条分开判：`--self-mutation` 那行本身也含前一个片段，只判片段会让「真判据步被删」漏过去。
WIRING = (
    ("真判据", "packaging/check_release_semantics.py", "--self-mutation", "这些结构断言随它一起消失"),
    ("变异自测", "packaging/check_release_semantics.py --self-mutation", None, "守门抓不抓得住回归没人验"),
)

#: `run:` 里以这些开头的行不算「真跑」：把命令包进 echo，退出码永远 0。
NOOP_PREFIXES = ("#", "echo", "printf", "true", ":", "set ")

#: 吞码写法：命令跑了，但失败被 `||` 吃掉。
SWALLOWED = ("|| true", "|| :", "|| exit 0")

RELEASE_IF = re.compile(r"needs\.preflight\.result\s*==\s*['\"]success['\"]")


# ────────────────────────── 解析 ──────────────────────────


def normalize_keys(node):
    """YAML 1.1 把 `on:` / `off:` 读成布尔：键归一成字符串（否则 `on.…` 永远读不到）。"""
    if isinstance(node, dict):
        return {
            ("on" if key is True else "off" if key is False else key): normalize_keys(value)
            for key, value in node.items()
        }
    if isinstance(node, list):
        return [normalize_keys(item) for item in node]
    return node


def load_document(root: Path, rel: Path) -> tuple[dict | None, list[str]]:
    path = root / rel
    if not path.is_file():
        return None, [f"找不到 {rel}（被搬家/删除了？这条守门要跟着搬）"]
    try:
        document = load_yaml().safe_load(path.read_text(encoding="utf-8"))
    except Exception as error:  # noqa: BLE001 - 解析器的异常类型随版本变，这里只关心「没通过」
        first = str(error).splitlines()[0] if str(error) else repr(error)
        return None, [f"{rel} 解析失败：{first}"]
    if not isinstance(document, dict):
        return None, [f"{rel} 顶层不是映射（解析结果是 {type(document).__name__}）"]
    return normalize_keys(document), []


def needs_of(job: dict) -> list[str]:
    raw = job.get("needs")
    if raw is None:
        return []
    if isinstance(raw, str):
        return [raw]
    if isinstance(raw, list):
        return [str(item) for item in raw]
    return []


def effective_lines(text: str) -> list[str]:
    """`run:` 里真会执行的行（注释 / echo / printf / true / `:` / `set` 开头的行不算）。"""
    return [
        stripped
        for line in text.splitlines()
        if (stripped := line.strip()) and not stripped.startswith(NOOP_PREFIXES)
    ]


def truthy(value) -> bool:
    """`continue-on-error` 的取值是否「可能为真」（保守：认不出的写法都算真）。"""
    if value is None or value is False:
        return False
    return str(value).strip().lower() not in {"false", "0", "no", "off"}


# ────────────────────────── 判据 ──────────────────────────


def check_dispatch_default(root: Path = ROOT) -> list[str]:
    """dispatch 的 prerelease 默认值必须是 false（M163；实现从手写扫描换成真解析，M635）。"""
    document, problems = load_document(root, RELEASE_YML)
    if document is None:
        return problems
    node = document
    for key in DEFAULT_PATH:
        if not isinstance(node, dict) or key not in node:
            return [
                "release.yml 里读不到 "
                + ".".join(DEFAULT_PATH)
                + "：dispatch 的 prerelease 输入被搬走/改名/删了（默认值判据必须留在原处）"
            ]
        node = node[key]
    if node is not False and str(node).strip().strip("'\"").lower() != "false":
        return [
            f"release.yml 的 dispatch prerelease 默认值是 {node!r}，必须是 false"
            "（默认值一旦回 true，Actions 页面点一次的产物就是预发布）"
        ]
    return []


def required_problems(preflight: dict) -> list[str]:
    steps = [step for step in (preflight.get("steps") or []) if isinstance(step, dict)]
    runs = [(step, effective_lines(step.get("run") or "")) for step in steps]
    found: list[str] = []
    for label, fragment, wants_self_test in REQUIRED:
        hits = [(step, line) for step, lines in runs for line in lines if fragment in line]
        if not hits:
            found.append(
                f"preflight 里找不到「{label}」的实跑命令（{fragment}）：换成 echo / 删掉这条都算门没了"
            )
            continue
        # `any` 而不是 `all`（M635 r1 P2-1）：判据被拆成两个 step 时，只要其中一个带了 `if:` 就有一个入口
        # 能被关掉；`all` 会漏掉「自测无 if、全仓扫描 if: false」这种拆分形态（复审已复现）。
        if any("if" in step for step, _ in hits):
            found.append(f"preflight 的「{label}」有步骤带着 if:：条件一挂就能被跳过")
        if any(marker in line for _, line in hits for marker in SWALLOWED):
            found.append(f"preflight 的「{label}」用 `|| true` 之类吞掉了退出码：红了也是绿")
        if wants_self_test:
            if not any("--self-test" in line for _, line in hits):
                found.append(f"preflight 的「{label}」丢了 --self-test（判据自己坏了不会先红）")
            if not any("--self-test" not in line for _, line in hits):
                found.append(f"preflight 的「{label}」只跑 --self-test、没跑全仓（自测绿 ≠ 仓库绿）")
    return found


def check_preflight_structure(root: Path = ROOT) -> list[str]:
    """`preflight` 这道门还在、没被架空、真接在发布路径上（M635）。"""
    document, problems = load_document(root, RELEASE_YML)
    if document is None:
        return problems
    jobs = document.get("jobs") or {}
    preflight = jobs.get("preflight")
    if not isinstance(preflight, dict):
        return ["release.yml 里没有 preflight job：M626 装的发布前置门被删了（tag 推送又只剩 cargo build）"]

    found: list[str] = []
    for job_id in ("build", "release"):
        job = jobs.get(job_id)
        if not isinstance(job, dict):
            found.append(f"release.yml 里没有 {job_id} job（流水线结构被改动了，这条判据要跟着改）")
        elif "preflight" not in needs_of(job):
            found.append(
                f"jobs.{job_id}.needs 不含 preflight：前置门红了 {job_id} 照样起跑"
                "（阻断位 / 发布位的显式条件少了一个）"
            )

    release_job = jobs.get("release")
    condition = str((release_job or {}).get("if") or "")
    if isinstance(release_job, dict) and not RELEASE_IF.search(condition):
        found.append(
            "jobs.release.if 里没有 needs.preflight.result == 'success'："
            "release 的 if 以 always() 开头，前置门红了它照旧发版"
        )

    if "if" in preflight:
        found.append("preflight 带了 if:：条件能让这道门被跳过（门必须无条件跑）")
    if truthy(preflight.get("continue-on-error")):
        found.append("preflight 挂了 continue-on-error：判据红了会被吞掉")
    steps = [step for step in (preflight.get("steps") or []) if isinstance(step, dict)]
    if not steps:
        found.append("preflight 没有 steps：门在、判据不在")
    for index, step in enumerate(steps, 1):
        name = step.get("name") or f"第 {index} 步"
        if truthy(step.get("continue-on-error")):
            found.append(f"preflight 的「{name}」挂了 continue-on-error：判据红了不算红")

    found.extend(required_problems(preflight))
    return found


def check_wiring(root: Path = ROOT) -> list[str]:
    """守门自己必须接在某个 workflow 上，且那一处不许被 `if:` / `continue-on-error` 关掉（M635）。"""
    document, problems = load_document(root, GUARD_YML)
    if document is None:
        return problems
    job = (document.get("jobs") or {}).get("release-semantics")
    if not isinstance(job, dict):
        return ["release-guard.yml 里没有 release-semantics job：发布守门被搬走/改名了（这些断言没人跑）"]

    found: list[str] = []
    if "if" in job:
        found.append("release-semantics 带了 if:：条件能让整个发布守门被跳过")
    if truthy(job.get("continue-on-error")):
        found.append("release-semantics 挂了 continue-on-error：守门红了会被吞掉")
    steps = [step for step in (job.get("steps") or []) if isinstance(step, dict)]
    runs = [(step, effective_lines(step.get("run") or "")) for step in steps]
    for label, fragment, absent, reason in WIRING:
        hits = [
            (step, line)
            for step, lines in runs
            for line in lines
            if fragment in line and (absent is None or absent not in line)
        ]
        if not hits:
            found.append(f"release-guard.yml 里没有跑 `{fragment}` 的{label}步骤：{reason}")
            continue
        if any("if" in step for step, _ in hits):
            found.append(f"`{fragment}` 的{label}步骤带着 if:：条件一挂守门就被停用")
        # step 级 `continue-on-error` 是**最常见的降级手段**（M635 r1 P2-1 复现的假绿）：脚本红了，
        # 失败被吞、job 照绿。job 级在函数开头已判，这里必须逐条读命中 step 自己的键。
        if any(truthy(step.get("continue-on-error")) for step, _ in hits):
            found.append(f"`{fragment}` 的{label}步骤挂了 continue-on-error：守门红了会被吞掉（job 照样绿）")
        if any(marker in line for _, line in hits for marker in SWALLOWED):
            found.append(f"`{fragment}` 的{label}步骤用 `|| true` 之类吞码：守门红了也绿")
    return found


def check(root: Path = ROOT) -> list[str]:
    found = check_dispatch_default(root) + check_preflight_structure(root) + check_wiring(root)
    return list(dict.fromkeys(found))  # release.yml 解析失败时两条判据会报同一句，去重一次


# ────────────────────────── 入口 ──────────────────────────


def main(argv: list[str]) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(errors="backslashreplace")

    root = ROOT
    args = list(argv)
    if "--root" in args:
        index = args.index("--root")
        root = Path(args[index + 1]).resolve()
        del args[index : index + 2]
    if "--self-test" in args:
        from check_release_structure_mutations import self_test  # 自测已拆到同目录模块（本文件贴 400 行红线）

        return self_test()
    unknown = [arg for arg in args if arg not in ("-h", "--help")]
    if unknown:
        print(f"::error::不认识的参数：{unknown}", file=sys.stderr)
        return 2

    problems = check(root)
    for item in problems:
        print(f"::error::{item}", file=sys.stderr)
    if problems:
        print(f"发布前置门结构守门：{len(problems)} 条不通过", file=sys.stderr)
        return 1
    print("OK: preflight 在场、两个 needs 都含它、三步都在、没被架空、release-guard 有接入步")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
