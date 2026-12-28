"""Technical checks for completed AIS outputs. No model or network required."""
from __future__ import annotations

import argparse
import hashlib
import time
import json
import math
import os
from pathlib import Path
import re
import statistics
import subprocess
import sys
import uuid
from collections import Counter
from fractions import Fraction

KINDS = ("motion", "video", "voice")
CUTS = (75, 135, 270, 360, 510, 555, 675, 840)
FRAMES = 968
FPS = 30
PIXELS = 160 * 90
MAX_SECONDS = 3600
FORMATS = "mov,matroska,webm,wav,mp3,flac,ogg,aac,avi"
REASONS = {"missing_stream", "decoder", "duration", "motion_format", "scene",
           "sync", "silence", "peak", "loudness", "timeout", "tool_missing"}
RANGES = {"duration_ms": (1, MAX_SECONDS * 1000), "frames": (0, 10000000),
          "width": (1, 65535), "height": (1, 65535), "fps": (0, 100000),
          "lufs": (-100, 100), "true_peak_dbtp": (-200, 100),
          "cuts_checked": (0, 8), "max_cut_delta": (0, 255), "sync_ms": (0, 3600000)}
AUDIO = {"lufs", "true_peak_dbtp"}
VIDEO = {"frames", "width", "height", "fps"}
FIELDS = {"motion": set(RANGES), "video": VIDEO | {"duration_ms"},
          "voice": AUDIO | {"duration_ms"}}


class CheckError(Exception):
    pass


def check(valid, reason):
    if not valid:
        raise CheckError(reason)


def command(args):
    # No shell, no ffmpeg reports or personal data written to the public result.
    env = os.environ.copy()
    env.pop("FFREPORT", None)
    env["LC_ALL"] = "C"
    process = subprocess.run(args, stdin=subprocess.DEVNULL, capture_output=True,
                             timeout=300, env=env, check=False)
    check(process.returncode == 0, "decoder")
    return process


def inspect_audio(source, index, metrics, motion):
    proc = command(["ffmpeg", "-nostdin", "-hide_banner", "-nostats", "-xerror",
                    *source, "-map", f"0:{index}", "-map_metadata", "-1",
                    "-af", "ebur128=peak=true:framelog=verbose", "-f", "null", "-"])
    summary = proc.stderr.decode("utf8", "replace").rsplit("Summary:", 1)[-1]
    result = re.search(r"I:\s+(-?[\d.]+) LUFS.*?Peak:\s+(-?[\d.]+|-inf) dBFS", summary, re.S)
    check(result, "decoder")
    loudness, peak = map(float, result.groups())
    check(math.isfinite(peak) and peak > -60 and loudness > -70, "silence")
    metrics.update(lufs=loudness, true_peak_dbtp=peak)
    check(peak <= -1 if motion else peak < 0, "peak")
    if motion:
        check(abs(loudness + 16) <= 1, "loudness")


def inspect_cuts(data, metrics):
    def difference(left, right):
        a = data[left * PIXELS:(left + 1) * PIXELS]
        b = data[right * PIXELS:(right + 1) * PIXELS]
        return sum(abs(x - y) for x, y in zip(a, b)) / PIXELS

    # As in verify.mjs, sample each pair in the seven-frame boundary window.
    deltas = [max(difference(f - 1, f) for f in range(c - 3, c + 4)) for c in CUTS]
    metrics.update(cuts_checked=len(deltas), max_cut_delta=round(max(deltas), 3))
    check(max(deltas) < 52, "scene")
    for start, end in zip((0, *CUTS), (*CUTS, FRAMES)):
        middle = (start + end) // 2
        a = data[start * PIXELS:(start + 1) * PIXELS]
        b = data[middle * PIXELS:(middle + 1) * PIXELS]
        check(sum(abs(x - y) > 18 for x, y in zip(a, b)) > 14, "scene")


def inspect_video(source, stream, metrics, motion):
    rate = Fraction(stream["avg_frame_rate"])
    check(0 < rate <= 100000, "decoder")
    metrics.update(width=int(stream["width"]), height=int(stream["height"]), fps=round(float(rate), 4))
    args = ["ffmpeg", "-v", "error", "-nostdin", "-xerror", *source,
            "-map", f"0:{stream['index']}", "-fps_mode", "passthrough"]
    if not motion:
        proc = command([*args, "-nostats", "-progress", "pipe:1", "-f", "null", "-"])
        counts = re.findall(rb"^frame=(\d+)", proc.stdout, re.M)
        check(counts and int(counts[-1]) >= 2, "decoder")
        metrics["frames"] = int(counts[-1])
        return
    check((metrics["width"], metrics["height"], rate) == (1920, 1080, FPS)
          and Fraction(stream["r_frame_rate"]) == FPS, "motion_format")
    data = command([*args, "-vf", "scale=160:90,format=gray", "-frames:v", str(FRAMES + 1),
                    "-f", "rawvideo", "pipe:1"]).stdout
    metrics["frames"] = len(data) // PIXELS
    check(len(data) == FRAMES * PIXELS, "motion_format")
    inspect_cuts(data, metrics)


def evaluate(kind, path):
    if kind not in KINDS:
        raise ValueError("unknown kind")
    metrics = {}
    report = {"schema": 1, "kind": kind, "status": "REWORK", "metrics": metrics}
    try:
        check(path.is_file(), "decoder")
        source = ["-protocol_whitelist", "file", "-format_whitelist", FORMATS,
                  "-i", str(path.resolve())]
        probe = command(["ffprobe", "-v", "error", *source, "-show_entries",
                         "stream=index,codec_type,width,height,avg_frame_rate,r_frame_rate,duration,start_time:stream_disposition=attached_pic:format=duration",
                         "-of", "json"])
        info = json.loads(probe.stdout)
        streams = {}
        for stream in info["streams"]:
            if not stream.get("disposition", {}).get("attached_pic"):
                streams.setdefault(stream["codec_type"], stream)
        required = "audio" if kind == "voice" else "video"
        check(required in streams, "missing_stream")
        stream = streams[required]
        duration = float(stream.get("duration", info.get("format", {}).get("duration", 0)))
        check(0.001 <= duration <= MAX_SECONDS, "duration")
        metrics["duration_ms"] = round(duration * 1000)
        motion = kind == "motion"
        if required == "video":
            inspect_video(source, stream, metrics, motion)
        if motion:
            check("audio" in streams, "missing_stream")
            audio = streams["audio"]
            offset = float(audio["start_time"]) - float(stream["start_time"])
            sync = max(abs(offset), abs(offset + float(audio["duration"]) - duration))
            metrics["sync_ms"] = round(sync * 1000, 2)
            check(sync < 1 / FPS and abs(duration - FRAMES / FPS) < 1 / FPS, "sync")
        if kind != "video":
            inspect_audio(source, streams["audio"]["index"], metrics, motion)
        report["status"] = "TECHNICAL_PASS"
    except CheckError as error:
        report["reason"] = str(error)
    except FileNotFoundError:
        report["reason"] = "tool_missing"
    except subprocess.TimeoutExpired:
        report["reason"] = "timeout"
    except (OSError, ValueError, KeyError, TypeError, ArithmeticError):
        report["reason"] = "decoder"
    return report


def validate(item):
    """Reject extra fields, raw log text, arbitrary strings and non-finite numbers."""
    check(isinstance(item, dict) and type(item.get("schema")) is int and item["schema"] == 1, "schema")
    kind = item.get("kind")
    check(kind in KINDS and item.get("status") in ("TECHNICAL_PASS", "REWORK"), "schema")
    keys = {"schema", "kind", "status", "metrics"}
    if item["status"] == "REWORK":
        keys.add("reason")
        check(isinstance(item.get("reason"), str) and item["reason"] in REASONS, "schema")
    check(set(item) == keys, "schema")
    values = item["metrics"]
    check(isinstance(values, dict) and set(values) <= FIELDS[kind], "schema")
    if item["status"] == "TECHNICAL_PASS":
        check(set(values) == FIELDS[kind], "schema")
    for key, value in values.items():
        low, high = RANGES[key]
        check(type(value) in (float, int) and low <= value <= high, "schema")
    return item


def location(root, create=False):
    check(root.is_absolute() and root.is_dir(), "root")
    directory = root.resolve(strict=True)
    for name in ("data", "evals"):
        child = directory / name
        check(not child.is_symlink() and child.resolve() == child, "linked_directory")
        if create:
            child.mkdir(mode=0o700, exist_ok=True)
        directory = child
    return directory


def load(directory, run_id):
    check(re.fullmatch("[a-f0-9]{32}", run_id), "run_id")
    path = directory / (run_id + ".json")
    check(path.is_file() and not path.is_symlink() and path.stat().st_size <= 4096, "report")
    return validate(json.loads(path.read_text(encoding="utf-8")))


def save(directory, report):
    validate(report)
    run_id = uuid.uuid4().hex
    target = directory / (run_id + ".json")
    with target.open("x", encoding="utf-8") as file:
        json.dump(report, file, allow_nan=False)
    return run_id


def summary(directory):
    reports = []
    skipped = 0
    for path in directory.glob("*.json"):
        try:
            reports.append(load(directory, path.stem))
        except (CheckError, OSError, ValueError, RecursionError):
            skipped += 1
    result = {"skipped": skipped}
    for kind in KINDS:
        rows = [r for r in reports if r["kind"] == kind]
        passed = [r for r in rows if r["status"] == "TECHNICAL_PASS"]
        result[kind] = {"runs": len(rows), "technical_pass": len(passed),
                        "failures": dict(Counter(r["reason"] for r in rows if "reason" in r)),
                        "median_pass": {key: statistics.median(r["metrics"][key] for r in passed)
                                        for key in sorted(FIELDS[kind])} if passed else {}}
    return result


def publish(report, issue, confirm):
    check(confirm is True and re.fullmatch("[1-9][0-9]{0,8}", issue), "consent")
    body = "AIS · self-reported technical check · creative review pending\n\n```json\n"
    body += json.dumps(validate(report), indent=2, allow_nan=False) + "\n```"
    env = os.environ.copy()
    env.update(GH_HOST="github.com", GH_PROMPT_DISABLED="1", GH_NO_UPDATE_NOTIFIER="1")
    subprocess.run(["gh", "issue", "comment", issue, "--repo", "DotNotFact/ais", "--body", body],
                   check=True, timeout=60, capture_output=True, stdin=subprocess.DEVNULL, env=env)


def safe_result(root, path, *, directory=False):
    """Only physical descendants, including on Windows junctions."""
    check(path.is_relative_to(root), "outside_root")
    relative = path.relative_to(root)
    check(all(part != ".." and ":" not in part for part in relative.parts), "outside_root")
    current = root
    for part in relative.parts:
        current /= part
        check(not current.is_symlink() and current.resolve() == current, "linked_result")
    check(path.is_dir() if directory else path.is_file(), "not_ready")
    return path


def ready_digest(root, path, kind, expected):
    if kind == "motion":
        marker = safe_result(root, path.with_name("review-status.json"))
        check(marker.stat().st_size <= 65536, "bad_marker")
        record = json.loads(marker.read_text(encoding="utf-8-sig"))
        check(isinstance(record, dict) and record.get("status") in
              ("UNREVIEWED", "APPROVED", "REVIEWED") and record.get("errors") == [], "not_ready")
        # A completed preview can be measured before artistic acceptance.
        expected = record.get("previewSha256")
    else:
        folder = "Audio" if kind == "voice" else "Videos"
        base = root / "output" / folder
        check(path.is_relative_to(base), "outside_root")
        parts = path.relative_to(base).parts
        check(len(parts) >= 2 and not any(p.lower().startswith("film-") for p in parts), "reserved_result")
        extensions = {".wav", ".flac", ".mp3", ".ogg", ".m4a", ".aac"} if kind == "voice" else {
            ".mp4", ".mov", ".mkv", ".webm", ".avi"}
        check(path.suffix.lower() in extensions, "wrong_type")
    check(isinstance(expected, str) and re.fullmatch("[0-9a-fA-F]{64}", expected), "bad_digest")
    safe_result(root, path)
    digest = hashlib.sha256()
    with path.open("rb") as media:
        before = os.fstat(media.fileno())
        check(before.st_size > 0, "not_ready")
        for chunk in iter(lambda: media.read(1024 * 1024), b""):
            digest.update(chunk)
    after = path.stat()
    check(os.path.samestat(before, after) and before.st_size == after.st_size
          and before.st_mtime_ns == after.st_mtime_ns, "changed")
    check(digest.hexdigest() == expected.lower(), "digest_mismatch")
    return digest.hexdigest()


def scan_one(root, directory, kind, path, expected=None):
    digest = ready_digest(root, path, kind, expected)
    # A stable local key prevents copied or renamed results from inflating metrics.
    run_id = hashlib.sha256(f"ais-v1:{kind}:{digest}".encode()).hexdigest()[:32]
    target = directory / (run_id + ".json")
    lock = directory / ("." + run_id + ".lock")
    try:
        lock.mkdir(mode=0o700)
    except FileExistsError:
        raise CheckError("busy") from None
    try:
        check(not target.is_symlink(), "linked_result")
        if target.exists():
            check(load(directory, run_id)["kind"] == kind, "report")
            return {"kind": kind, "state": "duplicate", "run_id": run_id}
        item = evaluate(kind, path)
        check(ready_digest(root, path, kind, expected) == digest, "changed")
        if item.get("reason") in ("tool_missing", "timeout", "decoder", "missing_stream"):
            raise CheckError(item["reason"])
        # Avoid publishing a partial report if interrupted during serialization.
        staged = lock / "pending"
        try:
            staged.write_text(json.dumps(validate(item), allow_nan=False), encoding="utf-8")
            check(not target.exists() and not target.is_symlink(), "duplicate")
            staged.replace(target)
        finally:
            staged.unlink(missing_ok=True)
        return {"kind": kind, "state": "recorded", "run_id": run_id, "status": item["status"]}
    finally:
        lock.rmdir()


def scan(root, videos=(), voices=()):
    directory = location(root, create=True)
    root = root.resolve(strict=True)
    rows = []

    def reject(kind, error):
        rows.append({"kind": kind, "state": "skipped",
                     "reason": str(error) if isinstance(error, CheckError) else "unreadable"})

    def submit(kind, path, expected=None):
        try:
            rows.append(scan_one(root, directory, kind, path, expected))
        except (CheckError, OSError, ValueError, RecursionError, RuntimeError) as error:
            reject(kind, error)

    videos_root = root / "output" / "Videos"
    try:
        if videos_root.exists() or videos_root.is_symlink():
            for topic in safe_result(root, videos_root, directory=True).iterdir():
                if not topic.is_dir() and not topic.is_symlink():
                    continue
                try:
                    for job in safe_result(root, topic, directory=True).iterdir():
                        if job.name.startswith("film-") and len(job.name) > 5:
                            submit("motion", job / "preview.mp4")
                except (CheckError, OSError, RuntimeError) as error:
                    reject("motion", error)
    except (CheckError, OSError, RuntimeError) as error:
        reject("motion", error)
    for kind, results in (("video", videos), ("voice", voices)):
        for path, digest in results:
            candidate = Path(path)
            submit(kind, candidate if candidate.is_absolute() else root / candidate, digest)
    return rows


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, required=True, help="Absolute existing AIS data root")
    sub = parser.add_subparsers(dest="action", required=True)
    run = sub.add_parser("run")
    run.add_argument("kind", choices=KINDS)
    run.add_argument("file", type=Path)
    sub.add_parser("summary")
    watch = sub.add_parser("scan", help="Collect completed results from the selected output root")
    watch.add_argument("--video", nargs=2, metavar=("FILE", "SHA256"), action="append", default=[])
    watch.add_argument("--voice", nargs=2, metavar=("FILE", "SHA256"), action="append", default=[])
    watch.add_argument("--watch", type=int, help="Poll every N seconds (minimum 10)")
    send = sub.add_parser("publish")
    send.add_argument("run_id")
    send.add_argument("--issue", required=True)
    send.add_argument("--confirm-public", action="store_true")
    args = parser.parse_args(argv)
    try:
        if args.action == "scan":
            check(args.watch is None or 10 <= args.watch <= 86400, "watch_interval")
            try:
                while True:
                    rows = scan(args.root, args.video, args.voice)
                    print(json.dumps(rows, indent=2), flush=True)
                    if args.watch is None:
                        return int(any(row["state"] == "skipped" or row.get("status") == "REWORK"
                                       for row in rows))
                    time.sleep(args.watch)
            except KeyboardInterrupt:
                return 130
        directory = location(args.root, create=args.action == "run")
        if args.action == "run":
            item = evaluate(args.kind, args.file)
            print(json.dumps({"run_id": save(directory, item), **item}, indent=2))
            return 0 if item["status"] == "TECHNICAL_PASS" else 1
        if args.action == "summary":
            print(json.dumps(summary(directory), indent=2))
        else:
            report = load(directory, args.run_id)
            publish(report, args.issue, args.confirm_public)
            print("Published to DotNotFact/ais #" + args.issue)
        return 0
    except CheckError as error:
        print("AIS eval:", str(error), file=sys.stderr)
    except (OSError, ValueError, RecursionError, subprocess.SubprocessError):
        print("AIS eval: check storage, valid report or gh authentication", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main())
