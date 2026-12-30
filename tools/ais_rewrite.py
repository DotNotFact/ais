"""K05. Validate an offline transcript against a trusted, bundled preset. Never execute it."""
import json
from pathlib import Path
import re
import sys
import unicodedata

if __package__:
    from .ais_request import MAX_BYTES, Invalid, fields, integer, invalid_number, require, text, unique
else:
    from ais_request import MAX_BYTES, Invalid, fields, integer, invalid_number, require, text, unique

DATA = Path(__file__).resolve().parents[1] / "crates/studio-market/data"
HOST = re.compile(r"(?:\b[\w-]+\.)+[a-zа-яё]{2,}\b|\b(?:[0-9]{1,3}\.){3}[0-9]{1,3}\b"
                  r"|\b(?:ftp|mailto|ssh|tel|blob):", re.I)


def decode(value):
    try:
        return json.loads(value, object_pairs_hook=unique, parse_constant=invalid_number,
                          parse_float=invalid_number)
    except Invalid:
        raise
    except (ValueError, RecursionError) as exc:
        raise Invalid("JSON — ожидается один объект без лишнего текста") from exc


def prompt(value, limit):
    text(value, "prompt", limit)
    normalized = unicodedata.normalize("NFKC", value).translate(str.maketrans("。｡", ".."))
    require(not HOST.search(normalized), "prompt", "ссылки запрещены")


def preset(kit):
    """Only local catalog declarations may grant a base or adapter role."""
    rules = kit.get("rewrite")
    fields(rules, "rewrite", ("base_id", "context_bytes", "adapters"))
    integer(rules["context_bytes"], "context_bytes", MAX_BYTES)
    models = {c["id"] for c in kit["components"] if c["type"] == "model"}
    require(isinstance(rules["base_id"], str) and rules["base_id"] in models, "base_id", "база отсутствует в комплекте")
    require(isinstance(rules["adapters"], list), "adapters")
    adapters = {}
    for entry in rules["adapters"]:
        fields(entry, "adapter", ("id", "base_id", "min_milli", "max_milli", "conflicts"))
        key = entry["id"]
        require(isinstance(key, str) and key in models and key != rules["base_id"]
                and key not in adapters, "adapter.id")
        require(entry["base_id"] == rules["base_id"], "adapter.base_id")
        require(type(entry["min_milli"]) is int and type(entry["max_milli"]) is int
                and entry["min_milli"] <= entry["max_milli"], "adapter.weight")
        require(isinstance(entry["conflicts"], list)
                and all(isinstance(item, str) for item in entry["conflicts"]), "adapter.conflicts")
        adapters[key] = entry
    for key, entry in adapters.items():
        require(set(entry["conflicts"]) <= adapters.keys() - {key}, "adapter.conflicts")
    return rules, adapters


def validate_answer(raw, rules, adapters, original):
    require(isinstance(raw, str), "answer", "ожидается исходная строка JSON")
    budget = rules["context_bytes"]
    require(len(original.encode()) + len(raw.encode()) <= budget, "context_bytes",
            "сократите текст или план")
    plan = decode(raw)
    fields(plan, "plan", ("base_id", "prompt", "adapters"))
    require(plan["base_id"] == rules["base_id"], "base_id", "выберите базу текущего пресета")
    prompt(plan["prompt"], budget)
    require(isinstance(plan["adapters"], list), "adapters")
    selected = set()
    for item in plan["adapters"]:
        fields(item, "adapter", ("id", "weight_milli"))
        key = item["id"]
        require(isinstance(key, str) and key in adapters and key not in selected,
                "adapter.id", "неизвестный или повторный адаптер")
        rule = adapters[key]
        integer(item["weight_milli"], "weight_milli", rule["max_milli"], rule["min_milli"])
        selected.add(key)
    for key in selected:
        require(not selected.intersection(adapters[key]["conflicts"]), "adapters",
                "выберите совместимые адаптеры")
    return plan


def review(request, catalog):
    fields(request, "request", ("schema_version", "kit_id", "preset_version", "text",
                                "notes", "answers"))
    integer(request["schema_version"], "schema_version", 1)
    for key in ("kit_id", "preset_version", "text", "notes"):
        require(isinstance(request[key], str), key)
        require(not any(unicodedata.category(c) == "Cs" for c in request[key]), key)
    answers = request["answers"]
    require(isinstance(answers, list) and 1 <= len(answers) <= 2, "answers",
            "разрешены первый ответ и одна коррекция")
    draft = {key: request[key] for key in ("kit_id", "preset_version", "text", "notes")}
    report = dict(draft=draft, execution_allowed=False, attempts=0)
    try:
        kits = [k for k in catalog["kits"] if k["id"] == draft["kit_id"]]
        require(len(kits) == 1, "kit_id", "нет однозначного комплекта")
        kit = kits[0]
        require(kit["version"] == draft["preset_version"], "preset_version",
                "проверьте версию пресета")
        rules, adapters = preset(kit)
        prompt(draft["text"], rules["context_bytes"])
        require(len(draft["text"].encode()) < rules["context_bytes"], "context_bytes")
    except Invalid as exc:
        return dict(report, status="MANUAL_FORM", error=str(exc))
    for index, answer in enumerate(answers, 1):
        report["attempts"] = index
        try:
            plan = validate_answer(answer, rules, adapters, draft["text"])
        except (Invalid, UnicodeEncodeError) as exc:
            reason = str(exc) if isinstance(exc, Invalid) else "answer — недопустимый Unicode"
            continue
        return dict(report, status="PREVIEW_ONLY", plan=plan)
    status = "CORRECTION_REQUIRED" if len(answers) == 1 else "MANUAL_FORM"
    return dict(report, status=status, error=reason)


def preview(raw):
    require(len(raw) <= MAX_BYTES, "JSON", "слишком большой запрос")
    try:
        request = decode(raw.decode("utf-8-sig"))
    except UnicodeDecodeError as exc:
        raise Invalid("JSON — требуется UTF-8") from exc
    return review(request, decode((DATA / "catalog.json").read_text("utf8")))


if __name__ == "__main__":
    try:
        result = preview(sys.stdin.buffer.read(MAX_BYTES + 1))
    except (Invalid, OSError) as exc:
        sys.stderr.buffer.write((str(exc) + "\n").encode())
        sys.exit(2)
    sys.stdout.buffer.write((json.dumps(result, ensure_ascii=False, indent=2) + "\n").encode())
    sys.exit(0 if result["status"] == "PREVIEW_ONLY" else 2)
