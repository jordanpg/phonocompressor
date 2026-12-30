"""Keep an experiment's gitignored files when its worktree is deleted.

Case files, exported answers, clips files and reports hold sample text, so they can't be committed
(the repo is public). They are written per worktree and would be lost with it, so `keep` copies
them to the main checkout, at the same paths. The harness cache (audio, transcripts) needs no
copy: every worktree links to the main checkout's.
"""

from __future__ import annotations

import filecmp
import os
import re
import shutil
import subprocess
import tomllib
from dataclasses import dataclass, field
from pathlib import Path

from .cache import REPO_ROOT

GENERATED = "data/generated"
RESULTS = "tools/results"


@dataclass
class Kept:
    """What `keep` did, as paths relative to the repo root."""

    main: Path
    copied: list[str] = field(default_factory=list)
    same: list[str] = field(default_factory=list)
    differ: list[str] = field(default_factory=list)  # left alone in the main checkout
    missing: list[str] = field(default_factory=list)  # named, but in neither checkout


def _git(root: Path, *args: str) -> str:
    # In a git hook, GIT_DIR and friends would override -C.
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    out = subprocess.run(
        ["git", "-C", str(root), *args], check=True, capture_output=True, text=True, env=env
    )
    return out.stdout


def main_checkout(root: Path) -> Path:
    """The main checkout of the repository `root` is a checkout of: it holds the shared `.git`."""
    common = Path(_git(root, "rev-parse", "--path-format=absolute", "--git-common-dir").strip())
    if common.name != ".git":
        raise SystemExit(f"{root}: a bare repository has no main checkout to copy to")
    return common.parent.resolve()


def belongs_to(exp: str, path: str) -> bool:
    """Whether a file under data/generated/ is named after the experiment (`clips-exp7.tsv`,
    `exp7-user.json`, anything in `exp7-prototype/`), and not after another (`exp70`)."""
    return re.search(rf"(?<![A-Za-z0-9]){re.escape(exp)}(?![0-9])", path) is not None


def _as_list(value: str | list[str]) -> list[str]:
    return [value] if isinstance(value, str) else list(value)


def _candidates(exp: str, root: Path) -> tuple[set[str], set[str]]:
    """The experiment's files: those its definition names, and those found by name."""
    toml = root / "tools" / "experiments" / f"{exp}.toml"
    if not toml.exists():
        raise SystemExit(f"no experiment {exp}: {toml} doesn't exist")
    data = tomllib.loads(toml.read_text(encoding="utf-8"))
    named = {p for k in ("cases_from", "cases_exclude") for p in _as_list(data.get(k, []))}
    paths = (p for p in (root / GENERATED).rglob("*") if p.is_file())
    found = {
        p.relative_to(root).as_posix()
        for p in paths
        if "__pycache__" not in p.parts
        and belongs_to(exp, p.relative_to(root / GENERATED).as_posix())
    }
    report = f"{RESULTS}/{exp}.md"
    if (root / report).exists():
        found.add(report)
    return named, found


def _inside(root: Path, path: str) -> str:
    """`path` relative to `root`, without `..`; refuses one that leaves it."""
    rel = os.path.relpath(os.path.normpath(root / path), root)
    if rel == ".." or rel.startswith("../"):
        raise SystemExit(f"{path} is outside {root}")
    return rel


def keep(exp: str, extra: list[str] | tuple[str, ...] = (), root: Path = REPO_ROOT) -> Kept | None:
    """Copy the experiment's gitignored files from the worktree at `root` to the main checkout.

    `extra` names files that neither the definition nor their own name ties to the experiment
    (paths relative to the repo root). A file that differs from the main checkout's is never
    overwritten; the others are still copied. Returns None in the main checkout itself."""
    root = root.resolve()
    main = main_checkout(root)
    if main == root:
        return None
    named, found = _candidates(exp, root)
    named = {_inside(root, p) for p in [*named, *extra]}

    result = Kept(main)
    # A path that leaves the worktree through a symlink (sample/) isn't lost with it.
    present = sorted(
        p
        for p in named | found
        if (root / p).exists() and (root / p).resolve().is_relative_to(root)
    )
    result.missing = sorted(p for p in named if not (root / p).exists() and not (main / p).exists())
    tracked = set(_git(root, "ls-files", "-z", "--", *present).split("\0")) if present else set()
    for p in present:
        src, dst = root / p, main / p
        if p in tracked:
            continue
        if not dst.exists():
            dst.parent.mkdir(parents=True, exist_ok=True)
            # Through a temporary name, so an interrupted copy can't pass for a differing file.
            tmp = dst.with_name(dst.name + ".tmp")
            shutil.copy2(src, tmp)
            tmp.replace(dst)
            result.copied.append(p)
        elif filecmp.cmp(src, dst, shallow=False):
            result.same.append(p)
        else:
            result.differ.append(p)
    return result
