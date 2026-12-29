"""Provider-independent text to checked AIS recipe. No queue or network access."""
import json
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
    spec = node("import {patternPrompt} from './patterns.mjs'; console.log(patternPrompt())")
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


def draft(topic, generate, *, offline=False):
    feedback = ""
    for attempt in range(2):
        raw = generate(instructions(topic, feedback))
        try:
            if not isinstance(raw, str) or len(raw) > 4000:
                raise ValueError("Ожидается короткий JSON")
            answer = json.loads(raw, object_pairs_hook=unique, parse_constant=invalid_number)
            if not isinstance(answer, dict) or set(answer) != {"product", "roles", "cta"}:
                raise ValueError("Нужны только product, roles и cta")
            checked = json.loads(node("""
import {readFileSync} from "node:fs";
import {planFilm} from "./intake.mjs";
try {
 const {product,labels,cta,stage}=await planFilm({topic:"AIS",brief:"+recipe "+readFileSync(0,"utf8")});
 console.log(JSON.stringify({product,labels,cta,stage}));
} catch(e) {
 if(!e.message.startsWith("recipe:"))throw e;
 console.log(JSON.stringify({issue:e.message}));
}
""", answer))
            if "issue" not in checked:
                return checked
            feedback = checked["issue"]
        except ValueError as exc:
            feedback = str(exc)
        if offline or attempt:
            raise ValueError("Бриф отклонён. " + feedback)
