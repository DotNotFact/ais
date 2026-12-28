"""Static AIS 2.0 inventory. Python 3.11+, no network or installed engines."""
import argparse
from pathlib import Path
import re
import tomllib

ROOT = Path(__file__).resolve().parents[1]
KIND = dict(Images="image", Videos="video", Audio="audio", ThreeD="3d", Text="text")
ENGINE = {s:s.lower() for s in ("Comfy","Tts","Film","Mesh","None")}
DEBT = {
    "core":"should · Сохранить чтение Recipe при переходе к Capability.",
    "queue":"should · Проверить восстановление задания после удаления плагина.",
    "api":"blocker · Не показывать Mesh и неподключённые Film как доступные.",
    "media":"should · Прогнать переносимую сборку с русским голосом и видео.",
    "proc":"should · Проверить отмену и выгрузку двух последовательных движков.",
    "cli":"nice · Показать перечень установленных возможностей без запуска движков.",
    "theme":"should · Согласовать источник reduced motion до смены значений.",
    "ui":"should · Проверить пустой набор модулей и узкие экраны после решения о вкладках.",
    "brief":"blocker · Нужны типизированные профили и валидатор до включения deep.",
    "calc":"blocker · Рассчитать память и место до установки.",
    "installer":"blocker · Проверять файлы до подключения, испытать обрыв и откат.",
    "market":"should · Проверять происхождение манифеста до импорта.",
    "store":"should · Проверить отсутствие путей и ключей в экспортируемых бандлах.",
    "crypto":"blocker · Подключить согласованный API хранения до публикации защищённых ресурсов.",
}
DECL = re.compile(r'(?m)^[ \t]*pub\s+(?:(?:async|const|unsafe)\s+)*(fn|struct|enum)\s+(\w+)')

def validate(names, mapping):
    if set(names) != set(mapping) or len(names) != len(mapping):
        raise ValueError("Review mapping " + repr(sorted(set(names) ^ set(mapping))))

def variants(source, name):
    block = re.search(r"(?ms)^pub enum "+name+r"\s*\{(.*?)^\}", source)
    if not block:
        raise ValueError("Missing enum " + name)
    names = []
    for line in block[1].splitlines():
        s = line.split("//",1)[0].strip()
        if not s or s.startswith("#["):
            continue
        if not re.fullmatch(r"\w+,?",s):
            raise ValueError("Review non-unit variant " + s)
        names.append(s.rstrip(","))
    return names

def inventory(root):
    members = tomllib.loads((root / "Cargo.toml").read_text("utf8"))["workspace"]["members"]
    names = {Path(m).name for m in members}
    validate([Path(m).name.removeprefix("studio-") for m in members], DEBT)
    rows = ["# AIS 2.0 · инвентарь крейтов", "",
            "Обновление через python tools/audit_v2.py. Проверка с --check.",
            "LOC включает все строки src/**/*.rs с комментариями и встроенными тестами. "
            "Поиск pub fn, struct и enum текстовый, включает методы и условный код. "
            "Макросы, реэкспорт и достижимость извне требуют ручной сверки. "
            "Перечислены прямые зависимости исполнения, включая опциональные и платформенные. Приоритеты долга предварительные.", ""]
    for member in sorted(members):
        folder = root / member
        meta = tomllib.loads((folder / "Cargo.toml").read_text("utf8"))
        name = meta["package"]["name"]
        deps = set()
        for table in (meta, *meta.get("target", {}).values()):
            for alias, details in table.get("dependencies", {}).items():
                deps.add(details.get("package",alias) if isinstance(details,dict) else alias)
        lines = 0
        api = []
        for src in sorted((folder / "src").rglob("*.rs")):
            content = src.read_text("utf8")
            lines += len(content.splitlines())
            for match in DECL.finditer(content):
                number = content.count("\n",0,match.start())+1
                rel = src.relative_to(root).as_posix()
                api.append(f"- [{match[1]} {match[2]}](../{rel}#L{number})")
        rows.extend([f"## {name}", "", f"{lines} LOC · объявлений {len(api)}", "",
                     "Внутренние зависимости — " + (", ".join(sorted(deps & names)) or "нет"),
                     "", "Внешние зависимости — " + (", ".join(sorted(deps - names)) or "нет"),
                     "", DEBT[name.removeprefix("studio-")], "", *(api or ["Объявлений нет."]), ""])
    return "\n".join(rows)

def capabilities(root):
    source = (root / "crates/studio-core/src/recipe.rs").read_text("utf8")
    validate(variants(source,"Kind"), KIND)
    validate(variants(source,"Engine"), ENGINE)
    rows = ["# Recipe → Capability · проект миграции", "",
            "Источники — [Recipe](../crates/studio-core/src/recipe.rs) и [исполнитель](../crates/studio-api/src/engine.rs). "
            "Идентификаторы предложены для обсуждения. Значения по умолчанию остаются прежними.", "",
            "| Kind | ID с ключом рецепта | kind_hint |", "|---|---|---|"]
    rows += [f"| {name} | ais.{hint}.&lt;key&gt; | {hint} |" for name,hint in KIND.items()]
    rows += ["", "| Engine | engine_adapter |", "|---|---|"]
    rows += [f"| {name} | {adapter} |" for name,adapter in ENGINE.items()]
    rows += ["", "## Конвертация", "",
             "1. Сохранить старые задания. До применения дефолтов Recipe проверить уникальность ключа и наличие полей kind и engine. Для ThreeD читать значение 3d.",
             "2. Перенести title, label, движок и тип результата. Для Comfy проверить workflow и workflow_with_image отдельно внутри модуля. Второй маршрут превратить в edit_op только после проверки схемы входной картинки.",
             "3. Из компонентов получить список зависимостей, лицензии и требования к памяти. Абсолютный путь требует ручной перепривязки. Веса и ключи в манифест не переносить.",
             "4. В текущем исполнителе у Film есть специальный маршрут ad. Остальные Film и Mesh попадают в ветку отказа. None возвращает текст. У Tts вручную проверить голос и язык. Список steps не доказывает готовность исполнения.",
             "5. При пустом хранилище рекомендации показывать отдельно. Только установленные совместимые модули дают активные вкладки. При конкуренции выбор оставлять пользователю. Откат возвращает прежний реестр.", ""]
    return "\n".join(rows)

def facade_methods(source):
    """Match the two top-level Rust impl blocks, excluding adjacent free functions."""
    blocks = list(re.finditer(r"(?ms)^impl ReadFacade \{\s*?\n(.*?)^\}", source))
    if not blocks:
        raise ValueError("ReadFacade impl not found")
    methods = {}
    for block in blocks:
        matches = list(re.finditer(r"(?m)^    pub (?:async )?fn (\w+)",block[1]))
        for match in matches:
            name = match[1]
            start = block.start(1) + match.start()
            end = source.find("\n    }", start, block.end())
            if end < 0 or name in methods:
                raise ValueError("Review method " + name)
            methods[name] = (source.count("\n",0,start)+1,source[start:end])
    return methods


def facade_report(root):
    base = root / "crates"
    source = base / "studio-api/src/read.rs"
    methods = facade_methods(source.read_text("utf8"))
    sites = {key:{} for key in methods}
    call = re.compile(r"(?:\.|\bReadFacade::)\s*(\w+)\s*\(")
    for path in sorted(base.glob("*/src/**/*.rs")):
        code = path.read_text("utf8")
        # Ignore standalone comments and inline test modules.
        code = re.split(r"(?m)^#\[cfg\(test\)\]\s*mod\s+tests\s*\{",code,1)[0]
        code = re.sub(r"(?m)^\s*//[^\n]*", lambda m:"\n"*m[0].count("\n"),code)
        crate = path.relative_to(base).parts[0]
        group = "UI" if crate=="studio-ui" else "HTTP" if path.name=="endpoints.rs" else crate
        for match in call.finditer(code):
            if match[1] not in methods:
                continue
            line = code.count("\n",0,match.start(1))+1
            rel = path.relative_to(root).as_posix()
            sites[match[1]].setdefault(group,[]).append(f"[{path.name}#{line}](../{rel}#L{line})")
    rows = ["# ReadFacade · переход к возможностям", "",
            f"В двух блоках impl ReadFacade найдено методов — {len(methods)}. Свободные функции исключены.",
            "В таблице показаны кандидаты по имени вызова из src, по одному примеру на группу и количеству совпадений. "
            "Для UI указан studio-ui, для HTTP файл endpoints.rs. Остальное сгруппировано по крейту. "
            "Поиск не разрешает тип получателя и макросы. У open и settings особенно много одноимённых вызовов. "
            "Прочерк означает отсутствие совпадений. Удалять API на этом основании нельзя.", "",
            "| Метод | Проверка для 2.8 | Возможные места вызова |", "|---|---|---|"]
    for name,(line,body) in methods.items():
        direct = re.search(r"\b(?:Kind|Engine|Recipe|RecipeInfo)\b|\.(?:engine|kind|recipe|recipes)\b",body)
        review = "Сверить выбор и адаптер" if direct else (
            "Проверить совместимость" if name in {
                "open","restore","enqueue","retry","retry_item","settings","settings_view","generate_prompt",
                "start_queue","resume_item","models_registry","broken_recipes","save_settings_subset","queue_snapshot"
            } else "Сохранить сигнатуру")
        callers = ", ".join(f"{key} ({len(refs)}) {refs[0]}" for key,refs in sorted(sites[name].items()))
        rows.append(f"| [{name}](../crates/studio-api/src/read.rs#L{line}) | {review} | {callers or '—'} |")
    rows += ["", "## Порядок изменений", "",
        "1. Добавить capabilities() рядом с recipes(). Старый список собирать из снимка установленного реестра с проверенными адаптерами. В пустом профиле отделить рекомендации от доступных сценариев.",
        "2. Перевести выбор в UI и обработчиках HTTP на стабильный id. Для старого ключа оставить проверяемое однозначное сопоставление. Не менять существующие ответы recipes() до проверки обоих клиентов.",
        "3. В restore и повторе задания сохранить исходный рецепт. При отсутствии движка объяснить причину и предложить установку. Отдельно проверить отмену, stop_now и выгрузку Film и Tts.",
        "4. Перед enqueue проверять возможность и совместимость входа. Прогнать одинаковые примеры через UI и HTTP для пустого профиля, одного адаптера, двух конкурирующих и удалённого. Сверить очередь, историю и старые задания.",
        "5. До изменения сигнатур проверить кандидатов через поиск ссылок Rust с разрешением типов. Отдельно проверить вызовы внутри макросов и условных сборок.", ""]
    return "\n".join(rows)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    from surface_inventory import reports
    outputs = {**reports(ROOT),"audit-v2.md":inventory(ROOT),"capability-map.md":capabilities(ROOT),
               "readfacade-audit.md":facade_report(ROOT)}
    for filename, body in outputs.items():
        path = ROOT / "docs" / filename
        if args.check:
            if not path.exists() or path.read_text("utf8") != body:
                raise SystemExit(f"Stale inventory: {filename}")
        else:
            path.write_text(body, encoding="utf8", newline="\n")
        print(filename, len(body.splitlines()), "lines")
