"""Provider-independent text to checked AIS recipe. No queue or network access."""
import json
import re
from pathlib import Path
import subprocess

HERE = Path(__file__).resolve().parent


def node(code, data=None):
    return subprocess.run(
        ["node", "--input-type=module", "-e", code], cwd=HERE,
        input=json.dumps(data), encoding="utf8", capture_output=True,
        check=True, timeout=20).stdout


def instructions(topic, feedback=""):
    if not topic.strip() or len(topic) > 4000:
        raise ValueError("Нужна идея до 4000 знаков")
    spec = node("""import {patternPrompt} from './patterns.mjs';
import {readFileSync} from "node:fs";
console.log(patternPrompt(JSON.parse(readFileSync(0,"utf8"))))""", topic)
    prompt = spec + json.dumps({"topic": topic}, ensure_ascii=False)
    if feedback:
        prompt += "\nОшибка предыдущего ответа: " + feedback + ". Дай исправленный JSON."
    return prompt


def unique(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError("Duplicate key")
    return result


def invalid_number(_):
    raise ValueError("Ожидается JSON без NaN и Infinity")


def decode_answer(raw):
    if not isinstance(raw, str) or len(raw)>4000:
        raise ValueError("Ожидается короткий JSON")
    block = re.fullmatch(r"```(?:json)?\s*\n(.*?)\n\s*```", raw.strip(), re.I | re.S)
    answer = json.loads(block[1] if block else raw, object_pairs_hook=unique, parse_constant=invalid_number)
    if isinstance(answer, dict) and len(answer)==8 and {"product","cta"} <= answer.keys() and "roles" not in answer:
        answer = {"product":answer.pop("product"),"cta":answer.pop("cta"),"roles":answer}
    if not isinstance(answer, dict) or set(answer)!={"product","roles","cta"}:
        raise ValueError("Нужны только product, roles и cta")
    return answer


def evaluate(topic, answer=None):
    return json.loads(node("""
import {readFileSync} from "node:fs";
import {planFilm} from "./intake.mjs";
import {assess,explicitBrief} from "./patterns.mjs";
const {topic,answer}=JSON.parse(readFileSync(0,"utf8"));
const recipe=answer??explicitBrief(topic);
if(!recipe)console.log("null");
else try {
 const {product,labels,cta,stage}=await planFilm({topic:"AIS",brief:"+recipe "+JSON.stringify(recipe)});
 const result={product,labels,cta,stage};
 const report=assess(topic,answer?answer.roles:null,result);
 console.log(JSON.stringify({report,result:report.ok?result:null}));
} catch(e) {
 if(!e.message.startsWith("recipe:"))throw e;
 console.log(JSON.stringify({report:{ok:false,issues:[e.message]},result:null}));
}
""", dict(topic=topic,answer=answer)))


def draft(topic, generate, *, offline=False, audit=None):
    if not topic.strip() or len(topic)>4000:
        raise ValueError("Нужна идея до 4000 знаков")
    if not offline and "→" in topic:
        ready = evaluate(topic)
        if ready:
            if audit is not None:
                audit.append(ready["report"])
            if not ready["result"]:
                raise ValueError("; ".join(ready["report"]["issues"]))
            return ready["result"]
    feedback = ""
    for attempt in range(2):
        raw = generate(instructions(topic, feedback))
        try:
            answer = decode_answer(raw)
            checked = evaluate(topic,answer)
            if audit is not None:
                audit.append(checked["report"])
            if checked["result"]:
                return checked["result"]
            feedback = "; ".join(checked["report"]["issues"])
        except ValueError as exc:
            feedback = str(exc)
            if audit is not None:
                audit.append({"ok": False, "issues": [feedback]})
        if offline or attempt:
            raise ValueError("Бриф отклонён. " + feedback)
