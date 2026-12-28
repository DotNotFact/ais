"""Local evidence viewer for an existing AIS film job. Does not enqueue or approve."""
from __future__ import annotations

import argparse
import hashlib
import html
import json
import math
from pathlib import Path
import re
import subprocess
import sys
import tempfile

SCENES = ("idea", "question", "network", "iris", "prompt", "build", "check", "tree", "final")
CUTS = (0, 75, 135, 270, 360, 510, 555, 675, 840, 968)
FPS = 30
VERIFIER = Path(__file__).resolve().parents[1] / "examples" / "motion-ru" / "verify.mjs"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def child(base, *parts):
    path = base
    for part in parts:
        path = path / part
        require(not path.is_symlink() and path.resolve(strict=True).is_relative_to(base),
                "Обнаружена ссылка за пределы данных AIS")
    return path


def job_path(root, topic, job):
    require(root.is_absolute(), "Нужен абсолютный путь к выбранной папке AIS")
    require(re.fullmatch(r"[\w-][\w .-]{0,99}", topic) and topic[-1] not in " .",
            "Тема должна быть именем одной папки")
    require(re.fullmatch(r"film-[0-9]{1,32}", job), "Ожидается идентификатор film- и цифры")
    return child(root.resolve(strict=True), "output", "Videos", topic, job)


def read_json(path):
    require(path.is_file() and path.stat().st_size <= 16 * 1024 * 1024, "Размер JSON вне лимита")
    doc = json.loads(path.read_text(encoding="utf-8-sig"))
    require(isinstance(doc, dict), "Ожидается объект JSON")
    return doc


def number(x):
    return type(x) in (float, int) and math.isfinite(x)


def validate(review, metrics, sha, reference_sha=None):
    for record in (review, metrics):
        require(record.get("previewSha256") == sha, "Отчёт относится к другому preview.mp4")
    source = metrics.get("referenceSha256")
    require(isinstance(source, str) and re.fullmatch("[a-f0-9]{64}", source), "Нет хеша референса")
    if reference_sha is not None:
        require(source == reference_sha, "Референс изменился")
    require(metrics.get("fps") == FPS and metrics.get("skip") == 0, "Нужны все кадры при 30 fps")
    frames = metrics.get("frames")
    require(isinstance(frames, list) and len(frames) == CUTS[-1], "Ожидается 968 замеров")
    rows = metrics.get("scenes")
    require(isinstance(rows, list) and len(rows) == len(SCENES), "Ожидается 9 сцен")
    require(isinstance(review.get("status"), str) and review["status"], "Нет статуса просмотра")
    require(isinstance(review.get("errors"), list), "Нет массива ошибок просмотра")
    require(metrics.get("status") in {"REWORK", "VISUAL_REVIEW"}, "Неизвестный статус сравнения")
    blocked = bool(review["errors"]) or metrics["status"] == "REWORK" or review["status"] == "REWORK"
    findings = []
    for i, row in enumerate(rows):
        start, end = CUTS[i:i+2]
        require(isinstance(row, dict) and (row.get("id"), row.get("start"), row.get("end")) ==
                (SCENES[i], start, end), "Изменилась карта сцен")
        worst = row.get("worst")
        require(type(worst) is int and start <= worst < end, "Худший кадр вне сцены")
        problems = []
        for field in ("flags", "regressions"):
            entries = row.get(field, [] if field == "regressions" else None)
            require(isinstance(entries, list) and all(isinstance(v, str) for v in entries),
                    "Неверные флаги сравнения")
            problems.extend(entries)
        for field, threshold in (("drift", .055), ("blocks", 32), ("lag", 5), ("missing", 2)):
            value = row.get(field)
            require(number(value) and (field == "lag" or value >= 0), "Неверная метрика " + field)
            if abs(value) > threshold:
                problems.append(field)
        spans = row.get("spans", [])
        require(isinstance(spans, list), "Неверные диапазоны")
        for span in spans:
            require(isinstance(span, dict) and type(span.get("start")) is int and
                    type(span.get("end")) is int and start <= span["start"] < span["end"] <= end,
                    "Диапазон вне сцены")
        findings.append(problems)
        blocked |= bool(problems)
    return findings, "REWORK" if blocked else "NEEDS_INDEPENDENT_REVIEW"


def verify(preview):
    if not VERIFIER.is_file():
        return False, "Нет examples/motion-ru/verify.mjs в этой копии AIS."
    try:
        proc = subprocess.run(["node", str(VERIFIER), str(preview)], cwd=VERIFIER.parent,
                              capture_output=True, timeout=180, check=False)
    except (OSError, subprocess.TimeoutExpired) as exc:
        return False, str(exc)
    output = (proc.stdout + proc.stderr).decode("utf-8", errors="replace")
    matched = re.search(r"^PASS 1920 1080 968 [0-9.]+\s*$", output, re.MULTILINE)
    return proc.returncode == 0 and bool(matched), output[-6000:]


def contact_sheet(preview, destination):
    indices = [f for cut in CUTS[1:-1] for f in (cut-1, cut, cut+1)]
    select = "+".join(f"eq(n,{frame})" for frame in indices)
    filters = f"select='{select}',scale=384:216,setsar=1,tile=3x8:padding=2:color=black"
    result = subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-xerror", "-n",
                             "-protocol_whitelist", "file", "-f", "mov", "-i", str(preview),
                             "-map", "0:v:0", "-an", "-vf", filters, "-frames:v", "1",
                             str(destination)], capture_output=True, timeout=180, check=False)
    require(result.returncode == 0 and destination.is_file() and destination.stat().st_size > 0,
            "FFmpeg не смог извлечь стыки")


def page(review, metrics, findings, verdict, technical, log, checked):
    esc = html.escape

    def button(start, label, end=None):
        return f'<button data-f="{start}" data-end="{end or start+1}">{esc(label)}</button>'

    rows = []
    for i, row in enumerate(metrics["scenes"]):
        worst = row["worst"]
        jumps = [button(worst, f"Кадр {worst}")]
        for span in row.get("spans", [])[:3]:
            a, b = span["start"], span["end"]
            jumps.append(button(a, f"{a}–{b-1}", b))
        css = "issue" if findings[i] else ""
        rows.append(f'<tr class="{css}"><th>{button(CUTS[i], SCENES[i])}</th>'
                    f'<td>{row["drift"]:.4f}</td><td>{esc(", ".join(findings[i]) or "—")}</td>'
                    f'<td>{" ".join(jumps)}</td></tr>')
    cuts = "".join(button(f, str(f)) for f in CUTS[1:-1])
    state = "пройдена" if technical else "не подтверждена"
    ref = "сверен" if checked else "не сверен с файлом"
    return f"""<!doctype html><html lang="ru"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src file:; media-src file:">
<title>Просмотр AIS · {verdict}</title>
<style>
body{{margin:0 auto;padding:20px;max-width:1450px;background:#15191c;color:#f5f2e8;font:16px/1.5 system-ui}}
h1{{font-size:clamp(20px,3vw,34px)}}main{{display:grid;grid-template-columns:1.2fr 1fr;gap:24px}}
section{{min-width:0}}video,img{{width:100%;display:block}}table{{border-collapse:collapse;width:100%;text-align:left}}
td,th{{border-bottom:1px solid #474d51;padding:6px;overflow-wrap:anywhere}}button{{padding:8px;margin:2px;color:inherit;background:#283236;border:1px solid #667575;cursor:pointer;font:inherit}}
button:focus-visible,button:hover{{outline:2px solid #92e4d0}}.issue,strong{{color:#ffb38b}}output{{padding:6px;color:#92e4d0}}pre{{white-space:pre-wrap;overflow-wrap:anywhere}}.scroll{{overflow-x:auto}}
@media(max-width:980px){{main{{display:block}}body{{padding:12px}}}}
</style><h1>AIS · {verdict}</h1>
<p>Техническая проверка {state}. Статус AIS <strong>{esc(review['status'])}</strong>. Референс {ref}.</p>
<main><section><video id="v" src="../preview.mp4" controls preload="metadata"></video>
<p><button id="back">−1 кадр</button><button id="next">+1 кадр</button><output id="f">0 / 967</output></p>
<p>Стыки {cuts}</p>
<p>Выберите кадр или интервал. Стрелки ← и → перемещают на один кадр. Нумерация с нуля. Позиция браузера приблизительна, для точной сверки стыков используйте лист ниже.</p>
</section><section class="scroll"><table><thead><tr><th>Сцена</th><th>Сдвиг</th><th>Замечания</th><th>Фрагменты</th></tr></thead>
<tbody>{''.join(rows)}</tbody></table><p>Порог направления 0,055. Даже при отсутствии флагов нужны просмотр и прослушивание.</p></section></main>
<details><summary>Протокол и хеши</summary><pre>{esc(log)}
preview.mp4 {metrics["previewSha256"]}
Референс {metrics["referenceSha256"]}
Ошибок просмотра {len(review["errors"])}</pre></details>
<h2>Восемь стыков</h2><p>Строки по порядку {", ".join(map(str,CUTS[1:-1]))}. Слева кадр до, в центре первый кадр сцены, справа следующий.</p>
<img src="cuts.png" alt="Восемь рядов по три кадра">
<script>
const v=document.querySelector('#v'),f=document.querySelector('#f');
let limit=Infinity;
function jump(n,end){{
  v.pause();n=Math.max(0,Math.min(967,n));limit=end>n+1?end/30:Infinity;
  v.currentTime=(n+.5)/30;
  if(Number.isFinite(limit))v.play().catch(()=>{{limit=Infinity}});
}}
function update(){{
  f.textContent=Math.min(967,Math.floor(v.currentTime*30))+' / 967';
  if(v.currentTime>=limit){{const stop=limit;limit=Infinity;v.pause();v.currentTime=stop-.5/30}}
  if(!v.paused)requestAnimationFrame(update);
}}
v.addEventListener('play',update);v.addEventListener('seeked',update);
document.querySelectorAll('[data-f]').forEach(b=>b.onclick=()=>jump(+b.dataset.f,+b.dataset.end));
function step(d){{jump(Math.floor(v.currentTime*30)+d)}}
document.querySelector('#back').onclick=()=>step(-1);document.querySelector('#next').onclick=()=>step(1);
document.addEventListener('keydown',e=>{{if(e.target===v||e.altKey||e.ctrlKey||e.metaKey)return;
if(['ArrowLeft','ArrowRight'].includes(e.key)){{e.preventDefault();step(e.key==='ArrowLeft'?-1:1)}}}});
</script></html>"""


def run(root, topic, job, reference=None):
    folder = job_path(root, topic, job)
    preview = child(folder, "preview.mp4")
    review = read_json(child(folder, "review-status.json"))
    metrics = read_json(child(folder, "comparison", "metrics.json"))
    sha = digest(preview)
    findings, verdict = validate(review, metrics, sha, digest(reference) if reference else None)
    technical, log = verify(preview)
    if not technical:
        verdict = "REWORK"
    output = Path(tempfile.mkdtemp(prefix="review-", dir=folder))
    contact_sheet(preview, output / "cuts.png")
    require(digest(preview) == sha, "Во время проверки изменился preview.mp4")
    document = page(review, metrics, findings, verdict, technical, log, reference is not None)
    report = output / "index.html"
    report.write_text(document, encoding="utf-8")
    print(verdict, report)
    return 2 if not technical else int(verdict == "REWORK")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--topic", default="AIS")
    parser.add_argument("--job", required=True)
    parser.add_argument("--reference", type=Path)
    try:
        sys.exit(run(**vars(parser.parse_args())))
    except (ValueError, OSError, subprocess.SubprocessError, OverflowError) as error:
        parser.error(str(error))
