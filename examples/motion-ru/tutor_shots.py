"""Compile shot boundaries and reusable camera states for the tutor animatic."""
from pathlib import Path
import json
from hashlib import sha256


def direct(beats, spec=None):
    if spec is None:
        spec = json.loads(Path(__file__).with_name("tutor-shots.json").read_bytes())
    states = spec["states"]
    layout = {key:spec[key] for key in ("reference", "palette", "light", "safe_box")}
    shots = []
    for beat, (name, start, end, action) in zip(beats, spec["shots"], strict=True):
        if beat["id"] != name or (shots and shots[-1]["exit"] != states[start]):
            raise ValueError(f"Стык не согласован перед {name}")
        if name == "repeat" and (states[start] != states[end] or states[end][3] is not None or beat["text"]):
            raise ValueError("В паузе не должно быть ответа")
        shot = dict(id=name, entry=states[start], exit=states[end], action=action,
                    frames=[beat["in"], beat["out"]])
        # Include overlay and timing, but never leak the actual copy to a model.
        material = json.dumps([layout, shot, beat], ensure_ascii=False, sort_keys=True)
        shot["plan_hash"] = sha256(material.encode()).hexdigest()
        shots.append(shot)
    return dict(layout=layout, shots=shots)
