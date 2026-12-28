"""Opt-in synthetic benchmark. No customer data, no tools, no paid fallback."""
import concurrent.futures, http.client, json, os, shutil, subprocess, sys, tempfile, time
from pathlib import Path

HERE=Path(__file__).resolve().parent
MODELS={"ember":"opencode/muse-ember-1.1-free","subq":"opencode/subq-savant-1.4-free","local":"qwen4-35b-a3b"}
CASES=["студия керамики, покажи создание вазы","плеер подкастов, покажи управление","городской парк, покажи маршрут"]

def ask(key,topic,feedback=""):
    model=MODELS[key]
    prompt=("Только один JSON без markdown, без команд и инструментов. Реклама на русском. "
            'Формат {"product":"заголовок","labels":["а","б","в","г","д","е"],"cta":"призыв","stage":"story"}. '
            "Заголовок до 33 символов. Шесть разных конкретных подписей до 12 символов каждая. Призыв до 22. "
            "Не придумывай названия компаний, числа и сроки. Выбери stage по смыслу: craft для изготовления, interface для приложения, story для маршрута. Тема: "+topic)
    if feedback:
        prompt+="\nОшибка предыдущего ответа: "+feedback+". Дай исправленный JSON, подписи из одного короткого слова."
    if key=="local":
        conn=http.client.HTTPConnection("127.0.0.1",8090,timeout=140)
        try:
            conn.request("POST","/v1/chat/completions",json.dumps(dict(model=model,temperature=.1,
                reasoning_effort="max",reasoning_budget_tokens=1050,max_tokens=1600,
                messages=[dict(role="user",content=prompt)])),{"Content-Type":"application/json"})
            res=conn.getresponse()
            if res.status!=200: raise ValueError("local HTTP "+str(res.status))
            result=json.loads(res.read(131072))
            if result["model"]!=model: raise ValueError("wrong model")
            return result["choices"][0]["message"]["content"]
        finally:
            conn.close()
    if os.getenv("AIS_BENCH_DIRECT")=="1":
        conn=http.client.HTTPSConnection("opencode.ai",timeout=75)
        try:
            conn.request("POST","/inference/openai/v1/chat/completions",
                json.dumps(dict(model=model.split("/")[1],max_completion_tokens=2000,
                                messages=[dict(role="user",content=prompt)])),
                {"Content-Type":"application/json","Authorization":"Bearer public"})
            res=conn.getresponse()
            raw=res.read(131072)
            if res.status!=200:raise ValueError("OpenCode HTTP "+str(res.status))
            parsed=json.loads(raw)
            if model.split("/")[1].removesuffix("-free") not in parsed.get("model",""):
                raise ValueError("wrong model")
            return parsed["choices"][0]["message"]["content"]
        finally:
            conn.close()
    exe=Path(shutil.which("opencode")).resolve()
    if exe.suffix.lower() in (".cmd",".bat"):
        exe=exe.parent/"node_modules/opencode-ai/bin/opencode.exe"
    env=dict(os.environ,OPENCODE_CONFIG_CONTENT=json.dumps({"permission":{"*":"deny"},"instructions":[],"small_model":model}),
             OPENCODE_DISABLE_PROJECT_CONFIG="1",OPENCODE_DISABLE_CLAUDE_CODE="1")
    with tempfile.TemporaryDirectory() as work:
        p=subprocess.run([exe,"run","--print-logs","--format","json","-m",model],cwd=work,env=env,
            input=prompt,encoding="utf-8",errors="replace",capture_output=True,timeout=120)
    events=[json.loads(line) for line in p.stdout.splitlines() if line.startswith("{")]
    if any(e.get("type")=="tool_use" for e in events):raise ValueError("tool request")
    text="".join(e["part"]["text"] for e in events if e.get("type")=="text")
    if not text:
        log=p.stdout+p.stderr
        reason=next((x for x in ["429","rate limit","unauthorized","403","not found","unavailable","timeout","401","quota","disabled","400","502","503"] if x in log.lower()),"no text")
        raise ValueError("OpenCode "+reason)
    return text

def grade(recipe,i):
    payload=json.dumps(dict(recipe=recipe,expected=["craft","interface","story"][i]))
    return json.loads(subprocess.run(["node",HERE/"recipe-grade.mjs"],input=payload,
        encoding="utf8",capture_output=True,check=True,timeout=20).stdout)

def run(key):
    for i,topic in enumerate(CASES):
        start=time.monotonic()
        row=dict(model=MODELS[key],case=i)
        try:
            row["attempts"]=[]
            feedback=""
            for attempt in range(2):
                reply=ask(key,topic,feedback)
                try:
                    data=json.loads(reply) if isinstance(reply,str) and len(reply)<=2000 else None
                except json.JSONDecodeError:
                    data=None
                result=grade(data,i)
                row["attempts"].append(result)
                if result["ok"]:
                    row["recipe"]=data
                    break
                feedback=result["issue"]
            else: row["error"]="invalid recipe"
        except subprocess.TimeoutExpired as e:
            row["error"]="quota exhausted" if b"Free usage limit reached" in (e.stderr or b"") else "timeout"
        except Exception as e:
            row["error"]=str(e) if type(e)==ValueError else type(e).__name__
        row["seconds"]=round(time.monotonic()-start,1)
        (out/f"{key}-{i}.json").write_text(json.dumps(row,ensure_ascii=False),encoding="utf8")
        print(key,i,row.get("error","JSON"),row["seconds"],flush=True)
        if row.get("error","").startswith("OpenCode") or row.get("error") in ("ConnectionRefusedError","quota exhausted","timeout"):break

if __name__=="__main__":
    keys=sys.argv[1:] or list(MODELS)
    if not set(keys)<=MODELS.keys():raise SystemExit("unknown model")
    out=HERE/"checks"/("models-"+str(time.time_ns()))
    out.mkdir(parents=True)
    print(out.name,flush=True)
    with concurrent.futures.ThreadPoolExecutor(3) as pool:list(pool.map(run,keys))
