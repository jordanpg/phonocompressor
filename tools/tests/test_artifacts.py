"""Tests for copying an experiment's gitignored files to the main checkout (synthetic data only)."""

import os
import subprocess

import pytest

from phono_harness.artifacts import belongs_to, keep

TOML = """
name = "exp7"
voice_id = "v"
models = ["m"]
cases_from = ["sample/library.json", "data/generated/ours-v3.json", "data/generated/exp7-user.json"]
cases_exclude = "data/generated/ours-v2.json"
"""


def git(cwd, *args):
    # A git hook that runs these tests exports GIT_DIR, which would point at the real repository.
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    ident = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.com",
        "-c",
        "core.hooksPath=/dev/null",
    ]
    subprocess.run(["git", "-C", str(cwd), *ident, *args], check=True, capture_output=True, env=env)


def put(root, path, text):
    p = root / path
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text, encoding="utf-8")


@pytest.fixture
def repo(tmp_path):
    """A main checkout and a worktree of it, laid out like this repo, with exp7's files."""
    main, tree = tmp_path / "main", tmp_path / "tree"
    main.mkdir()
    git(main, "init", "-q")
    put(main, ".gitignore", "/sample\n/data/generated/\n/tools/results/exp*.md\n")
    put(main, "tools/experiments/exp7.toml", TOML)
    git(main, "add", "-A")
    git(main, "commit", "-qm", "init")
    put(main, "sample/library.json", "[]")
    git(main, "worktree", "add", "-q", str(tree))
    (tree / "sample").symlink_to(main / "sample")
    put(tree, "data/generated/ours-v2.json", "v2")
    put(tree, "data/generated/ours-v3.json", "v3")
    put(tree, "data/generated/exp7-user.json", "user")
    put(tree, "data/generated/clips-exp7.tsv", "clips")
    put(tree, "data/generated/exp7-prototype/dp.py", "dp")
    put(tree, "data/generated/clips-exp70.tsv", "another experiment")
    put(tree, "data/generated/phono.bin", "built")
    put(tree, "tools/results/exp7.md", "report")
    return main, tree


KEPT = [
    "data/generated/clips-exp7.tsv",
    "data/generated/exp7-prototype/dp.py",
    "data/generated/exp7-user.json",
    "data/generated/ours-v2.json",
    "data/generated/ours-v3.json",
    "tools/results/exp7.md",
]


def files_in(root):
    dirs = [root / "data/generated", root / "tools/results"]
    return sorted(str(p.relative_to(root)) for d in dirs for p in d.rglob("*") if p.is_file())


def test_new_files_are_copied(repo):
    main, tree = repo
    result = keep("exp7", root=tree)
    assert result.copied == KEPT
    assert (result.same, result.differ, result.missing) == ([], [], [])
    assert files_in(main) == KEPT
    assert (main / "tools/results/exp7.md").read_text() == "report"


def test_a_second_run_changes_nothing(repo):
    main, tree = repo
    keep("exp7", root=tree)
    before = {p: (main / p).stat().st_mtime_ns for p in KEPT}
    result = keep("exp7", root=tree)
    assert (result.copied, result.same) == ([], KEPT)
    assert {p: (main / p).stat().st_mtime_ns for p in KEPT} == before


def test_a_differing_file_is_reported_and_left_alone(repo):
    main, tree = repo
    put(main, "tools/results/exp7.md", "older")  # same length would fool a size check
    put(main, "data/generated/ours-v3.json", "V3")
    result = keep("exp7", root=tree)
    assert result.differ == ["data/generated/ours-v3.json", "tools/results/exp7.md"]
    assert (main / "tools/results/exp7.md").read_text() == "older"
    assert (main / "data/generated/ours-v3.json").read_text() == "V3"
    # The rest is still kept: losing it with the worktree would be worse.
    assert result.copied == [p for p in KEPT if p not in result.differ]


def test_the_main_checkout_has_nothing_to_copy(repo):
    main, _ = repo
    assert keep("exp7", root=main) is None


def test_a_worktree_inside_the_main_checkout_works(repo):
    main, tree = repo
    nested = main / ".claude" / "worktrees" / "t"
    nested.parent.mkdir(parents=True)
    git(main, "worktree", "move", str(tree), str(nested))
    assert keep("exp7", root=nested).copied == KEPT


def test_case_files_found_nowhere_are_missing(repo):
    main, tree = repo
    (tree / "data/generated/ours-v2.json").unlink()
    (tree / "data/generated/ours-v3.json").unlink()
    put(main, "data/generated/ours-v3.json", "v3")  # already kept, e.g. by an earlier experiment
    assert keep("exp7", root=tree).missing == ["data/generated/ours-v2.json"]


def test_tracked_files_are_left_to_git(repo):
    main, tree = repo
    git(tree, "add", "-f", "tools/results/exp7.md")
    git(tree, "commit", "-qm", "track the report")
    assert "tools/results/exp7.md" not in keep("exp7", root=tree).copied
    assert not (main / "tools/results/exp7.md").exists()


def test_extra_files_can_be_named(repo):
    main, tree = repo
    put(tree, "data/generated/clips-all.tsv", "all")
    result = keep("exp7", ["data/generated/clips-all.tsv", "data/generated/nope.tsv"], root=tree)
    assert "data/generated/clips-all.tsv" in result.copied
    assert result.missing == ["data/generated/nope.tsv"]
    assert (main / "data/generated/clips-all.tsv").read_text() == "all"


def test_extra_files_outside_the_worktree_are_refused(repo, tmp_path):
    _, tree = repo
    put(tmp_path, "elsewhere.tsv", "x")
    with pytest.raises(SystemExit, match="outside"):
        keep("exp7", ["../elsewhere.tsv"], root=tree)


@pytest.mark.parametrize(
    ("path", "yes"),
    [
        ("clips-exp7.tsv", True),
        ("ours-exp7-jamo.json", True),
        ("exp7-prototype/best.json", True),
        ("clips-exp70.tsv", False),
        ("clips-myexp7.tsv", False),
        ("clips-exp6.tsv", False),
    ],
)
def test_belongs_to_matches_the_whole_name(path, yes):
    assert belongs_to("exp7", path) is yes
