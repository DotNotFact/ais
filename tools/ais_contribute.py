"""Small, explicit GitHub contribution steps for AIS. Python 3.10+ and git + gh."""
from __future__ import annotations

import argparse
import json
import os
from pathlib import Path, PureWindowsPath
import re
import subprocess
import sys

UPSTREAM = "DotNotFact/ais"
LOGIN = re.compile(r"[A-Za-z0-9](?:[A-Za-z0-9-]{0,37}[A-Za-z0-9])?")
ORIGIN = re.compile(r"(?:https://github\.com/|git@github\.com:)([\w-]+)/ais(?:\.git)?", re.ASCII)
DENY_DIR = {".git", ".ssh", ".aws", "node_modules", "target", "checks", "output",
            "models", "logs", "secrets", "__pycache__", ".venv", "scratch"}
DENY_EXT = {".pem", ".key", ".pfx", ".p12", ".log", ".mp4", ".mov", ".wav", ".mp3",
            ".safetensors", ".onnx", ".gguf", ".ckpt", ".sqlite", ".zip", ".exe", ".dll"}
SECRET = re.compile(rb"-----BEGIN (?:[A-Z0-9 ]+ )?PRIVATE KEY-----|github_pat_[\w]{20,}|gh[pousr]_[\w]{20,}")


class Refusal(Exception):
    """No implicit fallback, rebase or merge."""


def require(ok, message):
    if not ok:
        raise Refusal(message)


def failure_hint(stderr):
    # Only emit fixed messages. Git diagnostics may contain URLs, credentials or paths.
    message = stderr.casefold()
    if "ntcreatedirectoryobject" in message and "0xc0000022" in message:
        return "Windows отказала в запуске sh.exe из Git. Проверьте права процесса в этом терминале."
    if "http 401" in message or "authentication failed" in message:
        return "Проверьте gh auth status в том же терминале и настройки авторизации Git."
    if "http 403" in message:
        return "HTTP 403. Проверьте права на репозиторий и ограничения GitHub."
    if "non-fast-forward" in message or "[rejected]" in message and "fetch first" in message:
        return "Выполните git fetch origin и сравните историю веток перед повторной отправкой."
    return "Проверьте доступ и состояние ветки."


def run(*args):
    env = dict(os.environ, GH_HOST="github.com", GH_PROMPT_DISABLED="1", GIT_TERMINAL_PROMPT="0")
    label = f"{args[0]} {args[1]}"
    try:
        result = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env,
                                encoding="utf-8", errors="replace", timeout=180, check=False)
    except subprocess.TimeoutExpired:
        raise Refusal(f"{label} timeout. Сначала проверьте, завершилась ли операция.") from None
    if result.returncode:
        raise Refusal(f"{label} failed ({result.returncode}). {failure_hint(result.stderr)}")
    return result.stdout.rstrip("\r\n")


def api(endpoint):
    return json.loads(run("gh", "api", "--hostname", "github.com", endpoint))


def signed_in():
    user = api("user")["login"]
    require(LOGIN.fullmatch(user), "Некорректное имя аккаунта.")
    return user


def check_origin(user):
    require(not run("git", "rev-parse", "--show-prefix"), "Запустите из корня клона.")
    require(run("git", "rev-parse", "--is-inside-work-tree") == "true", "Нужен рабочий клон.")
    for flags in ((), ("--push",)):
        url = run("git", "remote", "get-url", *flags, "--all", "origin")
        match = ORIGIN.fullmatch(url)
        require(match and match[1].casefold() == user.casefold(),
                "Нужен единственный origin github.com вашего аккаунта для ais без токена в URL.")
    repo = api(f"repos/{user}/ais")
    require(repo["full_name"].casefold() == f"{user}/ais".casefold(), "Репозиторий был перемещён.")
    if user.casefold() != "dotnotfact":
        require(repo.get("fork") and repo.get("parent", {}).get("full_name", "").casefold()
                == UPSTREAM.casefold(), "origin должен быть прямым форком DotNotFact/ais.")
    require(repo.get("permissions", {}).get("push"), "Нет права записи в origin.")


def safe_path(raw):
    name = raw.replace("\\", "/")
    parts = name.split("/")
    require(not PureWindowsPath(name).drive and ":" not in name
            and not any(ord(ch) < 32 or ord(ch) == 127 for ch in name)
            and all(p not in ("", ".", "..") and not p.startswith("-")
                    and not p.endswith((" ", ".")) for p in parts), "Нужен относительный путь к файлу.")
    path = Path()
    for part in parts:
        lower = part.casefold()
        require(lower not in DENY_DIR and not lower.startswith(".env")
                and lower not in {"settings.json", "credentials", "credentials.json",
                                  "id_rsa", "id_ed25519", ".netrc", "my-film.html"},
                "Локальные данные и секреты исключены.")
        path /= part
        # Reject Windows junctions as well as symlinks, including parent directories.
        info = path.lstat()
        require(not path.is_symlink() and not (getattr(info, "st_file_attributes", 0) & 0x400),
                "Ссылки, junction и reparse points исключены.")
    require(path.is_file() and path.resolve(strict=True).is_relative_to(Path.cwd().resolve(strict=True))
            and path.suffix.casefold() not in DENY_EXT and path.stat().st_size <= 2_000_000,
            "Разрешены только отдельные исходные файлы до 2 МБ.")
    data = path.read_bytes()
    require(b"\x00" not in data and not SECRET.search(data), "Обнаружен бинарный файл или возможный ключ.")
    return name


def clean_index():
    require(not run("git", "diff", "--cached", "--name-only", "-z"), "Сначала проверьте уже staged файлы.")


def clean_tree():
    require(not run("git", "status", "--porcelain=v1", "--untracked-files=normal"),
            "Сначала завершите изменения. Автоматического stash нет.")


def push(branch):
    # HEAD is resolved to the expected local branch. No tags, force or implicit refspec.
    require(run("git", "branch", "--show-current") == branch, "Неверная ветка для push.")
    print(run("git", "push", "--no-follow-tags", "-u", "origin",
              f"refs/heads/{branch}:refs/heads/{branch}"))


def execute(args):
    user = signed_in()
    if args.action == "fork":
        require(user.casefold() != "dotnotfact", "Вы владелец исходного репозитория.")
        print(run("gh", "repo", "fork", UPSTREAM, "--clone=false", "--remote=false"))
        print(f"gh repo clone {user}/ais")
        return
    if args.action == "issue":
        require(args.title.strip() and args.body.strip(), "Укажите заголовок и критерии приёмки.")
        print(run("gh", "issue", "create", "--repo", UPSTREAM, "--title", args.title, "--body", args.body))
        return
    check_origin(user)
    number = args.number
    require(0 < number < 10**10, "Нужен положительный номер Issue.")
    issue = api(f"repos/{UPSTREAM}/issues/{number}")
    require(issue["state"] == "open" and issue["number"] == number and "pull_request" not in issue,
            "Укажите открытую Issue исходного проекта, не PR.")
    branch = f"task/{number}-ais"
    if args.action == "start":
        clean_tree()
        run("git", "fetch", "--no-tags", f"https://github.com/{UPSTREAM}.git", "refs/heads/main")
        run("git", "switch", "-c", branch, "FETCH_HEAD")
        print(branch)
        return
    require(run("git", "branch", "--show-current") == branch, f"Нужна ветка {branch}.")
    if args.action == "checkpoint":
        require(args.message.strip(), "Опишите изменение.")
        clean_index()
        files = [safe_path(p) for p in args.files]
        run("git", "--literal-pathspecs", "add", "--", *files)
        staged = set(run("git", "diff", "--cached", "--name-only", "--no-renames", "-z").split("\0")) - {""}
        require(staged and staged <= set(files), "Состав staged не совпадает с запросом. Проверьте git diff --cached.")
        run("git", "diff", "--cached", "--check")
        print(run("git", "commit", "-m", f"{args.message.strip()} (#{number})"))
        if args.push:
            push(branch)
        return
    clean_tree()
    if args.action == "push":
        push(branch)
        return
    require(args.evidence.strip(), "Укажите результаты проверок.")
    remote = run("git", "ls-remote", "--refs", "origin", f"refs/heads/{branch}").split()
    require(remote == [run("git", "rev-parse", "HEAD"), f"refs/heads/{branch}"],
            "Сначала отправьте эту версию ветки через push.")
    head = branch if user.casefold() == "dotnotfact" else f"{user}:{branch}"
    print(run("gh", "pr", "create", "--repo", UPSTREAM, "--head", head,
              "--base", "main", "--title", issue["title"],
              "--body", f"Closes #{number}\n\n## Проверки и ограничения\n\n{args.evidence.strip()}"))


def parse(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    commands = parser.add_subparsers(dest="action", required=True)
    commands.add_parser("fork")
    issue = commands.add_parser("issue")
    issue.add_argument("--title", required=True)
    issue.add_argument("--body", required=True)
    for name in ("start", "checkpoint", "push", "pr"):
        sub = commands.add_parser(name, allow_abbrev=False)
        sub.add_argument("number", type=int)
        if name == "checkpoint":
            sub.add_argument("-m", "--message", required=True)
            sub.add_argument("--push", action="store_true")
            sub.add_argument("files", nargs="+")
        if name == "pr":
            sub.add_argument("--evidence", required=True)
    return parser.parse_args(argv)


if __name__ == "__main__":
    try:
        execute(parse())
    except (Refusal, OSError, subprocess.TimeoutExpired, ValueError, KeyError) as error:
        print(f"AIS: {error}", file=sys.stderr)
        raise SystemExit(1)
