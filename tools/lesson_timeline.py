"""Read-only lesson edit plan. Frame ranges are half-open. No model or media I/O."""
import json
import sys

if __package__:
    from .ais_request import Invalid, MAX_BYTES, STEPS, preview
else:
    from ais_request import Invalid, MAX_BYTES, STEPS, preview

FPS = 30


def plan(raw):
    report = preview(raw)
    request = report["request"]
    brief = request["brief"]
    variants = []
    for output in request["outputs"]:
        variant = output["variant"]
        texts = {
            "opening": brief["opening"][variant],
            "phrase": brief["phrase"],
            "translation_and_pause": brief["translation"],
            "call_to_action": brief["call_to_action"],
        }
        scenes, captions = [], []
        for step in STEPS:
            start, end = brief["timing_sec"][step]
            clip = {"id": step, "in": start * FPS, "out": end * FPS}
            scenes.append({**clip, "text": texts[step]})
            if output["subtitles"]:
                captions.append({**clip, "id": "sub." + step, "scene": step,
                                 "text": texts[step]})
        variants.append({"variant": variant, "resolution": output["resolution"],
                         "frames": output["duration_sec"] * FPS,
                         "tracks": {"scenes": scenes, "subtitles": captions,
                                    "voice": [], "comments": []}})
    return {"schema": "ais.lesson.preview.v1", "status": report["status"],
            "request_id": request["request_id"], "fps": FPS,
            "end_exclusive": True, "scope": request["consent"]["scope"],
            "warning": report["warning"], "variants": variants}


if __name__ == "__main__":
    try:
        result = plan(sys.stdin.buffer.read(MAX_BYTES + 1))
    except Invalid as exc:
        sys.stderr.buffer.write((str(exc) + "\n").encode("utf-8"))
        sys.exit(2)
    sys.stdout.buffer.write((json.dumps(result, ensure_ascii=False, indent=2) + "\n").encode("utf-8"))
