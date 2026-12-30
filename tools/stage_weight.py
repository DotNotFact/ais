"""Stage one explicitly selected, pinned public safetensors file for inspection."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil
import sys

if __package__:
    from .discover import REPO, read_public
else:
    from discover import REPO, read_public


def resolve(repo, revision, filename, read=read_public):
    if not REPO.fullmatch(repo) or ".." in repo or not re.fullmatch("[a-f0-9]{40}", revision):
        raise ValueError("Нужны id репозитория и полный SHA ревизии")
    if not re.fullmatch(r"(?:[a-zA-Z0-9_][\w.-]*/)*[a-zA-Z0-9_][\w.+-]*\.safetensors", filename):
        raise ValueError("Только один файл safetensors из каталога")
    info = json.loads(read(f"https://huggingface.co/api/models/{repo}/revision/{revision}?blobs=true"))
    if info["sha"] != revision or info.get("gated") or info.get("private"):
        raise ValueError("Недоступная или изменённая ревизия")
    file = next((f for f in info["siblings"] if f["rfilename"] == filename), {})
    digest = file.get("lfs", {}).get("sha256", "")
    size = file.get("size")
    if not re.fullmatch("[a-f0-9]{64}", digest) or type(size) is not int or size <= 0:
        raise ValueError("Не подтверждены размер или SHA-256")
    return dict(repo=repo, revision=revision, filename=filename, sha256=digest, size=size,
                license=(info.get("cardData") or {}).get("license"))


def fetch(plan, data, approved, downloader=None):
    if not plan["license"] or plan["license"] in ("unknown","other") or plan["sha256"] != approved:
        raise ValueError("Сверьте лицензию и подтвердите точный SHA-256")
    if not data.is_dir():
        raise ValueError("Выберите существующий каталог данных")
    partial = (data / "partial" / plan["sha256"]).resolve()
    if not partial.is_relative_to(data.resolve()) or partial.exists():
        raise ValueError("Каталог уже занят или находится вне профиля")
    if shutil.disk_usage(data).free <= plan["size"]:
        raise ValueError("Недостаточно места")
    if downloader is None:
        from huggingface_hub import hf_hub_download
        downloader = hf_hub_download
    partial.mkdir(parents=True, exist_ok=False)
    path = Path(downloader(repo_id=plan["repo"], filename=plan["filename"],
                           revision=plan["revision"], token=False, local_dir=partial,
                           endpoint="https://huggingface.co"))
    if (path.resolve() != partial / plan["filename"] or path.stat().st_size != plan["size"]):
        raise ValueError("Ошибка пути или размера. Файл остаётся в partial")
    with path.open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != approved:
            raise ValueError("Ошибка SHA-256. Файл остаётся в partial")
    return path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repo")
    parser.add_argument("revision")
    parser.add_argument("filename")
    parser.add_argument("--data", type=Path)
    parser.add_argument("--accept-license-and-fetch", metavar="SHA256")
    args = parser.parse_args()
    try:
        plan = resolve(args.repo, args.revision, args.filename)
        if args.accept_license_and_fetch:
            if not args.data:
                parser.error("--data обязателен для загрузки")
            plan["verified_staging"] = str(fetch(plan, args.data, args.accept_license_and_fetch))
        print(json.dumps(plan, ensure_ascii=False, indent=2))
    except (ValueError, KeyError, TypeError, OSError, ImportError, RuntimeError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
