"""Read-only check of the AIS 45 s edit. No JS execution or media output."""
import argparse
from fractions import Fraction
import json
from pathlib import Path
import re
import subprocess
import sys

HERE = Path(__file__).resolve().parent
FPS, COUNT = 30, 1350
BEAT = Fraction(5, 8)
# Locked dispatch windows, in frames [start, stop). Glow is an overlay.
WINDOWS = {
    "intro": (0, 190), "net": (160, 460), "portal": (413, 475),
    "scene": (451, 746), "editor": (686, 967), "glow": (943, 968),
    "tree": (950, 1201), "field": (1175, 1350),
}
SCENES = tuple(key for key in WINDOWS if key != "glow")


# Both master variants share this dispatch. Keep the entire sequence pinned:
# checking only the outer beats misses early exits and local time remapping.
DRAW = """function draw(t){let b=t/.625;c.reset();c.lineJoin='round';c.lineCap='round';rect(0,0,W,H,ink)
 if(b<24.5){glow(990+336*sin(b*.35),490+147*cos(.4*b),1190,'#18357b',.26);glow(340,960,700,'#225aaa',.09);if(b<10.1)intro(b);if(b>8.48)net(b)}
 if(b>22&&b<25.3)portal(b)
 if(b>24&&b<39.74)scene(b)
 if(b>36.58&&b<51.57)editor(b)
 if(b>50.24&&b<51.61)glow(1424,542,760,'#79daff',.55*gauss((b-50.84)/.29))
 if(b>50.64&&b<64.04)at(-W*ease(b,62.66,64),0,1,0,1,()=>tree(b-28+.52*ease(b,51.25,54.1)-.52*ease(b,59,62.66)))
 if(b>62.66)field(b)
}"""


def draw_tokens(text):
    """Ignore formatting while retaining string contents and token boundaries."""
    return re.findall(r"'[^']*'|[A-Za-z_$][\w$]*|\d*\.\d+|\d+|&&|=>|\S", text)


def verify_dispatch(source):
    start = list(re.finditer(r"(?m)^[ \t]*function\s+draw\s*\(", source))
    stop = list(re.finditer(r"(?m)^[ \t]*async\s+function\s+render\s*\(", source))
    if len(start) != 1 or len(stop) != 1:
        raise ValueError("master: expected one draw and one render declaration")
    body = source[start[0].start():stop[0].start()]
    if draw_tokens(body) != draw_tokens(DRAW):
        raise ValueError("master: draw dispatch or local timing changed")


def source_windows(source):
    """Parse only the supported draw dispatch. Reject unfamiliar JS syntax."""
    verify_dispatch(source)
    js = re.sub(r"\s+", "", source)
    marker = "functiondraw(t){letb=t/.625;"
    if js.count(marker) != 1 or js.count("for(letf=0;f<1350;f++){draw(f/30);") != 1:
        raise ValueError("master: expected 0.625 s beats and 1350 draws at 30 fps")
    body = js.split(marker)[1].split("asyncfunctionrender()")[0]
    number = r"(\d+(?:\.\d+)?)"
    opening = re.search(
        rf"if\(b<{number}\)\{{[^{{}}]*?if\(b<{number}\)intro\(b\);if\(b>{number}\)net\(b\)\}}",
        body,
    )
    if not opening:
        raise ValueError("master: unsupported intro/net dispatch")
    end, intro, net = map(Fraction, opening.groups())
    rules = {"intro": (None, min(intro, end)), "net": (net, end)}
    tail = body[opening.end():]
    for name in ("portal", "scene", "editor", "glow", "tree"):
        call = {"glow": r"glow\(", "tree": r"at\([^;{}]*?=>tree\("}.get(name, name + r"\(b\)")
        match = re.match(rf"if\(b>{number}&&b<{number}\){call}", tail)
        if not match:
            raise ValueError(f"master: unsupported {name} dispatch")
        rules[name] = tuple(map(Fraction, match.groups()))
        tail = tail[match.end():]
        if name in ("tree", "glow"):
            tail = tail[tail.index("if("):]
    field = re.fullmatch(rf"if\(b>{number}\)field\(b\)\}}", tail)
    if not field:
        raise ValueError("master: unsupported field dispatch")
    rules["field"] = (Fraction(field[1]), None)

    windows = {}
    for name, (lower, upper) in rules.items():
        # Strict > starts on the first frame AFTER an exact beat boundary.
        start = 0 if lower is None else int(lower * BEAT * FPS) + 1
        stop = COUNT if upper is None else -int((-upper * BEAT * FPS) // 1)
        if (start, stop) != WINDOWS[name]:
            raise ValueError(f"master: {name} [{start},{stop}) expected {WINDOWS[name]}")
        windows[name] = (start, stop)
    return windows


def probe(video):
    command = [
        "ffprobe", "-v", "error", "-protocol_whitelist", "file",
        "-select_streams", "v:0", "-show_frames", "-show_entries",
        "stream=time_base,duration_ts,avg_frame_rate,nb_frames:frame=pts,duration,pkt_duration",
        "-of", "json", "-i", str(video.resolve(strict=True)),
    ]
    run = subprocess.run(command, capture_output=True, timeout=120, check=True)
    if run.stderr:
        raise ValueError("ffprobe reported decoding errors")
    return json.loads(run.stdout)


def audit(source, metadata, video, trace=False):
    windows = source_windows(source)
    stream, = metadata["streams"]
    tick = Fraction(stream["time_base"])
    frames = metadata["frames"]
    if (tick <= 0 or Fraction(stream["avg_frame_rate"]) != FPS
            or int(stream["duration_ts"]) * tick != 45
            or int(stream["nb_frames"]) != COUNT or len(frames) != COUNT):
        raise ValueError("video: expected exactly 1350 frames, 30 fps, 45 seconds")
    records = []
    for i, frame in enumerate(frames):
        pts = frame.get("pts")
        length = frame.get("duration", frame.get("pkt_duration"))
        if type(pts) is not int or pts * tick != Fraction(i, FPS):
            raise ValueError(f"frame {i}: invalid PTS {pts}")
        if type(length) is not int or length * tick != Fraction(1, FPS):
            raise ValueError(f"frame {i}: invalid duration {length}")
        active = [name for name, (left, right) in windows.items() if left <= i < right]
        if not any(name in SCENES for name in active):
            raise ValueError(f"frame {i}: uncovered")
        if trace:
            records.append(dict(frame=i, pts=pts, seconds=str(pts * tick),
                                beat=str(pts * tick / BEAT), layers=active))
    joins = {}
    for a, b in zip(SCENES, SCENES[1:]):
        start, stop = windows[b][0], windows[a][1]
        if not 0 < start < stop < COUNT:
            raise ValueError(f"missing overlap {a}/{b}")
        joins[f"{a}/{b}"] = dict(start=start, stop=stop, frames=stop-start,
                                 pts=[frames[j]["pts"] for j in (start-1, start, stop-1, stop)])
    # The video label keeps per-video timing reports distinguishable, as in
    # compare.json and visibility.json.
    report = dict(video=str(video), frames=len(frames), seconds=45, fps=FPS,
                  time_base=str(tick), first_pts=frames[0]["pts"],
                  last_pts=frames[-1]["pts"], windows=windows, overlaps=joins)
    if trace:
        report["trace"] = records
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--master", type=Path, default=HERE / "master.cjs")
    parser.add_argument("--video", type=Path, default=HERE / "AIS-studio.mp4")
    parser.add_argument("--trace", action="store_true", help="include each decoded frame PTS")
    args = parser.parse_args()
    try:
        result = audit(args.master.read_text(encoding="utf-8"), probe(args.video),
                       args.video, args.trace)
    except (OSError, ValueError, KeyError, TypeError, ZeroDivisionError, subprocess.SubprocessError) as err:
        print(f"Timing check failed: {err}", file=sys.stderr)
        return 1
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
