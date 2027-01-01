"""Offline inspection of an AIS storage root or an unpacked portable release."""
import argparse
from collections import Counter, defaultdict
import hashlib
import json
import os
from pathlib import Path, PureWindowsPath
import re
import shutil
import stat

WEIGHTS = {".safetensors", ".ckpt", ".gguf", ".onnx", ".pt", ".pth", ".ggml"}
PRIVATE = {"private", "library", "input", "users", "user", "projects", "profiles"}
TEMP = {"cache", ".cache", "__pycache__", "temp", "tmp", "scratch", "partial"}
REQUIRED = {"ais.exe", "LICENSE", "OFL.txt", "portable.txt"}
REPO = Path(__file__).absolute().parents[1]
LICENSES = {"LICENSE": REPO / "LICENSE", "OFL.txt": REPO / "crates/studio-ui/assets/fonts/OFL.txt"}
OPTIONAL = {"ais-ui.exe", "settings.json", "README.md"}
SECRET = re.compile(r"(token|secret|password|passwd|api[_-]?key|authorization|credential)", re.I)
TOKEN = re.compile(r"(?i)(?:bearer\s+\S+|(?:gh[pousr]_|github_pat_|hf_|sk-)[\w-]{12,}|"
                   r"-----BEGIN [\w ]*PRIVATE KEY-----|https?://[^/\s]+:[^/\s]+@)")


def checked(path):
    if ".." in path.parts:
        raise ValueError("parent")
    path = path.absolute()
    for part in (*reversed(path.parents), path):
        st = part.lstat()
        if stat.S_ISLNK(st.st_mode) or getattr(st, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
            raise ValueError("link")
    return st


def files(root, report, release=False):
    stack = [root]
    while stack:
        folder = stack.pop()
        try:
            checked(folder)
            entries = sorted(folder.iterdir())
        except (ValueError, OSError):
            report["errors"].append(dict(code="unreadable", path=folder.relative_to(root).as_posix()))
            continue
        for path in entries:
            name = path.relative_to(root).as_posix()
            try:
                st = checked(path)
            except ValueError:
                report["links"].append(name)
                continue
            except OSError:
                report["errors"].append(dict(code="unreadable", path=name))
                continue
            if release and (name not in REQUIRED | OPTIONAL or st.st_nlink != 1):
                report["errors"].append(dict(code="forbidden", path=name))
            elif stat.S_ISDIR(st.st_mode) and not release:
                stack.append(path)
            elif stat.S_ISREG(st.st_mode):
                yield name, st
            else:
                report["errors"].append(dict(code="special", path=name))


def signature(st):
    return st.st_dev, st.st_ino, st.st_size, st.st_mtime_ns


def read_file(path, expected, text=False):
    if signature(checked(path)) != signature(expected):
        raise ValueError("changed")
    digest = hashlib.sha256()
    data = bytearray()
    with path.open("rb") as stream:
        if signature(os.fstat(stream.fileno())) != signature(expected):
            raise ValueError("changed")
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
            if text:
                data.extend(block)
        if signature(os.fstat(stream.fileno())) != signature(expected):
            raise ValueError("changed")
    if signature(checked(path)) != signature(expected):
        raise ValueError("changed")
    return digest.hexdigest(), data.decode("utf-8-sig")


def category(name):
    p = Path(name.casefold())
    parents = set(p.parts[:-1])
    if parents & TEMP:
        return "temporary"
    if parents & {"output", "outputs", "renders", "runs"}:
        return "output"
    if parents & PRIVATE or any(part.startswith(".") for part in parents):
        return "personal"
    if p.suffix in WEIGHTS:
        return "weights"
    if "models" in parents:
        return "unknown"
    if p.parts[0].startswith(("comfyui", "blender", "tts-", "ollama")) or "engines" in parents:
        return "engines"
    if "data" in parents or p.name == "settings.json":
        return "personal"
    return "unknown"


def inventory(root, report):
    sizes = Counter()
    groups = defaultdict(list)
    unique = {}
    weight_ids = set()
    report.update(free_bytes=shutil.disk_usage(root).free, bytes=sizes, hardlinks=[],
                  unknown=[], duplicates=[], external_weights=[])
    for name, st in files(root, report):
        kind = category(name)
        sizes[kind] += st.st_size
        if kind == "unknown":
            report["unknown"].append(name)
        key = (st.st_dev, st.st_ino)
        if st.st_ino and key in unique:
            report["hardlinks"].append([unique[key], name])
        else:
            unique[key] = name
        # A non-weight alias can be the first path in hardlinks.
        if kind == "weights" and (not st.st_ino or key not in weight_ids):
            report["external_weights"].append(dict(path=name, bytes=st.st_size))
            groups[st.st_size].append((name, st))
            weight_ids.add(key)
    for size, candidates in groups.items():
        if len(candidates) < 2:
            continue
        by_hash = defaultdict(list)
        for name, st in candidates:
            try:
                digest, _ = read_file(root / name, st)
                by_hash[digest].append(name)
            except (OSError, ValueError):
                report["errors"].append(dict(code="unverified", path=name))
        for digest, paths in by_hash.items():
            if len(paths) > 1:
                report["duplicates"].append(dict(sha256=digest, bytes=size, paths=paths))


def unique_json(text):
    def pairs(items):
        result = dict(items)
        if len(result) != len(items):
            raise ValueError("duplicate key")
        return result

    def invalid(_):
        raise ValueError("invalid number")

    return json.loads(text, object_pairs_hook=pairs, parse_constant=invalid)


def unsafe(value):
    if isinstance(value, dict):
        return any(SECRET.search(k) or unsafe(k) or unsafe(v) for k, v in value.items())
    if isinstance(value, list):
        return any(unsafe(v) for v in value)
    if isinstance(value, str):
        path = PureWindowsPath(value.strip())
        return bool(path.anchor or ".." in path.parts or TOKEN.search(value))
    return False


def release(root, manifest, report):
    st = checked(manifest)
    if not stat.S_ISREG(st.st_mode) or manifest.absolute().is_relative_to(root):
        raise ValueError("manifest")
    pins = unique_json(read_file(manifest, st, text=True)[1])
    if not isinstance(pins, dict) or not pins.keys() <= REQUIRED | OPTIONAL or not all(
            isinstance(v, str) and re.fullmatch("[a-f0-9]{64}", v) for v in pins.values()):
        raise ValueError("manifest")
    seen = set()
    for name, st in files(root, report, release=True):
        seen.add(name)
        if name not in pins:
            report["errors"].append(dict(code="extra", path=name))
            continue
        try:
            digest, content = read_file(root / name, st, text=not name.endswith(".exe"))
            if digest != pins[name]:
                report["errors"].append(dict(code="digest", path=name))
            if name in LICENSES:
                reference = LICENSES[name]
                expected = read_file(reference, checked(reference), text=True)[1]
                if content.splitlines() != expected.splitlines():
                    report["errors"].append(dict(code="license", path=name))
            elif name == "settings.json":
                config = unique_json(content)
                if not isinstance(config, dict) or unsafe(config):
                    raise ValueError("config")
            elif TOKEN.search(content) or (name == "portable.txt" and content.strip()):
                raise ValueError("content")
            if name != "portable.txt" and (not st.st_size or (not name.endswith(".exe") and not content.strip())):
                raise ValueError("empty")
        except (ValueError, OSError, RecursionError):
            report["errors"].append(dict(code="config" if name == "settings.json" else "content", path=name))
    for name in sorted((REQUIRED | pins.keys()) - seen):
        report["errors"].append(dict(code="missing", path=name))
    for name in report["links"]:
        report["errors"].append(dict(code="link", path=name))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="mode", required=True)
    plan = modes.add_parser("inventory")
    plan.add_argument("root", type=Path)
    plan.add_argument("--destination", type=Path, help="existing directory for free-space check")
    package = modes.add_parser("release")
    package.add_argument("root", type=Path)
    package.add_argument("manifest", type=Path)
    args = parser.parse_args()
    report = dict(mode=args.mode, errors=[], links=[])
    try:
        root = args.root.absolute()
        if not stat.S_ISDIR(checked(root).st_mode) or root == root.parent:
            raise ValueError("root")
        if args.mode == "inventory":
            if args.destination is not None:
                if not stat.S_ISDIR(checked(args.destination).st_mode):
                    raise ValueError("destination")
                report["destination_free_bytes"] = shutil.disk_usage(args.destination).free
            inventory(root, report)
        else:
            release(root, args.manifest, report)
    except (ValueError, OSError, RecursionError):
        print(json.dumps({"errors": [{"code": "invalid_input"}]}))
        return 2
    print(json.dumps(report, indent=2))
    return int(bool(report["errors"]))


if __name__ == "__main__":
    raise SystemExit(main())
