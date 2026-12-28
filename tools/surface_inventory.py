"""Static candidates for AIS 2.0 tasks 1.4 and 1.5. No machine settings read."""
from collections import Counter, defaultdict
from bisect import bisect_right
from pathlib import Path
import re

# Consume strings before looking at braces, URLs, comments or test attributes.
TOKEN = re.compile(
    r'''(?P<comment>//[^\n]*|/\*.*?\*/)'''
    r'''|(?P<raw>\b(?:b|c)?r(?P<hash>\#*)".*?"(?P=hash))'''
    r'''|(?P<quoted>(?:b|c)?"(?:[^"\\]|\\.)*")'''
    r"""|(?P<char>'(?:[^'\\\n]|\\.)')"""
    r'''|(?P<test>\#\s*\[\s*(?:cfg\(\s*test\s*\)|(?:tokio::)?test(?:\([^]]*\))?)\s*\])'''
    r'''|(?P<edge>[{};])''', re.S)
RUSSIAN = re.compile(r"[А-Яа-яЁё]")
VISIBLE = re.compile(r'(?:child|label|text|title|tooltip|placeholder|toast|notify|message|error|err|display|bail!|format!|println!)\s*\(?\s*$',re.I)
MARKS = {
    "drive":re.compile(r"[cd]:\\", re.I),
    "drive /":re.compile(r"\b[a-z]:/",re.I),
    "loopback":re.compile(r"127\.0\.0\.1"),
    "localhost":re.compile(r"\blocalhost\b|\[::1\]",re.I),
    "profile":re.compile(r"(?:[/\\]+(?:Users|home)[/\\]+[^/\\\s]+|USERPROFILE|USERNAME)",re.I),
    "port":re.compile(r"(?:\b(?:localhost|(?:\d{1,3}\.){3}\d{1,3})|\[::1\]):[1-9]\d{1,4}\b"
                       r"|\b(?:\w*_)?port(?:_\w+)?\b[^;\n]{0,35}?[=:]\s*[1-9]\d{1,4}\b"
                       r"|\b(?:port|порт)\s+[1-9]\d{1,4}\b|\b(?:8190|8191|8090|8188|11434)\b",re.I),
}
# Keep only source destinations and counts in reports. Never export literal values.
def scan(code, external_test=False):
    """Return candidate literals and metadata about their lexical scope."""
    starts = [0] + [m.end() for m in re.finditer("\n",code)]
    line_at = lambda pos: bisect_right(starts,pos)
    comments, tests, strings = {},set(),[]
    depth = 0
    pending = active = None
    for m in TOKEN.finditer(code):
        line,end = line_at(m.start()),line_at(m.end()-1)
        if m["comment"]:
            for n in range(line,end+1):
                comments[n] = min(comments.get(n,len(code)),max(0,m.start()-starts[n-1]))
        elif m["test"]:
            if active is None:
                pending = line
        elif m["edge"]:
            if m[0]=="{":
                depth+=1
                if pending is not None:
                    active=(pending,depth)
                    pending=None
            elif m[0]=="}":
                if active and active[1]==depth:
                    tests.update(range(active[0],end+1))
                    active=None
                depth-=1
            elif pending is not None:
                tests.update(range(pending,end+1))
                pending=None
        elif (m["quoted"] or m["raw"]) and not (external_test or active or pending):
            token=m[0]
            if token.startswith(("b\"","br","c\"","cr")):
                continue
            value=token[token.index('"')+1:token.rindex('"')]
            prefix=code[max(0,m.start()-70):m.start()]
            if RUSSIAN.search(value) or (VISIBLE.search(prefix) and re.search("[A-Za-z]",value)):
                strings.append((line,value))
    if external_test:
        tests.update(range(1,len(starts)+1))
    return strings,tests,comments


def classifications(lines, tests, comments):
    for n,line in enumerate(lines,1):
        hits = {key:pattern.search(line) for key,pattern in MARKS.items()}
        present = [k for k,m in hits.items() if m]
        if not present:
            continue
        first = min(hits[k].start() for k in present)
        status = "comment" if first>=comments.get(n,len(line)) else "test" if n in tests else "default?"
        yield n,status,present


def reports(root):
    phrases=defaultdict(list)
    paths=[]
    by_crate=Counter()
    counts=Counter()
    drive_groups=Counter()
    files=sorted(p for p in (root/"crates").rglob("*.rs") if "target" not in p.parts)
    for path in files:
        rel=path.relative_to(root).as_posix()
        crate=path.relative_to(root).parts[1]
        code=path.read_text("utf8")
        lines=code.split("\n")
        strings,tests,comments=scan(code,"tests" in path.relative_to(root).parts[2:])
        for line,value in strings:
            phrases[value].append((rel,line))
            by_crate[crate]+=1
        for line,status,marks in classifications(lines,tests,comments):
            raw=lines[line-1]
            counts["combined"]+=int("D:\\" in raw or "C:\\" in raw or "127.0.0.1" in raw)
            counts.update(marks)
            counts.update([status])
            if "drive" in marks:
                counts["D"]+=int("D:\\" in raw)
                counts["C"]+=int("C:\\" in raw)
                counts["either"]+=int("D:\\" in raw or "C:\\" in raw)
                drive_groups[status]+=1
            paths.append(f"| [{rel}#{line}](../{rel}#L{line}) | {', '.join(marks)} | {status} |")
    refs=lambda sites:", ".join(f"[{Path(path).name}#{n}](../{path}#L{n})" for path,n in sites)
    total=sum(by_crate.values())
    ui=["# Строки для локализации · AIS 2.0", "",
        f"В {len(files)} исходниках Rust найдено {total} вхождений и {len(phrases)} разных литералов-кандидатов. "
        "Слова не нормализованы. Один и тот же литерал может иметь разные значения на разных экранах.",
        "", "## Переход к 5.1", "",
        "Выбирать ключ по смыслу namespace.component.action. Например, ui.queue.pause и api.recipe.missing. "
        "Точки обозначают логические уровни. В файлах Fluent использовать ui-queue-pause и api-recipe-missing. "
        "Для подстановок сохранить имена переменных и отдельно проверить формы множественного числа.",
        "", "Сначала разобрать подписи, подсказки и сообщения UI, затем ошибки API, очереди и CLI. "
        f"Для планирования первичной сортировки по минуте на литерал потребуется около {(len(phrases)+59)//60} ч. "
        "Это допущение. Перевод оценивать по времени пробной партии из 50 подтверждённых сообщений RU и EN. "
        "Проверять переполнение после подстановок и смены языка.", "",
        "Сканер учитывает кириллицу и латиницу в типичных вызовах вывода. Пропускает комментарии и распознанные тесты. "
        "Возможны внутренние журналы, диагностические строки и пропуски английских констант вне вызовов. "
        "Макросы, генерация и составные условия сборки требуют сверки. Тексты открываются по ссылкам на исходники. "
        "Значения не копируются в отчёт.", "",
        "| Крейт | Вхождения |", "|---|---:|"]
    ui.extend(f"| {k} | {v} |" for k,v in sorted(by_crate.items()))
    ui+=["","## Уникальные кандидаты","",
         "| № | Вхождения | Длина | Исходники |","|---|---:|---:|---|"]
    ui.extend(f"| {i} | {len(sites)} | {len(phrase)} | {refs(sites)} |"
              for i,(phrase,sites) in enumerate(phrases.items(),1))
    vendor=["# Переносимость · AIS 2.0", "",
            f"Проверено {len(files)} файлов crates/**/*.rs. Единица подсчёта — строка. Группы пересекаются.",
            "", f"Проверка vendor-gate без учёта регистра даёт {counts['drive']} строк. "
            f"С учётом регистра на D приходится {counts['D']}, на C — {counts['C']}, объединение — {counts['either']}. "
            f"Из общего числа с буквами дисков при поиске без учёта регистра комментариев {drive_groups['comment']}, "
            f"тестовых строк {drive_groups['test']}, остальных {drive_groups['default?']}.",
            "", f"В [ревью](AIS-2.0-REVIEW.md) приведён общий поиск двух дисков и адреса 127.0.0.1 с учётом регистра. "
            f"Его результат — {counts['combined']} строк, из них отдельно с адресом — {counts['loopback']}.",
            "", "| Признак | Строки |","|---|---:|"]
    vendor.extend(f"| {key} | {counts[key]} |" for key in MARKS)
    vendor+=["","## Что проверить первым","",
        "В settings.rs проверить начальные значения корня, программ, шрифта и директории уроков. В projects.rs разделить пример в ошибке и запись начального проекта. "
        "В mcp.rs ссылка на подробный отзыв и описание инструмента могут указывать на чужой диск после переноса. "
        "В classify.rs проверить распознавание процесса по данным фактического запуска. В selftest.rs разделить фикстуры и поиск кеша на машине.",
        "", "## План развязки","",
        "1. Высокая сложность. Проверить строки default? вручную. Убрать привязку к машине из обязательных путей. "
        "Собирать пути от выбранного корня, отделить данные и модули. Прогнать с пустым профилем, кириллицей и сменой буквы диска.",
        "2. Средняя сложность. Разделить сетевой адрес и порт. Сохранить привязку к loopback. "
        "Использовать настроенный адрес локального сервиса или полученный при запуске свободный порт. Проверить занятый порт и отказ подключения.",
        "3. Низкая сложность. Обновить комментарии и примеры. Строки test дают кандидатов на список исключений. "
        "Разрешать только изолированные фикстуры после проверки. Гейт не изменён.",
        "", "default? означает код вне распознанного теста. Недостижимость кода без проверки сборок не утверждается. "
        "Признак profile ищет пути профилей и переменные пользователя. port ищет числовые адреса и назначения, "
        "возможны ложные совпадения. Признак drive воспроизводит поиск C и D из гейта. "
        "Пути из пользовательских значений и сами значения в отчёт не переносятся.", "",
        "| Исходник | Признак | Область |","|---|---|---|",*paths]
    return {"i18n-inventory.md":"\n".join(ui)+"\n","vendor-paths.md":"\n".join(vendor)+"\n"}
