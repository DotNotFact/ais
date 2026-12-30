"""Read the three AIS plans and verify a local handoff against the current Git tree."""
import argparse
import json
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
PLANS = ("PRODUCTION-PLAN.md", "COURSE-PILOT.md", "HARNESS-CHECKS.md")


def criteria(root):
    entries = {}
    for plan in PLANS:
        source = "docs/" + plan
        for line_no, line in enumerate((root / source).read_text("utf-8-sig").splitlines(), 1):
            match = re.match(r"^\|\s*([A-Z]\d\d)\s*\|\s*(.+?)\s*\|\s*(.+?)\s*\|\s*$", line)
            if match:
                key, objective, check = match.groups()
            elif match := re.match(r"^- ([A-Z]\d\d)\. (.+)", line):
                key, objective = match.groups()
                check = objective
            else:
                continue
            if key in entries:
                raise ValueError(f"duplicate criterion {key}")
            entries[key] = dict(source=f"{source}:{line_no}", objective=objective, check=check)
    return entries


def git(root, *args):
    result = subprocess.run(["git", *args], cwd=root, capture_output=True, timeout=15, check=False)
    if result.returncode:
        raise ValueError("cannot verify Git " + args[0])
    return result.stdout.decode("utf-8", errors="replace").strip()


def evidence(root, revision, artifact):
    if not re.fullmatch(r"[a-f0-9]{7,40}", revision):
        raise ValueError("invalid commit")
    path = PurePosixPath(artifact)
    if (not re.fullmatch(r"[a-zA-Z0-9_./-]+", artifact) or path.is_absolute()
            or ".." in path.parts or path.as_posix() != artifact):
        raise ValueError("invalid artifact")
    sha = git(root, "rev-parse", "--verify", revision + "^{commit}")
    git(root, "merge-base", "--is-ancestor", sha, "HEAD")
    def tracked_blob(commit):
        entry = git(root, "ls-tree", "-z", commit, "--", artifact)
        meta, _, name = entry.partition("\t")
        if name != artifact + "\0" or not meta.startswith(("100644 blob ", "100755 blob ")):
            raise ValueError(f"expected tracked file: {artifact}")
        return meta.split()[-1]

    local = root / path
    if local.is_symlink() or not local.is_file():
        raise ValueError(f"missing regular file: {artifact}")
    git(root, "ls-files", "--error-unmatch", "--", artifact)
    return dict(commit=sha, artifact=artifact,
                recordedBlob=tracked_blob(sha), headBlob=tracked_blob("HEAD"),
                localChanges=bool(git(root, "status", "--porcelain", "--", artifact)))


def report(root, state, active=None):
    rows = criteria(root)
    head = git(root, "rev-parse", "HEAD")
    if not isinstance(state, list):
        raise ValueError("handoff must be an array")
    for number, item in enumerate(state, 1):
        if not (isinstance(item, list) and len(item) == 4 and all(isinstance(s, str) for s in item)):
            raise ValueError(f"invalid handoff row {number}")
        key, rev, path, step = item
        if key not in rows or "evidence" in rows[key] or not step.strip():
            raise ValueError(f"invalid handoff row {key}")
        rows[key].update(evidence=evidence(root, rev, path), next=step)
    if active and active not in rows:
        raise ValueError("unknown criterion")
    for row in rows.values():
        row.setdefault("next", row["check"])
    branch = git(root, "branch", "--show-current")
    dirty = bool(git(root, "status", "--porcelain"))
    if head != git(root, "rev-parse", "HEAD"):
        raise ValueError("HEAD changed while reading")
    return dict(head=head, branch=branch, dirty=dirty, upstream="not_checked",
                total=len(rows), active=active,
                tasks={active: rows[active]} if active else rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--task")
    args = parser.parse_args()
    state = json.loads((ROOT / "docs/handoff.json").read_text("utf-8-sig"))
    print(json.dumps(report(ROOT, state, args.task), ensure_ascii=False, indent=2))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.TimeoutExpired) as exc:
        sys.exit(f"handoff: {exc}")
