"""Plan one local model migration. Only the library stage() API can write."""
import argparse
from dataclasses import asdict, dataclass
import json
import os
from pathlib import Path, PureWindowsPath
import shutil
import stat
import tempfile

if __package__:
    from .portable_audit import WEIGHTS, checked, read_file, unique_json
else:
    from portable_audit import WEIGHTS, checked, read_file, unique_json


@dataclass(frozen=True)
class Plan:
    model: str
    path: str
    size: int
    sha256: str
    registry_sha256: str


def index_snapshot(profile):
    path = profile / "data/models.json"
    st = checked(path)
    if not stat.S_ISREG(st.st_mode) or st.st_nlink != 1:
        raise ValueError("invalid index")
    digest, text = read_file(path, st, text=True)
    data = unique_json(text)
    if not isinstance(data, dict) or not isinstance(data.get("roots"), dict) or not isinstance(data.get("models"), list):
        raise ValueError("invalid index")
    if not all(isinstance(value, str) for value in data["roots"].values()):
        raise ValueError("invalid root")
    seen = set()
    for entry in data["models"]:
        if (not isinstance(entry, dict)
                or not all(isinstance(entry.get(k), str) for k in ("id", "root", "path"))
                or not entry["id"].strip() or entry["id"].casefold() in seen
                or entry["root"] not in data["roots"]):
            raise ValueError("invalid entry")
        seen.add(entry["id"].casefold())
    return digest, data


def plan(profile, external, model):
    profile, external = profile.absolute(), external.absolute()
    if (profile == profile.parent or external == external.parent or profile.is_relative_to(external)
            or external.is_relative_to(profile) or not stat.S_ISDIR(checked(external).st_mode)):
        raise ValueError("separate roots required")
    digest, data = index_snapshot(profile)
    entry = next((row for row in data["models"] if row["id"] == model), None)
    if entry is None or Path(data["roots"][entry["root"]]) != external:
        raise ValueError("select registered external model")
    relative = PureWindowsPath(entry["path"])
    if (relative.anchor or relative.suffix.lower() not in WEIGHTS
            or any(part == ".." or ":" in part or part.endswith((" ", "."))
                   or PureWindowsPath(part).is_reserved() for part in relative.parts)):
        raise ValueError("unsafe model path")
    path = external.joinpath(*relative.parts)
    st = checked(path)
    if not stat.S_ISREG(st.st_mode) or not st.st_size or st.st_nlink != 1:
        raise ValueError("expected one nonempty regular file")
    sha256, _ = read_file(path, st)
    return Plan(model, relative.as_posix(), st.st_size, sha256, digest)


def check_copy(candidate, approved):
    st = checked(candidate)
    if (not stat.S_ISREG(st.st_mode) or st.st_nlink != 1 or st.st_size != approved.size
            or read_file(candidate, st)[0] != approved.sha256):
        raise ValueError("candidate verification failed")


def stage(profile, external, approved, probe):
    """For an exclusive registry writer. Caller supplies an approved plan and a trusted queue probe."""
    profile, external = profile.absolute(), external.absolute()
    if not callable(probe) or plan(profile, external, approved.model) != approved:
        raise ValueError("plan changed")
    digest, data = index_snapshot(profile)
    if digest != approved.registry_sha256:
        raise ValueError("index changed")
    target = profile / "models"
    key = "local-" + approved.sha256
    if key in data["roots"] and Path(data["roots"][key]) != target:
        raise ValueError("root conflict")
    target.mkdir(exist_ok=True)
    checked(target)
    if shutil.disk_usage(target).free <= approved.size:
        raise OSError("insufficient space")
    folder = Path(tempfile.mkdtemp(prefix="staging-", dir=target))
    source = external / approved.path
    candidate = folder / source.name
    checked(source)
    with source.open("rb") as src, candidate.open("xb") as dst:
        shutil.copyfileobj(src, dst)
        dst.flush()
        os.fsync(dst.fileno())
    check_copy(candidate, approved)
    if probe(candidate) is not True:
        raise ValueError("probe failed")
    check_copy(candidate, approved)
    ready = folder.with_name("verified-" + folder.name.removeprefix("staging-"))
    folder.rename(ready)
    selected = ready / candidate.name
    data["roots"][key] = target.as_posix()
    row = next(item for item in data["models"] if item["id"] == approved.model)
    row.update(root=key, path=selected.relative_to(target).as_posix())
    index = profile / "data/models.json"
    checked(index.parent)
    with tempfile.NamedTemporaryFile(mode="w", encoding="utf8", dir=index.parent,
                                     prefix="models-", suffix=".pending", delete=False) as out:
        json.dump(data, out, ensure_ascii=False, indent=2, allow_nan=False)
        out.flush()
        os.fsync(out.fileno())
    if index_snapshot(profile)[0] != digest:
        raise ValueError("index changed")
    os.replace(out.name, index)
    return selected


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profile", type=Path)
    parser.add_argument("external", type=Path)
    parser.add_argument("model")
    args = parser.parse_args()
    try:
        selected = plan(args.profile, args.external, args.model)
        print(json.dumps(asdict(selected), indent=2))
    except (ValueError, OSError, RecursionError):
        parser.error("Проверьте выбранный профиль, модель, внешний каталог и доступ к файлам.")


if __name__ == "__main__":
    main()
