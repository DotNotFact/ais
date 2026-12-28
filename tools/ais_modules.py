"""Inspect a trusted AIS data catalogue, then install one pinned module. Python 3.10+."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import sys
import urllib.parse
import urllib.request

MAX_CATALOG = 512 * 1024
MAX_MODULE = 16 * 1024 * 1024
ID = re.compile(r"[a-z0-9][a-z0-9_-]{0,62}")
DATA_PATH = re.compile(r"plugin\.json|(?:workflows/[a-z0-9][a-z0-9_-]{0,62}\.json|prompts/[a-z0-9][a-z0-9_-]{0,62}\.(?:txt|md))")
DEVICE = re.compile(r"(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:\..*)?", re.IGNORECASE)
SHA = re.compile("[a-f0-9]{64}")


class Invalid(ValueError):
    pass


def check(ok, message):
    if not ok:
        raise Invalid(message)


def unique_pairs(items):
    result = {}
    for key, value in items:
        check(key not in result, "Повторяющийся ключ JSON.")
        result[key] = value
    return result


def parse_json(raw):
    def invalid_number(_):
        raise Invalid("Не числовое значение в JSON.")
    return json.loads(raw.decode("utf-8"), object_pairs_hook=unique_pairs, parse_constant=invalid_number)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def plain(value):
    return isinstance(value, str) and 0 < len(value) <= 150 and value.isprintable() and value.strip() == value


def validate(catalog):
    check(isinstance(catalog, dict) and set(catalog) == {"schema", "modules"}
          and type(catalog["schema"]) is int and catalog["schema"] == 1, "Нужна схема каталога 1.")
    entries = catalog["modules"]
    check(isinstance(entries, list) and 0 < len(entries) <= 128, "Пустой или слишком большой каталог.")
    result = {}
    for entry in entries:
        check(isinstance(entry, dict) and set(entry) == {"id", "version", "title", "license", "files"},
              "Неизвестный формат модуля.")
        key = entry["id"]
        check(plain(key) and ID.fullmatch(key) and not DEVICE.fullmatch(key)
              and key not in result, "Недопустимый или повторный id.")
        check(all(plain(entry[field]) for field in ("version", "title", "license")),
              "Укажите версию, название и лицензию.")
        files = entry["files"]
        check(isinstance(files, dict) and "plugin.json" in files and len(files) <= 128, "Нет манифеста или много файлов.")
        size = 0
        for name, spec in files.items():
            check(DATA_PATH.fullmatch(name) and not DEVICE.fullmatch(name.split("/")[-1]), "Недопустимый путь модуля.")
            check(isinstance(spec, dict) and set(spec) == {"bytes", "sha256"}
                  and type(spec["bytes"]) is int and spec["bytes"] > 0
                  and isinstance(spec["sha256"], str) and SHA.fullmatch(spec["sha256"]), "Нужны размер и SHA-256.")
            size += spec["bytes"]
        check(size <= MAX_MODULE, "Модуль превышает лимит 16 МиБ.")
        result[key] = entry
    return result


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        raise Invalid("Перенаправления запрещены.")


def regular(path):
    info = path.lstat()
    check(not path.is_symlink() and not (getattr(info, "st_file_attributes", 0) & 0x400),
          "Ссылки, junction и reparse points не поддерживаются.")


def checked_chain(path):
    for ancestor in reversed(path.parents):
        regular(ancestor)
    regular(path)


def bounded(stream, limit):
    data = stream.read(limit + 1)
    check(len(data) <= limit, "Файл больше разрешённого размера.")
    return data


class Source:
    def __init__(self, location):
        check(location.isprintable(), "Некорректный источник.")
        url = urllib.parse.urlsplit(location)
        self.remote = url.scheme.lower() == "https"
        if self.remote:
            check(url.hostname and not url.username and not url.password and "@" not in url.netloc
                  and not url.query and not url.fragment and "\\" not in location
                  and url.path.endswith(".json"), "Нужен прямой HTTPS-адрес JSON без учётных данных.")
            self.location = location
        else:
            check(not url.scheme or (os.name == "nt" and Path(location).is_absolute()),
                  "Поддерживаются только локальный файл и HTTPS.")
            check(not location.startswith(("//", "\\\\")), "Сетевой путь не поддерживается.")
            self.location = Path(location).absolute()
            checked_chain(self.location)

    def read(self, name="", limit=MAX_CATALOG):
        # name is built only from the strict catalogue identifiers above.
        if self.remote:
            target = urllib.parse.urljoin(self.location, name) if name else self.location
            check(urllib.parse.urlsplit(target).netloc == urllib.parse.urlsplit(self.location).netloc,
                  "Смена источника запрещена.")
            with urllib.request.build_opener(NoRedirect()).open(target, timeout=30) as response:
                check(response.status == 200 and response.geturl() == target, "Непредвиденный ответ HTTPS.")
                return bounded(response, limit)
        path = self.location.parent / name if name else self.location
        checked_chain(path)
        check(path.is_file() and path.resolve().is_relative_to(self.location.parent.resolve()),
              "Ожидается локальный файл внутри каталога.")
        with path.open("rb") as stream:
            return bounded(stream, limit)


def payload(source, entry):
    data = {}
    for name, spec in entry["files"].items():
        raw = source.read(entry["id"] + "/" + name, spec["bytes"])
        check(len(raw) == spec["bytes"] and digest(raw) == spec["sha256"], "Размер или SHA-256 не совпадает.")
        check(b"\0" not in raw, "Обнаружены бинарные данные.")
        raw.decode("utf-8")
        if name.startswith("workflows/"):
            check(isinstance(parse_json(raw), dict), "Workflow должен быть объектом JSON.")
        data[name] = raw
    manifest = parse_json(data["plugin.json"])
    allowed = {"key", "version", "title", "label", "short", "sub", "note", "kind", "engine",
               "prompt", "workflow", "experimental"}
    check(isinstance(manifest, dict) and set(manifest) <= allowed, "Неизвестное поле рецепта или поле запуска кода.")
    check(manifest.get("key") == entry["id"] and manifest.get("version") == entry["version"]
          and manifest.get("title") == entry["title"], "Манифест не совпадает с каталогом.")
    for info in ("label", "short", "sub", "note"):
        check(info not in manifest or plain(manifest[info]), "Некорректное описание.")
    check(type(manifest.get("experimental", False)) is bool, "experimental должен быть boolean.")
    if "prompt" in manifest:
        check(isinstance(manifest["prompt"], str) and "prompts/" + manifest["prompt"] in data,
              "Промпт не входит в пакет.")
    if manifest.get("engine") == "none":
        check(manifest.get("kind") == "Text" and "workflow" not in manifest and "prompt" in manifest,
              "Для Text/none нужен текстовый шаблон.")
    else:
        check(manifest.get("engine") == "comfy" and manifest.get("kind") in ("Images", "Videos", "Audio")
              and isinstance(manifest.get("workflow"), str) and manifest["workflow"].startswith("workflows/")
              and manifest["workflow"] in data, "Нужен локальный граф ComfyUI из пакета.")
    return data


def destination(root, key):
    check(plain(key) and ID.fullmatch(key) and not DEVICE.fullmatch(key), "Недопустимый id.")
    check(root and not root.startswith(("//", "\\\\")), "Выберите локальный AiRoot.")
    path = Path(root)
    check(path.is_absolute() and ".." not in path.parts and path.parent != path, "Укажите абсолютный AiRoot, не корень диска.")
    checked_chain(path)
    check(path.is_dir(), "Сначала выберите существующий каталог данных AIS.")
    for part in ("data", "plugins"):
        path /= part
        if os.path.lexists(path):
            regular(path)
            check(path.is_dir(), "Ожидается папка.")
    if path.is_dir():
        check(all(p.name.casefold() != key.casefold() for p in path.iterdir()), "Модуль уже установлен. Замена запрещена.")
    return path / key


def install(source, entry, root):
    key = entry["id"]
    dest = destination(root, key)
    data = payload(source, entry)
    check(destination(root, key) == dest, "Папка изменилась во время загрузки.")
    for directory in (dest.parent.parent, dest.parent):
        directory.mkdir(exist_ok=True)
        regular(directory)
    dest.mkdir(exist_ok=False)
    created = []
    directories = []
    try:
        for folder in ("prompts", "workflows"):
            path = dest / folder
            path.mkdir()
            directories.append(path)
        # Expose the manifest last. Never replace existing files.
        for name in sorted(data, key=lambda p: p == "plugin.json"):
            path = dest / name
            checked_chain(path.parent)
            with path.open("xb") as stream:
                created.append(path)
                stream.write(data[name])
    except BaseException:
        for path in reversed(created):
            path.unlink(missing_ok=True)
        for directory in reversed(directories):
            directory.rmdir()
        dest.rmdir()
        raise
    print("Установлены данные:", dest)


def main(argv=None):
    cli = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    cli.add_argument("catalog", help="путь или HTTPS URL каталога")
    cli.add_argument("--install", metavar="ID")
    cli.add_argument("--root", help="абсолютный путь ранее выбранного хранилища AIS")
    cli.add_argument("--confirm", metavar="SHA256", help="SHA-256 просмотренной версии каталога")
    args = cli.parse_args(argv)
    source = Source(args.catalog)
    raw = source.read()
    entries = validate(parse_json(raw))
    print("Источник:", source.location)
    print("SHA-256 каталога:", digest(raw))
    for entry in entries.values():
        size = sum(f["bytes"] for f in entry["files"].values())
        print(entry["id"], entry["version"], entry["title"], entry["license"], f"{size} байт", sep=" | ")
    if args.install is None and args.confirm is None and args.root is None:
        return
    check(args.install in entries and args.root and args.confirm == digest(raw),
          "Для установки укажите --install ID, --root и --confirm с SHA-256 просмотренного каталога.")
    install(source, entries[args.install], args.root)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, RecursionError) as error:
        print(f"AIS: {error}", file=sys.stderr)
        raise SystemExit(1)
