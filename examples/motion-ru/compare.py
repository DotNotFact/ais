"""Offline review. No reference audio. Preview audio is opt-in."""
import argparse
import hashlib
import json
import subprocess
from pathlib import Path
import numpy as np

HERE = Path(__file__).resolve().parent
W, H = 128, 72
DRIFT_LIMIT, DRIFT_MARGIN = .055, .005
SPAN_FRAMES = 9


def run(*args):
    return subprocess.check_output(["ffmpeg", "-v", "error", "-nostdin", "-xerror", *map(str, args)])


def decode(file, crop):
    buf = run("-i", file, "-an", "-vf", crop + f"fps=30,scale={W}:{H},format=gray", "-f", "rawvideo", "-")
    return np.frombuffer(buf, np.uint8).reshape(-1, H, W).astype(np.float32)


def features(x):
    delta = np.diff(x, axis=0, prepend=x[:1])
    energy = abs(delta).mean(axis=(1, 2))
    spatial = x.reshape(len(x), 9, 8, 16, 8).mean(axis=(2, 4))
    # Temporal gradient against spatial gradients. A directional cue, not object tracking.
    gx = np.diff(x, axis=2, prepend=x[:, :, :1])
    gy = np.diff(x, axis=1, prepend=x[:, :1, :])
    weight = 1 / (gx * gx + gy * gy + 100)
    flow = np.stack([-delta * gx * weight, -delta * gy * weight], axis=-1)
    flow = flow.reshape(len(x), 3, 24, 4, 32, 2).mean(axis=(2, 4))
    return spatial, energy, flow


def layer_tracks(geometry, digest, count):
    """Positions from renderer telemetry, never estimated from the reference."""
    if geometry.get("previewSha256") != digest or len(geometry["rows"]) != count:
        raise ValueError("Geometry belongs to another preview or is incomplete")
    frames = []
    for i, row in enumerate(geometry["rows"]):
        if row["frame"] != i:
            raise ValueError("Non-contiguous layer telemetry")
        samples = {}
        for name, layer in row.get("motion", {}).items():
            def affine(m):
                a,b,c,d,x,y = m["matrix"]
                return np.array([[a,c,x],[b,d,y],[0.,0.,1.]])
            world = affine(layer)
            parent = layer["parent"]
            local = np.linalg.solve(affine(row["motion"][parent]), world) if parent else world
            def pose(m):
                a,b = m[:2,0]
                return [round(float(v),3) for v in (*m[:2,2],np.hypot(a,b),np.degrees(np.arctan2(b,a)))]
            samples[name] = dict(parent=parent,screen=pose(world),local=pose(local),
                                 radius=round(layer["radius"],2),alpha=round(layer["alpha"],3))
        frames.append(samples)
    return frames


def motion_spans(distance, start, end):
    """Rank distinct 300 ms intervals by local directional error, never across cuts."""
    width = min(SPAN_FRAMES, end-start)
    scores = np.convolve(distance[start:end].mean(axis=(1, 2)), np.ones(width)/width, "valid")
    spans = []
    for offset in np.argsort(-scores, kind="stable"):
        lo = start+int(offset)
        hi = lo+width
        if scores[offset] <= DRIFT_LIMIT:
            break
        if any(lo < s["end"] and hi > s["start"] for s in spans):
            continue
        row, col = np.unravel_index(distance[lo:hi].mean(axis=0).argmax(), distance.shape[1:])
        spans.append(dict(start=lo, end=hi, row=int(row)+1, column=int(col)+1,
                          drift=round(float(scores[offset]), 4)))
        if len(spans) == 3:
            break
    return spans


def measure(ref, film, scenes, skip):
    if len(ref) != len(film) or len(film) != scenes[-1]["end"]:
        raise ValueError(f"Different timelines {len(ref)} / {len(film)}")
    a, ea, fa = features(ref)
    b, eb, fb = features(film)
    geometry = abs(a-b).mean(axis=(1, 2))
    distance = np.linalg.norm(fa-fb, axis=-1)
    direction = distance.mean(axis=(1, 2))
    report = []
    for scene in scenes:
        start, end = max(skip, scene["start"]), scene["end"]
        if start >= end:
            continue
        def peak(x):
            return start + int(np.argmax(np.convolve(x[start:end], [.25,.5,.25], mode="same")))
        da = ea[start:end]
        db = eb[start:end]
        miss = int(((da > 2) & (db < .35)).sum())
        lag = peak(eb) - peak(ea)
        blocks = float(geometry[start:end].mean())
        drift = float(direction[start:end].mean())
        flags = []
        if abs(lag) > 5:
            flags.append("ритм")
        if blocks > 32:
            flags.append("композиция")
        if drift > DRIFT_LIMIT:
            flags.append("направление")
        if miss > 2:
            flags.append("пропуск")
        report.append(dict(id=scene["id"], start=start, end=end, ref=peak(ea), film=peak(eb), lag=lag,
                           blocks=round(blocks, 2), drift=round(drift, 4), driftRaw=drift, missing=miss, flags=flags,
                           spans=motion_spans(distance, start, end),
                           worst=start+int(np.argmax(geometry[start:end]+direction[start:end]*300))))
    frames = np.column_stack((ea, eb, geometry, direction)).round(4).tolist()
    return dict(status="REWORK" if any(r["flags"] for r in report) else "VISUAL_REVIEW",
                scenes=report, frames=frames, fps=30, skip=skip)


def local_regression(current, previous, start, end):
    """Compare every aligned window, including those outside the top three."""
    width = min(SPAN_FRAMES, end-start)
    def averages(report):
        # Frame column 3 stores drift rounded to four decimal places.
        values = [round(row[3]*10000) for row in report["frames"][start:end]]
        return np.convolve(values, np.ones(width, dtype=int), "valid")
    now, old = averages(current), averages(previous)
    scale = width*10000
    change = now-old
    candidates = np.flatnonzero((now > round(DRIFT_LIMIT*scale)) &
                                (change > round(DRIFT_MARGIN*scale)))
    if candidates.size:
        i = int(candidates[change[candidates].argmax()])
        return dict(start=start+i, end=start+i+width,
                    drift=round(float(now[i])/scale, 4),
                    previous=round(float(old[i])/scale, 4))


def guard_versions(current, previous):
    """Compare both encodes against the same source, crop and scene cuts."""
    for key in ("referenceSha256", "directionSha256", "crop", "skip", "fps"):
        if current.get(key) != previous.get(key):
            raise ValueError(f"Incompatible comparison input: {key}")
    for now, old in zip(current["scenes"], previous["scenes"], strict=True):
        if any(now[k] != old[k] for k in ("id", "start", "end", "ref")):
            raise ValueError("Incompatible reference or cuts")
        now["previous"] = {k: old[k] for k in ("lag", "blocks", "missing", "drift")}
        if "driftRaw" in old:
            now["previous"]["driftRaw"] = old["driftRaw"]
        regressions = []
        for key, name, margin in (("lag", "ритм", 2), ("blocks", "композиция", 1),
                                  ("missing", "пропуск", 2), ("drift", "направление", DRIFT_MARGIN)):
            metric = "driftRaw" if key == "drift" and "driftRaw" in now and "driftRaw" in old else key
            if abs(now[metric]) > abs(old[metric]) + margin or (name in now["flags"] and name not in old["flags"]):
                regressions.append(name)
        now.pop("localRegression", None)
        local = local_regression(current, previous, now["start"], now["end"])
        if local:
            now["localRegression"] = local
            regressions.append(f"направление на кадрах {local['start']}–{local['end']-1}")
        now["regressions"] = regressions
        if regressions:
            current["status"] = "REWORK"


def input_hashes(reference, preview, against=None):
    """Identify the actual files without disclosing local paths."""
    paths = {"referenceSha256": reference, "previewSha256": preview}
    if against is not None:
        paths["againstSha256"] = against
    hashes = {}
    for key, path in paths.items():
        with path.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        if digest in hashes.values():
            raise ValueError("Reference, preview and previous version must differ")
        hashes[key] = digest
    return hashes


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("reference", type=Path)
    parser.add_argument("preview", type=Path)
    parser.add_argument("folder", type=Path)
    parser.add_argument("--crop", type=int, nargs=4, metavar=("W","H","X","Y"))
    parser.add_argument("--skip", type=int, default=0)
    parser.add_argument("--strict", action="store_true")
    parser.add_argument("--against", type=Path, help="previous MP4 for a regression check")
    parser.add_argument("--sound", action="store_true", help="include preview audio only")
    args = parser.parse_args()
    if args.crop and (min(args.crop)<0 or min(args.crop[:2])<2):
        parser.error("invalid crop")
    if not 0 <= args.skip < 75:
        parser.error("skip is only for capture lead-in")
    crop = "crop="+":".join(map(str,args.crop))+"," if args.crop else ""
    board = (HERE/"direction.json").read_bytes()
    scenes = json.loads(board)["scenes"]
    context = dict(directionSha256=hashlib.sha256(board).hexdigest(), crop=args.crop)
    try:
        hashes = input_hashes(args.reference, args.preview, args.against)
    except ValueError as exc:
        parser.error(str(exc))
    preview = hashes["previewSha256"]
    ref = decode(args.reference, crop)
    result = measure(ref, decode(args.preview, ""), scenes, args.skip)
    result.update(**hashes, **context)
    telemetry = args.preview.with_name("geometry.json")
    if telemetry.exists():
        result["layers"] = layer_tracks(json.loads(telemetry.read_bytes()), preview, len(ref))
    result["sound"] = args.sound
    if args.against:
        previous = measure(ref, decode(args.against, ""), scenes, args.skip)
        previous.update(referenceSha256=hashes["referenceSha256"], **context)
        guard_versions(result, previous)
    args.folder.mkdir(parents=True, exist_ok=False)
    for path, prefix, name in [(args.reference, crop, "source"), (args.preview, "", "render")]:
        audio = ["-map","0:a:0","-c:a","aac","-b:a","160k"] if args.sound and name == "render" else ["-an"]
        run("-i", path, "-map","0:v:0", *audio, "-map_metadata","-1", "-vf", prefix+"fps=30,scale=768:432,setsar=1",
            "-c:v", "libx264", "-threads", "3", "-g", "10", "-crf", "16", "-pix_fmt","yuv420p",
            "-movflags","+faststart","-n",args.folder/(name+".mp4"))
    if board != (HERE/"direction.json").read_bytes() or hashes != input_hashes(
            args.reference, args.preview, args.against):
        parser.error("Input changed during comparison")
    data = json.dumps(result,ensure_ascii=False).replace("<", "\\u003c")
    (args.folder/"metrics.json").write_text(data,encoding="utf8")
    page = (HERE/"review.html").read_text(encoding="utf8").replace("/*DATA*/null",data)
    (args.folder/"index.html").write_text(page,encoding="utf8")
    print(result["status"],[(s["id"],s["lag"],s["flags"]) for s in result["scenes"]])
    if args.strict and result["status"]=="REWORK":
        raise SystemExit(2)


if __name__=="__main__":
    main()
