"""Fast diagnostic only. Never substitute this low-resolution sample for release evidence."""
import argparse
import json
from pathlib import Path
import numpy as np
from compare import HERE, W, H, measure, decode


def inspect(reference, raw, scenes):
    end=scenes[-1]["end"]
    if len(raw)!=end*W*H or len(reference)<end:
        raise ValueError("Incomplete intro or incompatible frame rate")
    sample=np.frombuffer(raw,np.uint8).reshape(end,H,W).astype(np.float32)
    result=measure(reference[:end],sample,scenes,0)
    for index,scene in enumerate(scenes):
        cut=scene["end"]
        if cut>=end or scene.get("transition",{}).get("kind")=="cut":
            continue
        window=sample[max(0,cut-4):cut+4]
        if np.max(np.mean(abs(np.diff(window,axis=0)),axis=(1,2)))>=52:
            result["status"]="REWORK"
            result["scenes"][index]["flags"].append("abrupt transition")
    return dict(preflight=True,status=result["status"],scenes=result["scenes"])


if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("reference",type=Path)
    p.add_argument("sample",type=Path)
    p.add_argument("--full",action="store_true",help="Review a whole canvas audit instead of the intro")
    args=p.parse_args()
    pages=json.loads((HERE/"direction.json").read_bytes())["scenes"]
    if not args.full:
        pages=pages[:2]
    result=inspect(decode(args.reference,""),args.sample.read_bytes(),pages)
    print(json.dumps(result,ensure_ascii=False,indent=2))
    if result["status"]=="REWORK":
        raise SystemExit(2)
