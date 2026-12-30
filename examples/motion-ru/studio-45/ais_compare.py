"""Read-only, 30 fps AIS motion triage. Reports in 8-bit grey levels, not a safety test."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

import numpy as np

from ais_timing import COUNT, FPS, HERE, SCENES, source_windows

WIDTH, HEIGHT = 320, 180
FILTER = f"scale={WIDTH}:{HEIGHT}:flags=area,format=gray"


def decode(video):
    """Emit one buffer per decoded video frame, without fps conversion or writing files."""
    args = ["ffmpeg", "-v", "error", "-xerror", "-nostdin", "-protocol_whitelist", "file",
            "-threads", "2", "-i", str(video.resolve(strict=True)), "-map", "0:v:0",
            "-an", "-sn", "-dn", "-vf", FILTER, "-fps_mode", "passthrough",
            "-pix_fmt", "gray", "-f", "rawvideo", "pipe:1"]
    with subprocess.Popen(args, stdout=subprocess.PIPE) as proc:
        try:
            while data := proc.stdout.read(WIDTH * HEIGHT):
                if len(data) != WIDTH * HEIGHT:
                    raise ValueError(f"{video.name}: truncated frame")
                yield np.frombuffer(data, dtype=np.uint8)
        finally:
            proc.stdout.close()
            if proc.poll() is None and proc.wait() != 0:
                raise ValueError(f"{video.name}: decode failed")
        if proc.returncode:
            raise ValueError(f"{video.name}: ffmpeg returned {proc.returncode}")


def measure(frames):
    """Index i represents the transition i-1 -> i. Index zero is a sentinel."""
    mad, luma, skip = [0.0], [], [0.0, 0.0]
    older = last = None
    for arr in frames:
        current = np.asarray(arr, dtype=np.int16)
        luma.append(float(current.mean()))
        if last is not None:
            if current.shape != last.shape:
                raise ValueError("inconsistent frame sizes")
            mad.append(float(np.abs(current-last).mean()))
        if older is not None:
            skip.append(float(np.abs(current-older).mean()))
        older, last = last, current
    if len(luma) < 3:
        raise ValueError("need at least three frames")
    return mad, luma, skip


def peak(mad, start, stop):
    """Include entry and exit transitions of [start, stop) when available."""
    i = max(range(max(1, start), min(stop+1, len(mad))), key=mad.__getitem__)
    return {"from": i-1, "to": i, "seconds": round(i/FPS, 6), "mad": round(mad[i], 6)}


def motion(mad, threshold):
    start = None
    for i in range(1, len(mad)+1):
        active = i < len(mad) and mad[i] >= threshold
        if active and start is None:
            start = i
        elif not active and start is not None:
            yield [start, i]
            start = None


def flashes(mad, luma, skip, level, ratio):
    # A -> B -> A': signed brightness reverses, both steps are large and A' resembles A.
    for i in range(1, len(mad)-1):
        rise = luma[i] - luma[i-1]
        fall = luma[i+1] - luma[i]
        lower = min(abs(rise), abs(fall))
        if rise*fall < 0 and lower >= level and skip[i+1] <= ratio * min(mad[i], mad[i+1]):
            yield {"frame": i, "seconds": round(i/FPS, 6), "direction": "light" if rise > 0 else "dark",
                   "brightness_change": round(lower, 6), "return_mad": round(skip[i+1], 6)}


def summarize(frames, windows, threshold=1.0, level=5.0, ratio=0.4):
    mad, luma, skip = measure(frames)
    if len(mad) != COUNT:
        raise ValueError(f"expected {COUNT} frames, decoded {len(mad)}")
    overlaps = {}
    for previous, following in zip(SCENES, SCENES[1:]):
        start, stop = windows[following][0], windows[previous][1]
        overlaps[f"{previous}/{following}"] = {"interval": [start, stop], "peak": peak(mad, start, stop)}
    intervals = list(motion(mad, threshold))
    return dict(frames=len(mad), mean_mad=round(sum(mad[1:])/(len(mad)-1), 6),
                peak=peak(mad, 0, len(mad)), overlaps=overlaps,
                active_transitions=sum(b-a for a, b in intervals), motion_intervals=intervals,
                single_frame_candidates=list(flashes(mad, luma, skip, level, ratio)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("videos", nargs="+", type=Path)
    parser.add_argument("--master", type=Path, default=HERE / "master.cjs")
    parser.add_argument("--motion", type=float, default=1.0)
    parser.add_argument("--flash", type=float, default=5.0)
    parser.add_argument("--return-ratio", type=float, default=0.4)
    args = parser.parse_args()
    if not (0 < args.motion <= 255 and 0 < args.flash <= 255 and 0 <= args.return_ratio <= 1):
        parser.error("motion and flash must be in (0,255], return-ratio in [0,1]")
    try:
        windows = source_windows(args.master.read_text(encoding="utf-8"))
        results = [dict(video=str(path), **summarize(decode(path), windows,
                                                     args.motion, args.flash, args.return_ratio))
                   for path in args.videos]
    except (OSError, ValueError, subprocess.SubprocessError) as err:
        print(str(err), file=sys.stderr)
        return 1
    print(json.dumps(dict(filter=FILTER, fps_assumed=FPS, interval_convention="[start,stop), transition i-1 to i",
                          overlap_peaks_include_exit=True, motion_min_mad=args.motion,
                          flash_min_brightness_change=args.flash, flash_max_return_ratio=args.return_ratio,
                          videos=results), indent=2, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
