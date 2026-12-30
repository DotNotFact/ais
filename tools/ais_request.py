"""RQ008. Read a text-only faceless v1 request on stdin. No import or execution."""
import json
import re
import sys
import unicodedata

MAX_BYTES = 65536
MAX_VARIANTS = 2
MAX_GPU_MINUTES = 10
STEPS = ("opening", "phrase", "translation_and_pause", "call_to_action")
COPY = ("goal", "audience", "phrase", "translation", "call_to_action",
        "visuals", "narration", "music")
# Reject common references as an input error. Text is never passed to a shell,
# template engine, filesystem lookup, network client or generation provider.
REFERENCE = re.compile(
    r"[/\\<>|\x60]|(?:^|\s)[a-z]:|(?:https?|file|javascript|data):"
    r"|\$\(|&&|\b(?:powershell|pwsh|cmd|bash|python[0-9.]*|node|wscript|cscript)"
    r"(?:\.exe)?\s+|\.(?:exe|bat|cmd|ps1|py|js|sh)\b", re.I)


class Invalid(ValueError):
    pass


def require(condition, field, reason="недопустимое значение"):
    if not condition:
        raise Invalid(f"{field} — {reason}")


def unique(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "JSON", "повтор поля")
        result[key] = value
    return result


def fields(obj, path, names):
    require(isinstance(obj, dict), path, "ожидался объект")
    for key in names:
        require(key in obj, f"{path}.{key}", "нет поля")
    require(len(obj) == len(names), path, "неизвестное поле")


def text(value, field, limit=1024):
    require(isinstance(value, str) and value.strip() and len(value) <= limit, field)
    require(not any(unicodedata.category(c).startswith("C") for c in value), field)
    require(not REFERENCE.search(unicodedata.normalize("NFKC", value)), field,
            "нужен текст без ссылок, путей и команд")


def integer(value, field, maximum, minimum=1):
    require(type(value) is int and minimum <= value <= maximum, field)


def check_brief(brief, variants):
    fields(brief, "brief", (*COPY, "languages", "opening", "timing_sec"))
    for name in COPY:
        text(brief[name], "brief." + name)
    languages = brief["languages"]
    require(isinstance(languages, list) and 1 <= len(languages) <= 8, "brief.languages")
    for lang in languages:
        require(isinstance(lang, str) and re.fullmatch("[a-z]{2,3}(-[A-Z]{2})?", lang),
                "brief.languages")
    fields(brief["opening"], "brief.opening", variants)
    for variant in variants:
        text(brief["opening"][variant], "brief.opening." + variant)
    times = brief["timing_sec"]
    fields(times, "brief.timing_sec", STEPS)
    end = 0
    for name in STEPS:
        field = "brief.timing_sec." + name
        pair = times[name]
        require(isinstance(pair, list) and len(pair) == 2, field)
        integer(pair[0], field, 600, 0)
        integer(pair[1], field, 600)
        require(pair[0] == end and pair[1] > end, field, "нарушена последовательность")
        end = pair[1]
    return end


def check_output(row, index, variants):
    path = f"outputs[{index}]"
    fields(row, path, ("variant", "aspect_ratio", "resolution", "duration_sec", "subtitles"))
    variant = row["variant"]
    require(variant in ("A", "B") and variant not in variants, path + ".variant")
    variants.append(variant)
    require(type(row["subtitles"]) is bool, path + ".subtitles")
    integer(row["duration_sec"], path + ".duration_sec", 600)
    dimensions = []
    for key, sep in (("resolution", "x"), ("aspect_ratio", ":")):
        value = row[key]
        require(isinstance(value, str) and
                re.fullmatch(r"[1-9][0-9]{0,3}" + sep + r"[1-9][0-9]{0,3}", value),
                path + "." + key)
        dimensions.extend(map(int, value.split(sep)))
    w, h, x, y = dimensions
    require(w * y == h * x, path + ".resolution", "не совпадает с aspect_ratio")


def invalid_number(_):
    raise Invalid("JSON — недопустимое число")


def preview(raw):
    require(len(raw) <= MAX_BYTES, "JSON", "превышено 64 КиБ")
    try:
        obj = json.loads(raw.decode("utf-8-sig"), object_pairs_hook=unique,
                         parse_constant=invalid_number, parse_float=invalid_number)
    except Invalid:
        raise
    except (ValueError, RecursionError) as error:
        raise Invalid("Ожидался JSON в UTF-8 без чрезмерной вложенности") from error
    require(isinstance(obj, dict), "JSON")
    version = obj.get("schema_version")
    require(type(version) is int and version == 1, "schema_version", "поддерживается только версия 1")
    fields(obj, "request", ("schema_version", "request_id", "nickname", "mode", "brief",
                            "assets", "consent", "outputs", "limits"))
    rid = obj["request_id"]
    require(isinstance(rid, str) and re.fullmatch("[A-Za-z0-9][A-Za-z0-9_-]{0,63}", rid),
            "request_id")
    text(obj["nickname"], "nickname", 64)
    require(obj["mode"] == "faceless", "mode", "доступен только faceless")
    require(obj["assets"] == [], "assets", "вложения не принимаются")
    consent = obj["consent"]
    fields(consent, "consent", ("face", "body", "voice", "scope"))
    for name in ("face", "body", "voice"):
        require(consent[name] is False, "consent." + name)
    text(consent["scope"], "consent.scope")
    limits = obj["limits"]
    require(isinstance(limits, dict), "limits")
    limits.setdefault("allow_paid", False)
    fields(limits, "limits", ("max_variants", "max_gpu_minutes", "allow_paid"))
    integer(limits["max_variants"], "limits.max_variants", MAX_VARIANTS)
    integer(limits["max_gpu_minutes"], "limits.max_gpu_minutes", MAX_GPU_MINUTES, 0)
    require(limits["allow_paid"] is False, "limits.allow_paid", "оплата отключена")
    outputs = obj["outputs"]
    require(isinstance(outputs, list) and 1 <= len(outputs) <= limits["max_variants"], "outputs")
    variants = []
    for index, row in enumerate(outputs):
        check_output(row, index, variants)
    end = check_brief(obj["brief"], variants)
    for index, row in enumerate(outputs):
        require(row["duration_sec"] == end, f"outputs[{index}].duration_sec")
    return {"status": "PREVIEW_ONLY", "payment_authorized": False,
            "warning": "Ник не подтверждает отправителя. Проверьте текст и согласия. "
                       "Лимиты заявки не резервируют ресурсы. Импорт и публикация отключены.",
            "request": obj}


if __name__ == "__main__":
    try:
        report = preview(sys.stdin.buffer.read(MAX_BYTES + 1))
    except Invalid as exc:
        sys.stderr.buffer.write((str(exc) + "\n").encode("utf-8"))
        sys.exit(2)
    sys.stdout.buffer.write((json.dumps(report, ensure_ascii=False, indent=2) + "\n").encode("utf-8"))
