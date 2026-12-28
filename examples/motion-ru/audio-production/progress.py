"""One local, read-only view over the active download and one-shot queue."""
import argparse
from collections import deque
from datetime import datetime
import html
import json
from pathlib import Path
import time
from produce import MODELS


def load(path):
    try:
        return json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError,ValueError):
        return {}


def size(path):
    try:
        return path.stat().st_size
    except OSError:
        return 0


def measure(root):
    runtime=root/"data/ais-audio"
    rows=[]
    for name,(expected,key) in MODELS.items():
        path=root/name
        actual=size(path)
        partial=size(path.with_suffix(".safetensors.part"))
        chunks=load(runtime/"transfers"/key[:12]/"status.json").get("received",0)
        rows.append((min(max(actual,partial,chunks),expected),expected,actual==expected))
    return rows,load(runtime/"run-status.json")


def page(rows,job,rate,stalled):
    stage=job.get("stage","waiting")
    title={"waiting":"Ожидание запуска","downloading":"Загрузка моделей","verifying":"Проверка SHA-256",
           "isolated_queue":"Генерация в очереди AIS","NEEDS_INDEPENDENT_REVIEW":"Проба готова к просмотру",
           "REWORK":"Требуется проверка","paused":"Остановлено"}.get(stage,"Проверка состояния")
    total=sum(x[1] for x in rows)
    done=sum(x[0] for x in rows)
    now=datetime.now().strftime("%d.%m.%Y %H:%M:%S")
    summary="Собираю замеры скорости"
    if stage!="downloading":
        summary=html.escape(str(job.get("error",job.get("preview",job.get("device","")))))
        if stage=="NEEDS_INDEPENDENT_REVIEW" and job.get("audition"):
            review=Path(job["audition"])
            if review.is_absolute() and review.name=="audition.html" and review.is_file():
                summary+='<br><a style="color:#75decf" href="'+html.escape(review.as_uri())+'">Прослушать по репликам</a>'
    elif stalled:
        summary="За 5 минут нет новых данных. Проверьте соединение и журнал загрузки."
    elif rate>0:
        minutes=round((total-done)/rate/60)
        summary=f"{rate/1e6:.2f} МБ/с · до конца загрузки примерно {minutes//60} ч {minutes%60} мин"
    panels=""
    for title2,(bytes_,goal,complete) in zip(["Qwen3 VoiceDesign","Речевой токенизатор","ACE-Step 1.5 Turbo"],rows):
        panels+=f'<section><b>{title2}</b><span>{bytes_/1e9:.2f} / {goal/1e9:.2f} ГБ</span><progress max="{goal}" value="{bytes_}"></progress></section>'
    return f"""<!doctype html><html lang="ru"><meta charset="utf-8"><meta http-equiv="refresh" content="30">
<meta name="viewport" content="width=device-width, initial-scale=1"><title>AIS · локальная генерация</title>
<style>body{{margin:8vh auto;padding:0 6vw;max-width:760px;background:#10141b;color:#f1f3f6;font:17px/1.6 system-ui;overflow-wrap:anywhere}}header,small{{color:#a7bac9}}h1{{line-height:1.15}}section{{padding:22px 0;border-top:1px solid #374354}}span{{float:right;color:#c1d9e8}}progress{{display:block;width:100%;margin-top:16px;height:12px;accent-color:#58d4c3}}strong{{display:block;font-size:52px;color:#75decf}}@media(max-width:550px){{span{{float:none;display:block}}}}</style>
<header>AIS · Локальная генерация</header><h1>{title}</h1>
<strong>{100*done/total:.1f}%</strong>Вес моделей · {done/1e9:.2f} из {total/1e9:.2f} ГБ
<p>{summary}</p>{panels}
<small>Замер {now} · обновление каждые 30 с. Процент учитывает только загрузку. Время синтеза, монтажа и просмотра в оценку не входит.</small></html>"""


if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("--root",type=Path,required=True)
    args=p.parse_args()
    target=args.root/"data/ais-audio/status.html"
    history=deque(maxlen=21)
    for n in range(4560):
        rows,job=measure(args.root)
        t=time.monotonic()
        current=sum(x[0] for x in rows)
        history.append((t,current))
        delta,prior=history[0]
        rate=(current-prior)/max(1,t-delta)
        stalled=len(history)>=11 and history[-11][1]==current
        temp=target.with_suffix(".new")
        temp.write_text(page(rows,job,rate,stalled),encoding="utf8")
        try:
            temp.replace(target)
        except PermissionError:
            pass
        if job.get("stage") in ("NEEDS_INDEPENDENT_REVIEW","REWORK","paused"):
            break
        time.sleep(30)
