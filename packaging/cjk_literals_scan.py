#!/usr/bin/env python3
"""CJK 字面量扫描 / 基线比对核心（M694 从 `check_cjk_literals.py` 抽出）。

`check_cjk_literals.py` 自己守 ≤400 行硬线，所以把与 CLI 无关的判据放这里：词法、`cfg(test)`
模块图、按树扫描、基线读写与只减不增的比对。这个模块**不**解析命令行，两个入口共用同一份判据：

- `python3 packaging/check_cjk_literals.py --tree presenter|core|all`
- `python3 packaging/check_cjk_literals.py --self-test`（脚手架在 `packaging/tests/`）

可扫的树与基线文件一一对应：

| 树 | 生产源码 | 基线 |
| --- | --- | --- |
| `presenter` | `crates/presenter/src/**` | `packaging/cjk_literals_baseline.txt` |
| `core` | `crates/core/src/**` | `packaging/cjk_literals_core_baseline.txt` |

基线一行一条：`相对路径<TAB>JSON 字符串`（JSON 转义让多行 / 含制表符的字面量也只占一行），排序写入。
"""

from __future__ import annotations

import json
import re
import sys
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

#: 每棵树的「生产源码目录」，键就是 `--tree` 的取值（`all` 由 CLI 展开成这里的每一项）。
SCAN_DIRS = {
    "presenter": "crates/presenter/src",
    "core": "crates/core/src",
}

#: 每棵树各自的基线文件（相对仓根）。core 单独一份：两条水位互不掩盖。
BASELINE_PATHS = {
    "presenter": "packaging/cjk_literals_baseline.txt",
    "core": "packaging/cjk_literals_core_baseline.txt",
}

TREES = tuple(SCAN_DIRS)

# 向后兼容：`packaging/tests/cjk_literals_selftest.py` 仍按 presenter 的单树常量导入。
SCAN_DIR = SCAN_DIRS["presenter"]
BASELINE = BASELINE_PATHS["presenter"]

TEST_ATTR = re.compile(r"#\[cfg\(\s*test\s*\)\]")
CFG_ALL_ATTR = re.compile(r"#\[cfg\(\s*all\(([^\]]*)\)\s*\)\]")
ATTR_PREFIX = re.compile(r"^(?P<attrs>(?:#\[[^\]]*\]\s*)+)(?P<rest>.*)$")
MOD_DECL = re.compile(r"^(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+([A-Za-z_]\w*)\s*;")
PATH_ATTR = re.compile(r'#\[path\s*=\s*"([^"]+)"\s*\]')


def is_cjk(ch: str) -> bool:
    """码位区间逐位抄自 `crates/i18n/src/bridge.rs::is_cjk` 与 `crates/presenter/tests/view_cjk.rs`。

    三处必须一起改：这边判「生产字面量」，`view_cjk.rs` 判「DTO 字段」，`bridge.rs` 判「界面回落」。
    """
    value = ord(ch)
    return 0x2E80 <= value <= 0x9FFF or 0xF900 <= value <= 0xFAFF or 0xFF00 <= value <= 0xFFEF


def lex_strings(text: str) -> tuple[str, list[tuple[int, int]], str]:
    """`(抹注释+抹字面量, 字面量区间, 抹注释但保留字面量)`；三份等长、索引对齐。

    第一份给花括号计数与 item 边界（字符串里的 `{` 不干扰）；第三份给属性 / `#[path]` 文本
    （属性里的路径是字符串，不能被抹掉）。
    """
    size = len(text)
    code = list(text)
    plain = list(text)
    literals: list[tuple[int, int]] = []
    index = 0
    while index < size:
        ch = text[index]
        if text.startswith("//", index):
            stop = text.find("\n", index)
            stop = size if stop < 0 else stop
            code[index:stop] = " " * (stop - index)
            plain[index:stop] = " " * (stop - index)
            index = stop
        elif text.startswith("/*", index):
            depth, stop = 1, index + 2
            while stop < size and depth:
                if text.startswith("/*", stop):
                    depth, stop = depth + 1, stop + 2
                elif text.startswith("*/", stop):
                    depth, stop = depth - 1, stop + 2
                else:
                    stop += 1
            code[index:stop] = " " * (stop - index)
            plain[index:stop] = " " * (stop - index)
            index = stop
        elif ch in "rb" and (raw := re.match(r'(?:b?r)(#*)"', text[index:index + 64])):
            close = '"' + raw.group(1)
            stop = text.find(close, index + len(raw.group(0)))
            stop = size if stop < 0 else stop + len(close)
            literals.append((index, stop))
            code[index:stop] = " " * (stop - index)
            index = stop
        elif ch == '"':
            stop = index + 1
            while stop < size and text[stop] != '"':
                stop += 2 if text[stop] == "\\" else 1
            stop = min(stop + 1, size)
            literals.append((index, stop))
            code[index:stop] = " " * (stop - index)
            index = stop
        elif ch == "'":
            if index + 1 < size and text[index + 1] == "\\":
                stop = text.find("'", index + 2)
                index = size if stop < 0 else stop + 1
            elif index + 2 < size and text[index + 2] == "'":
                index += 3
            else:  # 生命周期
                index += 1
        else:
            index += 1
    return "".join(code), literals, "".join(plain)


def test_attr_spans(no_comments: str) -> list[tuple[int, int]]:
    """`#[cfg(test)]` 与 `#[cfg(all(…test…))]` 属性的区间（`not(test)` 不算）。"""
    spans = [(match.start(), match.end()) for match in TEST_ATTR.finditer(no_comments)]
    for match in CFG_ALL_ATTR.finditer(no_comments):
        predicates = [part.strip() for part in match.group(1).split(",")]
        if "test" in predicates:
            spans.append((match.start(), match.end()))
    return sorted(spans)


def cfg_test_spans(bare: str, no_comments: str) -> list[tuple[int, int]]:
    """每个测试属性修饰的那个 item 的整段（含属性）。`bare` 已抹注释与字面量。"""
    size = len(bare)
    spans: list[tuple[int, int]] = []
    for start, end in test_attr_spans(no_comments):
        cursor = end
        while cursor < size and bare[cursor] in " \t\r\n":
            cursor += 1
        while bare.startswith("#[", cursor):  # 叠加属性：`#[cfg(test)] #[path = "…"] mod x;`
            depth = 0
            while cursor < size:
                if bare[cursor] == "[":
                    depth += 1
                elif bare[cursor] == "]":
                    depth -= 1
                    if depth == 0:
                        cursor += 1
                        break
                cursor += 1
            while cursor < size and bare[cursor] in " \t\r\n":
                cursor += 1
        while cursor < size and bare[cursor] not in "{;":
            cursor += 1
        if cursor >= size:
            spans.append((start, size))
        elif bare[cursor] == ";":
            spans.append((start, cursor + 1))
        else:
            depth = 0
            while cursor < size:
                if bare[cursor] == "{":
                    depth += 1
                elif bare[cursor] == "}":
                    depth -= 1
                    if depth == 0:
                        cursor += 1
                        break
                cursor += 1
            spans.append((start, cursor))
    return spans


def is_test_file(relative: Path) -> bool:
    """整份测试文件：`tests.rs` / `tests_*.rs` / `*_tests.rs` / 路径里有 `tests*` 目录。"""
    name = relative.name
    return (
        name == "tests.rs"
        or name.startswith("tests")
        or name.endswith("_tests.rs")
        or any("tests" in part for part in relative.parts[:-1])
    )


def module_decls(bare: str, no_comments: str) -> list[tuple[str, str]]:
    """`(紧贴的属性文本, 模块名)`：只收**文件顶层**的 `mod name;`（`{ … }` 内联模块由 item 判据处理）。

    按行扫：属性必须紧贴 item（中间只允许空行 / 注释）；多行属性不识别（今天一处都没有）。花括号
    深度取自 `bare`（字面量已抹掉），
    深度 >0 的 `mod x;` 是内联模块里的声明，**不能**按声明文件所在目录解析——漏掉这层会把
    `saves/tests.rs` 里 `mod tests { mod write; }` 误判成生产文件 `saves/write.rs`（r1 实测）。
    """
    decls: list[tuple[str, str]] = []
    pending: list[str] = []
    depth = 0
    for raw, line in zip(bare.splitlines(), no_comments.splitlines()):
        stripped = line.strip()
        if depth == 0:
            if stripped and not stripped.startswith("//"):
                match = ATTR_PREFIX.match(stripped)
                if match:
                    pending.append(match.group("attrs").strip())
                    stripped = match.group("rest").strip()
                if stripped:
                    declaration = MOD_DECL.match(stripped)
                    if declaration:
                        decls.append((" ".join(pending), declaration.group(1)))
                    pending = []
        depth += raw.count("{") - raw.count("}")
    return decls


def attrs_are_test_only(attrs: str) -> bool:
    """属性里有没有 `cfg(test)` / `cfg(all(…test…))`。"""
    return bool(test_attr_spans(attrs))


def resolve_mod_path(declaring: Path, name: str, attrs: str) -> Path | None:
    """`mod name;` 的目标文件（`#[path]` 优先，否则按 Rust 的模块目录规则找）。"""
    explicit = PATH_ATTR.search(attrs)
    if explicit:
        target = declaring.parent / explicit.group(1)
        return target.resolve() if target.is_file() else None
    # `foo.rs` 的子模块在 `foo/` 下；`mod.rs` / `lib.rs` / `main.rs` 是 crate 根，就在同目录。
    base = declaring.parent
    if declaring.name not in ("mod.rs", "lib.rs", "main.rs"):
        base = base / declaring.stem
    for candidate in (base / f"{name}.rs", base / name / "mod.rs"):
        if candidate.is_file():
            return candidate.resolve()
    return None


def test_only_files(tree: Path, files: list[Path]) -> set[Path]:
    """测试专用文件的闭包：文件名判据的种子 + `cfg(test)` 声明的目标（含递归子模块）。"""
    known = {path.resolve() for path in files}
    excluded = {path.resolve() for path in files if is_test_file(path.relative_to(tree))}
    parsed = {path.resolve(): lex_strings(path.read_text(encoding="utf-8")) for path in files}
    changed = True
    while changed:
        changed = False
        for path in files:
            current = path.resolve()
            bare, _, plain = parsed[current]
            for attrs, name in module_decls(bare, plain):
                if current not in excluded and not attrs_are_test_only(attrs):
                    continue
                target = resolve_mod_path(path, name, attrs)
                if target and target in known and target not in excluded:
                    excluded.add(target); changed = True
    return excluded


def scan_file(path: Path) -> list[str]:
    """一份源文件里生产代码的 CJK 字面量原文（按出现顺序）。"""
    text = path.read_text(encoding="utf-8")
    code, literals, plain = lex_strings(text)
    bare = list(code)
    for start, stop in literals:
        bare[start:stop] = " " * (stop - start)
    spans = cfg_test_spans("".join(bare), plain)
    return [
        text[start:stop]
        for start, stop in literals
        if not any(begin <= start < end for begin, end in spans)
        and any(is_cjk(ch) for ch in text[start:stop])
    ]


def scan(root: Path, tree: str = "presenter") -> Counter[tuple[str, str]]:
    """单棵树扫描：`(相对路径, 字面量原文)` 的多重集。`tree` 取 `SCAN_DIRS` 的键。"""
    if tree not in SCAN_DIRS:
        raise SystemExit(f"未知的树：{tree}（可选：{', '.join(TREES)}）")
    directory = root / SCAN_DIRS[tree]
    if not directory.is_dir():
        raise SystemExit(f"找不到被扫的树（{tree}）：{directory}")
    files = sorted(directory.rglob("*.rs"))
    excluded = test_only_files(directory, files)
    result: Counter[tuple[str, str]] = Counter()
    for path in files:
        if path.resolve() in excluded:
            continue
        relative = path.relative_to(root).as_posix()
        for literal in scan_file(path):
            result[(relative, literal)] += 1
    return result


def count_files(entries: Counter[tuple[str, str]]) -> int:
    """多重集里出现过字面量的源文件数。"""
    return len({name for name, _ in entries})


def load_baseline(path: Path) -> Counter[tuple[str, str]]:
    """读基线；坏行直接报错（坏基线等于假绿）。"""
    if not path.is_file():
        raise SystemExit(f"找不到基线：{path}（首次生成用 --init）")
    result: Counter[tuple[str, str]] = Counter()
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip():
            continue
        name, sep, payload = line.partition("\t")
        if not sep:
            raise SystemExit(f"{path}:{number} 不是 `路径<TAB>JSON` 形状：{line!r}")
        result[(name, json.loads(payload))] += 1
    return result


def write_baseline(path: Path, entries: Counter[tuple[str, str]]) -> None:
    lines = [
        f"{name}\t{json.dumps(literal, ensure_ascii=False)}"
        for (name, literal), count in sorted(entries.items())
        for _ in range(count)
    ]
    text = "\n".join(lines) + ("\n" if lines else "")
    path.write_text(text, encoding="utf-8", newline="\n")


def compare(current, baseline):
    """`(基线里没有的, 基线里已不存在的)`，均为多重集差。"""
    return current - baseline, baseline - current


def report(
    added: Counter[tuple[str, str]],
    label: str | None = None,
    stale_hint: bool = False,
    tree: str | None = None,
) -> None:
    where = f"[{label}] " if label else ""
    milestone = "M673 / M694（core）" if tree == "core" else "M673"
    print(
        f"FAIL：{where}{sum(added.values())} 条 CJK 字面量不在基线里（生产代码只许用 i18n key；"
        f"基线只能减不能增，见 {milestone}）",
        file=sys.stderr,
    )
    if stale_hint:
        print(
            f"baseline stale：{where}基线缺当前条目（新增了字面量，或基线文件里被删了一行）",
            file=sys.stderr,
        )
    for (name, literal), count in sorted(added.items()):
        for _ in range(count):
            print(f"  - {name}: {json.dumps(literal, ensure_ascii=False)}", file=sys.stderr)


def update_baseline(
    path: Path, baseline, current, label: str | None = None, tree: str | None = None
) -> bool:
    """基线只许缩：`current` 有基线之外的条目就拒绝；否则写入 `baseline ∩ current`。"""
    if not path.is_file():
        print(f"拒绝更新：基线不存在（{path}）；首次创建用 --init", file=sys.stderr)
        return False
    added = current - baseline
    if added:
        report(added, label, tree=tree)
        print("拒绝更新基线：先把上面的新增中文字面量改成 i18n key", file=sys.stderr)
        return False
    write_baseline(path, baseline & current)
    return True
