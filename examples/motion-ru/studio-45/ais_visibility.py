"""M03. Read-only checks on decoded 1080p AIS studio frames. Requires FFmpeg and NumPy."""
import argparse
import json
import math
from pathlib import Path
import subprocess
import sys
import numpy as np

FPS = 30
BEAT = 18.75
# Fully visible action windows. Do not treat intentional reveals/wipes as clipping.
BUTTON = (481, 675, (800, 370, 740, 350))
LAST_LINE = (789, 949, (290, 780, 500, 254))


def ease(x, start, end):
    t = min(1., max(0., (x - start) / (end - start)))
    return t * t * (3 - 2 * t)


def button_geometry(frame):
    b = frame / BEAT
    focus = ease(b, 29.73, 31.64)
    scale = 1 + 1.23 * focus + .29 * ease(b, 34.94, 35.88)
    hit = math.exp(-((b - 32) / .14)**2)
    press = math.exp(-((b - 36) / .19)**2)
    return 960 + 484 * (1-focus), 540 + 77 * (1-focus), 49 * scale * (1-.18*hit-.2*press)


def button_margin(image, frame):
    x, y, radius = button_geometry(frame)
    left, top, _, _ = BUTTON[2]
    theta = np.linspace(0, 2 * np.pi, 360, endpoint=False)[:, None]
    ring = radius * np.linspace(.900, .956, 9)[None, :]
    xx = np.rint(x - left + np.cos(theta) * ring).astype(int)
    yy = np.rint(y - top + np.sin(theta) * ring).astype(int)
    if xx.min() < 0 or yy.min() < 0 or xx.max() >= image.shape[1] or yy.max() >= image.shape[0]:
        return 0.
    rgb = image[yy, xx].astype(np.int16)
    blue = (rgb[:, :, 2] - rgb[:, :, 0] > 65) & (rgb[:, :, 2] > 140)
    # Sample the three strokes in button-local coordinates, including its rotation.
    b = frame / BEAT
    angle = 2*math.pi*ease(b, 32, 35.6)
    for end_x,end_y in ((0,22),(-19,-1),(19,-1)):
        sx = np.linspace(0, end_x, 25) * radius / 49
        sy = (np.linspace(-20,end_y,25)+7*ease(b,35.07,35.77))*radius/49
        px = np.rint(x-left + sx*math.cos(angle)-sy*math.sin(angle)).astype(int)
        py = np.rint(y-top + sx*math.sin(angle)+sy*math.cos(angle)).astype(int)
        if (image[py,px].min(axis=1)>174).mean() < .85:
            return 0.
    # Cursor is a designed foreground element at contact. Mask only its polygon.
    b = frame / BEAT
    if 30.73 < b < 32.44:
        focus = ease(b, 30.73, 31.95)
        scale = 1 - .13 * math.exp(-((b-32)/.14)**2)
        u = (xx + left - 1450 + 454*focus) / scale
        v = (yy + top - 995 + 418*focus) / scale
        polygon = [(0,0), (12,55), (23,38), (36,58), (46,51), (33,32), (55,29)]
        cursor = np.zeros_like(blue)
        for (a,c), (d,e) in zip(polygon, polygon[1:]+polygon[:1]):
            cursor ^= ((v>c) != (v>e)) & (u < a + (v-c)*(d-a)/(e-c))
        visible = ~cursor
        expected = visible.sum(axis=1)
        return float(((blue & visible).sum(axis=1) >= np.ceil(expected*.53))[expected >= 4].mean())
    return float((blue.sum(axis=1) >= 5).mean())


def line_cells(frame):
    b = frame / BEAT
    zoom = ease(b, 42.01, 43.46) * (1-ease(b, 46.13, 47.79))
    scale = 1 + .52 * zoom
    x = 960 - 960*scale + 431*zoom - LAST_LINE[2][0]
    y = 540 - 540*scale - 38*zoom + (255+11*54)*scale - LAST_LINE[2][1]
    for j in range(len("render_scene()")):
        left = x + (325+j*16.26)*scale
        yield round(left), round(y-17*scale), round(left+16.26*scale), round(y+18*scale)


def line_margin(image, frame):
    values = []
    for j,(x0,y0,x1,y1) in enumerate(line_cells(frame)):
        if x0 < 0 or y0 < 0 or x1 > image.shape[1] or y1 > image.shape[0]:
            return 0.
        rgb = image[y0:y1,x0:x1,:]
        bright = (rgb[:,:,2] > 148) & (rgb[:,:,1] > 98)
        if bright.mean() > .40:
            return 0.
        if j == len("render_scene()") - 1:
            # Closing parenthesis has ink at the top and bottom and a rightward bow.
            h,w = bright.shape
            for y_start, y_stop in ((.18,.32),(.68,.82)):
                if not bright[round(y_start*h):round(y_stop*h)].any():
                    return 0.
            if not bright[round(.4*h):round(.6*h),round(.52*w):].any():
                return 0.
        values.append(float(bright.mean()))
    return min(values)


def decode(path, window):
    first, last, (left, top, width, height) = window
    count = last - first + 1
    command = ["ffmpeg", "-nostdin", "-v", "error", "-xerror", "-protocol_whitelist", "file", "-threads", "2", "-ss", f"{first/FPS:.9f}",
               "-i", str(path.resolve()), "-map", "0:v:0", "-an", "-frames:v", str(count),
               "-vf", f"crop={width}:{height}:{left}:{top}", "-fps_mode", "passthrough",
               "-pix_fmt", "rgb24", "-f", "rawvideo", "-"]
    with subprocess.Popen(command, stdout=subprocess.PIPE) as proc:
        try:
            for n in range(first, last+1):
                raw = proc.stdout.read(width*height*3)
                if len(raw) != width*height*3:
                    raise ValueError(f"short decode at frame {n}")
                yield n, np.frombuffer(raw, np.uint8).reshape(height, width, 3)
            if proc.wait():
                raise ValueError("decoder failed")
        finally:
            if proc.poll() is None:
                proc.kill()


def check(path):
    probe = json.loads(subprocess.check_output(["ffprobe","-v","error","-protocol_whitelist","file","-select_streams","v:0",
        "-show_entries","stream=width,height,avg_frame_rate,nb_frames","-of","json",str(path.resolve())]))
    s = probe["streams"][0]
    if (s["width"], s["height"], s["avg_frame_rate"], s.get("nb_frames")) != (1920,1080,"30/1","1350"):
        raise ValueError("expected 1920x1080, 30 fps, 1350 frames")
    report = {}
    for key, window, fn, threshold in [
        ("button", BUTTON, button_margin, .94), ("last_line", LAST_LINE, line_margin, .01)]:
        scores = {f: fn(frame, f) for f, frame in decode(path, window)}
        worst = min(scores, key=scores.get)
        report[key] = dict(frames=len(scores), minimum=scores[worst], worst_frame=worst,
                           threshold=threshold, failures=[f for f,v in scores.items() if v < threshold])
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("videos", nargs="+", type=Path)
    args = parser.parse_args()
    try:
        reports = {str(p): check(p) for p in args.videos}
    except (OSError, ValueError, KeyError, TypeError, ZeroDivisionError, subprocess.SubprocessError) as err:
        print(f"Visibility check failed: {err}", file=sys.stderr)
        return 1
    print(json.dumps(reports, indent=2))
    return int(any(r["failures"] for v in reports.values() for r in v.values()))


if __name__ == "__main__":
    raise SystemExit(main())
