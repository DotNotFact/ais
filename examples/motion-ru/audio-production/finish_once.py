"""One local operation. Resume interrupted downloads, run AIS once, never publish."""
import argparse
import ctypes
import json
import os
from pathlib import Path
import subprocess
import sys
import time
from produce import HERE, MODELS, preflight

def record(folder, stage, **details):
    row = dict(stage=stage,time=time.time(),**details)
    print(json.dumps(row,ensure_ascii=True),flush=True)
    file=folder/"run-status.tmp"
    file.write_text(json.dumps(row,ensure_ascii=False,indent=2),encoding="utf8")
    file.replace(folder/"run-status.json")

def active(pid):
    if not pid:
        return False
    kernel=ctypes.WinDLL("kernel32",use_last_error=True)
    kernel.OpenProcess.restype=ctypes.c_void_p
    handle=kernel.OpenProcess(0x100000,False,pid)
    if not handle:
        return False
    try:
        return kernel.WaitForSingleObject(ctypes.c_void_p(handle),0)==258
    finally:
        kernel.CloseHandle(ctypes.c_void_p(handle))

def download(root,name,kind,pid):
    path=root/name
    if path.exists() or active(pid):
        return
    part=path.with_suffix(".safetensors.part")
    if part.exists() and time.time()-part.stat().st_mtime<600:
        return
    if part.exists() and part.stat().st_size==MODELS[name][0]:
        import hashlib
        with part.open("rb") as f:
            if hashlib.file_digest(f,"sha256").hexdigest()!=MODELS[name][1]:
                raise ValueError("Invalid completed download "+kind)
        part.rename(path)
        return
    subprocess.run([sys.executable,"-B",HERE/"fetch_weights.py","--root",root,
                    "--model",kind,"--workers","4"],check=True)

def main(root,ace_pid):
    runtime=root/"data/ais-audio"
    deadline=time.monotonic()+36*3600
    while time.monotonic()<deadline:
        if (runtime/"pause-request").exists():
            record(runtime,"paused")
            return
        missing=[s for s in MODELS if not (root/s).exists()]
        if not missing:
            break
        record(runtime,"downloading",missing=missing)
        for key,kind in zip(MODELS,["voice","tokenizer","ace"]):
            if key in missing:
                download(root,key,kind,ace_pid if kind=="ace" else None)
        time.sleep(90)
    else:
        raise TimeoutError("Weights still incomplete")
    record(runtime,"verifying")
    preflight(root)
    subprocess.run([root/"ComfyUI/python_embeded/python.exe","-B",HERE/"voice_worker.py",
                    "--runtime",runtime,"--check"],check=True)
    if (runtime/"pause-request").exists():
        record(runtime,"paused")
        return
    # No unloading or terminating other apps. CPU if the card is busy.
    env=dict(os.environ,AIS_AUDIO_ROOT=str(root))
    try:
        mem=int(subprocess.check_output(["nvidia-smi","--id=0","--query-gpu=memory.free","--format=csv,noheader,nounits"],text=True))
    except (OSError,ValueError,subprocess.CalledProcessError):
        mem=0
    if mem<12288:
        env["AIS_AUDIO_CPU"]="1"
    record(runtime,"isolated_queue",device="cpu" if env.get("AIS_AUDIO_CPU")=="1" else "cuda:0")
    result=subprocess.run(["cargo","test","--offline","-p","studio-api","--lib","isolated_ais_local_queue",
                           "--","--ignored","--nocapture"],cwd=HERE.parents[2],env=env,stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT,encoding="utf8",errors="replace")
    (runtime/"queue-result.log").write_text(result.stdout,encoding="utf8")
    preview=next((x[8:] for x in result.stdout.splitlines() if x.startswith("Preview ")),None)
    if result.returncode or not preview or not Path(preview).is_file():
        raise RuntimeError("Review queue-result.log")
    target=Path(preview).resolve(strict=True)
    if target.name!="preview.mp4" or not target.is_relative_to((root/"output"/"Videos").resolve()):
        raise RuntimeError("Unexpected preview path")
    subprocess.run(["node",HERE.parent/"audition.mjs",target.parent],check=True,timeout=30)
    record(runtime,"NEEDS_INDEPENDENT_REVIEW",preview=preview,audition=str(target.with_name("audition.html")))

if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("--root",type=Path,required=True)
    p.add_argument("--ace-pid",type=int,default=0)
    args=p.parse_args()
    try:
        main(args.root,args.ace_pid)
    except Exception as exc:
        record(args.root/"data/ais-audio","REWORK",error=str(exc))
        raise
