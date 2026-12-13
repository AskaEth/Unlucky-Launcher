#!/usr/bin/env python3
"""发布后回验守门（M626 / CI-02）：发布流水线必须**自己证明**结果，且不许降级。

## 为什么需要它

`release-publish.yml` 里 `gh release create/edit` 返回 0 只说明命令没报错——标记落没落对、资产齐不齐、
`releases/latest` 真指没指向本次，此前**全靠人回看**（M610 CI-02：「latest 真指向本次」靠人）。
发布侧末尾因此多了一步「发布后回验」；本守门保证那一步**在、且没被偷偷关掉**。

## 两层判据

**A. 结构**（读 `release-publish.yml` 的**可执行内容**，整行注释不算；口径与
`check_release_semantics.py` 的 `executable_text` 同一份，直接 import 不复制）：

1. `gh release view` **且** `--json isPrerelease,assets`：一次回读标记与资产清单。
2. 回拉 `releases/latest/download/manifest.json`：latest 指向本次靠真实回拉，不靠人。
3. 期望值只用 `packaging/release_marker.py --emit-bash` 吐的 `$final_prerelease`：不在 workflow 里
   另写一套 case（那是第二份真相，`check_release_semantics.py` 第 3 条同样禁这个形态）。
4. 回拉到的清单用 `sign_manifest.py --verify-pinned` 验签：客户端怎么验，发布侧就怎么验。
5. **不许降级**：可执行内容里不许出现 `::warning::` 或 `continue-on-error`——回验失败必须红。

**B. 形状**（M626 r1 P1 的教训）：把 workflow 里 `version_of()` 那一整段**原样抽出来**真跑：

- 用 `packaging/make_manifest.py` **真生成**的清单 ⇒ 必须读出 `releases[0].version`（`0.2.6`）；
- 把清单改成「顶层 `version`、没有 `releases`」的形状 ⇒ 必须**红**（不许静默吐空串/None）。

r1 的假绿有两层原因，都在这一条里堵住：① workflow 读错键（顶层 `version` vs `releases[0].version`）；
② 重放夹具**手写**了一个错形状的 `manifest.json`，于是「读错键」在本地全绿。所以这里必须是
**真 make_manifest 产物**，不许手写清单。

    python3 packaging/check_publish_verify.py             # 真判据（CI：release-guard.yml）
    python3 packaging/check_publish_verify.py --self-test # 结构 5 条 + 形状回退各注入一次，必须红
"""

from __future__ import annotations

import hashlib
import json
import os
import subprocess
import sys
import tempfile
import textwrap
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))  # 与语义守门共用 `executable_text` / `find_bash`，不复制第二份口径

from check_release_semantics import executable_text, find_bash  # noqa: E402

ROOT = HERE.parent
PUBLISH_YML = Path(".github/workflows/release-publish.yml")

#: (必须在可执行内容里出现的片段, 缺了说明什么坏了)。
REQUIRED = (
    ("gh release view", "不回读 Release：标记与资产清单没人验"),
    ("--json isPrerelease,assets", "没有一次取 isPrerelease + assets（M610 CI-02 点名的那条）"),
    ("releases/latest/download", "不回拉 releases/latest 清单：「latest 真指向本次」仍靠人"),
    ("$final_prerelease", "回验期望值没从 release_marker.py 的表里取（自己写 case = 第二份真相）"),
    ("sign_manifest.py --verify-pinned", "回拉到的清单没验签（客户端会验，发布侧该先验）"),
)

#: (不许出现在可执行内容里的片段, 为什么) —— 降级成 warning / 吞掉失败，等于这条回验不存在。
FORBIDDEN = (
    ("::warning::", "回验失败必须红，不许降级成 warning"),
    ("continue-on-error", "回验不许 continue-on-error（失败会被吞掉）"),
)

#: `version_of()` 的起止形态（workflow 里最后一行以 `"$1"; }` 收尾）。
VERSION_OF_HEAD = "version_of() {"
VERSION_OF_TAIL = '"$1"; }'

#: 形状判据用的参考版本（清单里是归一化后的 semver，没有 `v`）。
REFERENCE_VERSION = "0.2.6"


def problems(live: str) -> list[str]:
    """可执行内容 → 结构问题清单（空 = 这条回验在、且没降级）。"""
    found = [reason for token, reason in REQUIRED if token not in live]
    found += [reason for token, reason in FORBIDDEN if token in live]
    return found


def live_text(root: Path = ROOT) -> str:
    return executable_text((root / PUBLISH_YML).read_text(encoding="utf-8"))


def version_of_snippet(text: str) -> str | None:
    """把 workflow 里 `version_of()` 那一整段**原样**抽出来（含 YAML 缩进；供真跑）。"""
    lines = text.splitlines()
    for start, line in enumerate(lines):
        if line.strip().startswith(VERSION_OF_HEAD):
            for end in range(start, len(lines)):
                if lines[end].strip().endswith(VERSION_OF_TAIL):
                    return "\n".join(lines[start : end + 1])
    return None


def generated_manifest(directory: Path, version: str) -> Path:
    """用**真** `make_manifest.py` 生成清单（r1 的假绿就是手写 JSON，这里不许再手写清单）。"""
    dist = directory / f"dist-{version}"
    dist.mkdir(parents=True)
    asset = dist / f"unlucky-launcher_{version}_windows_x64.exe"
    asset.write_bytes(b"MZ-m626-replay")
    digest = hashlib.sha256(asset.read_bytes()).hexdigest()
    (dist / "SHA256SUMS.txt").write_text(f"{digest}  {asset.name}\n", encoding="utf-8")
    manifest = dist / "manifest.json"
    proc = subprocess.run(
        [
            sys.executable,
            str(HERE / "make_manifest.py"),
            "--dist",
            str(dist),
            "--version",
            f"v{version}",
            "--channel",
            "stable",
            "--asset-base-url",
            f"https://example.invalid/v{version}",
            "--released-at",
            "2026-01-01T00:00:00Z",
            "--out",
            str(manifest),
        ],
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    if proc.returncode != 0:
        raise SystemExit(f"::error::形状判据自己坏了：make_manifest.py 生成清单失败：{proc.stderr.strip()}")
    return manifest


def run_version_of(snippet: str, manifest: Path, bash: str) -> subprocess.CompletedProcess:
    """在 bash 里执行那段 `version_of()`，对给定清单调用一次。

    workflow 里写的是 `python3`，本机 Windows 只有 `python`：只把**解释器名**换成本进程的
    `sys.executable`（与 `check_release_semantics.BASH_ROUNDTRIP` 传 `$PYTHON` 同一手法），
    提取逻辑一字不动。
    """
    interpreter = '"' + sys.executable.replace("\\", "/") + '"'
    # YAML 块标量的缩进在 `run:` 执行时会被去掉，这里要对齐同一形态（否则 python 的 `-c` 收到
    # 每行 10 个空格 ⇒ `IndentationError`）。
    script = textwrap.dedent(snippet).replace("python3", interpreter)
    script += f'\nversion_of "{manifest.as_posix()}"\n'
    return subprocess.run(
        [bash, "-c", script],
        capture_output=True,
        text=True,
        encoding="utf-8",
        env={**os.environ, "PYTHONIOENCODING": "utf-8"},
    )


def shape_problems(text: str) -> list[str]:
    """真清单必须读得出版本；错形状必须红（M626 r1 P1 的两层原因各堵一处）。"""
    snippet = version_of_snippet(text)
    if snippet is None:
        return ["release-publish.yml 里找不到 version_of() 那段：回验的版本提取被搬走了（形状判据失去落点）"]
    bash = find_bash()
    if bash is None:
        return ["找不到 bash：形状判据要真跑 workflow 里那段 version_of()，不能跳过"]

    found: list[str] = []
    with tempfile.TemporaryDirectory(prefix="ull-publish-verify-") as tmp:
        real = generated_manifest(Path(tmp), REFERENCE_VERSION)
        ok = run_version_of(snippet, real, bash)
        if ok.returncode != 0 or ok.stdout.strip() != REFERENCE_VERSION:
            found.append(
                "version_of 读不出真清单（make_manifest.py 生成）的版本："
                f"rc={ok.returncode}，stdout={ok.stdout.strip()!r}，stderr={ok.stderr.strip()!r}"
                "——真清单的形状是 `releases[0].version`"
            )
        wrong = Path(tmp) / "wrong-shape.json"
        wrong.write_text(json.dumps({"channel": "stable", "version": REFERENCE_VERSION}), encoding="utf-8")
        bad = run_version_of(snippet, wrong, bash)
        if bad.returncode == 0:
            found.append(
                "version_of 对「缺 releases[0].version」的清单静默成功（"
                f"stdout={bad.stdout.strip()!r}）：形状判据不成立，回验会拿空值/错值去比"
            )
    return found


#: 结构变异自测：每条都把「回验」弄坏一种，守门必须逐条红（抓不住 = 守门是装饰品）。
MUTATIONS = (
    ("不回读 Release", lambda s: s.replace("gh release view", "gh release list")),
    ("latest 回拉地址改错", lambda s: s.replace("releases/latest/download", "releases/latest-x/download")),
    ("回验期望值写死", lambda s: s.replace("$final_prerelease", "false")),
    ("不验签", lambda s: s.replace("sign_manifest.py --verify-pinned", "sign_manifest.py --self-test")),
    ("降级成 warning", lambda s: s + '\n          echo "::warning::回验没过"\n'),
)


def self_test() -> int:
    text = (ROOT / PUBLISH_YML).read_text(encoding="utf-8")
    baseline = executable_text(text)
    baseline_shape = shape_problems(text)
    if found := problems(baseline) + baseline_shape:
        for item in found:
            print(f"::error::变异自测的基线本该是绿的：{item}", file=sys.stderr)
        return 1
    print("OK: 基线绿（回验在、没降级；真清单读得到 releases[0].version，错形状会红）")

    failures = 0
    for label, mutate in MUTATIONS:
        injected = mutate(baseline)
        if injected == baseline:
            print(f"::error::变异自测自身失效：「{label}」没改动任何内容（片段被搬走了？）", file=sys.stderr)
            failures += 1
        elif not problems(injected):
            print(f"::error::变异自测失败：注入「{label}」后守门仍然绿（它抓不住这种回退）", file=sys.stderr)
            failures += 1
        else:
            print(f"OK: 注入「{label}」→ 守门红")

    # 形状变异：把提取改回「顶层 version」（M626 r1 P1 的原形）⇒ 形状判据必须红。
    buggy = text.replace(
        'releases = doc.get("releases")', 'releases = [{"version": doc.get("version")}]'
    )
    if buggy == text:
        print("::error::变异自测自身失效：找不到 version_of 里的 `releases = doc.get(\"releases\")`", file=sys.stderr)
        failures += 1
    elif not shape_problems(buggy):
        print("::error::变异自测失败：把 version_of 改回读顶层 version 后形状判据仍然绿", file=sys.stderr)
        failures += 1
    else:
        print("OK: 注入「version_of 改回读顶层 version」→ 形状判据红")

    if failures:
        return 1
    print(f"OK: 结构变异 {len(MUTATIONS)} 项 + 形状变异 1 项全部被抓红，基线绿")
    return 0


def main(argv: list[str]) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(errors="backslashreplace")

    unknown = [arg for arg in argv if arg not in ("-h", "--help", "--self-test")]
    if unknown:
        print(f"::error::不认识的参数：{unknown}", file=sys.stderr)
        return 2
    if "--self-test" in argv:
        return self_test()

    found = problems(live_text()) + shape_problems((ROOT / PUBLISH_YML).read_text(encoding="utf-8"))
    for item in found:
        print(f"::error::{item}", file=sys.stderr)
    if found:
        print(f"发布后回验守门：{len(found)} 条不通过", file=sys.stderr)
        return 1
    print("OK: 发布后回验在、fail-closed（标记 / 资产 / latest 清单 / 验签），且 version_of 读的是 releases[0].version")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
