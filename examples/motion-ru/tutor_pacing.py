"""Read-only timing review of the rescheduling lesson. Does not fit content by retiming."""
import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools.ais_request import Invalid, MAX_BYTES, unique
from tools.lesson_timeline import plan
from tutor_shots import direct

# Cut-specific editorial decisions. Each beat includes its entry and exit.
BEATS = {
    "opening": [("conflict", 7, None)],
    "phrase": [("listen", 6, None), ("move", 6, "Thursday → Friday")],
    "translation_and_pause": [
        ("meaning", 6, None),
        ("challenge", 3, "А если в понедельник?"),
        ("repeat", 5, ""),
        ("answer", 5, "Could we move our call to Monday?"),
    ],
    "call_to_action": [("invite", 7, None)],
}
SPOKEN = {name for items in BEATS.values() for name, _, _ in items} - {"repeat", "move"}


def review(raw, voice=None, cps=12):
    """voice maps variant to measured take lengths in frames, excluding gaps."""
    timeline = plan(raw)
    fps = timeline["fps"]
    if type(cps) is not int or cps < 1:
        raise Invalid("Нужна положительная скорость чтения")
    variants = {v["variant"] for v in timeline["variants"]}
    if voice is not None and (not isinstance(voice, dict) or set(voice) != variants):
        raise Invalid("Проверьте варианты замеров речи")
    issues = []
    for version in timeline["variants"]:
        variant = version["variant"]
        takes = {} if voice is None else voice[variant]
        if voice is not None and (not isinstance(takes, dict) or set(takes) != SPOKEN
                                  or any(type(n) is not int or n <= 0 for n in takes.values())):
            raise Invalid("Нужны длины всех реплик в кадрах, без паузы и движения")
        tracks = version["tracks"]
        copy = {item["scene"]: item["text"] for item in tracks["subtitles"]}
        if copy.get("phrase") != "Could we move our call to Friday?":
            raise Invalid("Для этого монтажа нужны субтитры и исходная фраза о пятнице")
        beats = []
        for scene in tracks["scenes"]:
            cursor = scene["in"]
            for name, seconds, override in BEATS[scene["id"]]:
                end = cursor + fps * seconds
                text = copy[scene["id"]] if override is None else override
                # Allow 0.3 s on either side for motion. Never consume the silent reply.
                guard = round(fps * 0.3) if text else 0
                needed = (len(text) * fps + cps - 1) // cps
                available = end - cursor - 2 * guard
                deficit = max(needed, takes.get(name, 0)) - available
                if deficit > 0:
                    issues.append({"variant": variant, "beat": name, "missing_frames": deficit})
                beats.append({"id": name, "scene": scene["id"], "in": cursor, "out": end,
                              "text": text, "steady": [cursor + guard, end - guard],
                              "reading_frames": needed, "speech_frames": takes.get(name)})
                cursor = end
            if cursor != scene["out"]:
                raise Invalid("Несовпадение монтажа и границы сцены " + scene["id"])
        if version["frames"] != 45 * fps:
            raise Invalid("Требуется монтаж на 45 секунд")
        # Replace the coarse translation caption: it must disappear before practice.
        tracks["subtitles"] = [
            {"id": "sub." + b["id"], "scene": b["scene"], "text": b["text"],
             "in": b["steady"][0], "out": b["steady"][1]}
            for b in beats if b["text"]
        ]
        tracks["beats"] = beats
        version["direction"] = direct(beats)
    timeline.update(schema="ais.lesson.pacing.v1", issues=issues, characters_per_second=cps,
                    pacing="REWORK" if issues else "NEEDS_VOICE_TIMES" if voice is None else "TIMING_OK")
    return timeline


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--voice-frames", type=Path)
    parser.add_argument("--cps", type=int, default=12)
    args = parser.parse_args()
    try:
        raw = Path(__file__).with_name("tutor-ad-45.json").read_bytes()
        times = None if not args.voice_frames else json.loads(
            args.voice_frames.read_text("utf-8-sig"), object_pairs_hook=unique)
        report = review(raw, times, args.cps)
    except (Invalid, OSError, ValueError) as error:
        parser.error(str(error))
    sys.stdout.buffer.write((json.dumps(report, ensure_ascii=False, indent=2) + "\n").encode())
    sys.exit(2 if report["issues"] else 0)
