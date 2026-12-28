"""Resumable downloads for the three pinned, license-reviewed AIS weights."""
import argparse
import concurrent.futures
import hashlib
import json
from pathlib import Path
import re
import subprocess
import threading
import time
from produce import MODELS

QWEN = "Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign/resolve/5ecdb67327fd37bb2e042aab12ff7391903235d3/"
ACE = "Comfy-Org/ace_step_1.5_ComfyUI_files/resolve/371bb1680f8c88d8c1083f6ffb6330d3d55bff76/"
BLOCK = 8 * 1024**2


def ranges(start, size):
    return [(pos,min(size,pos+BLOCK)-1) for pos in range(start,size,BLOCK)]


def fetch(root, name, workers):
    size, expected = MODELS[name]
    target = root/name
    def verify(path):
        with path.open("rb") as stream:
            return hashlib.file_digest(stream,"sha256").hexdigest()==expected
    if target.exists():
        if not verify(target):
            raise ValueError("Existing weight failed verification: "+name)
        return
    sub = name.partition("ais-audio/voice/")[2]
    endpoint = QWEN+sub if sub else ACE+"checkpoints/"+target.name
    url = "https://huggingface.co/"+endpoint
    work = root/"data/ais-audio/transfers"/expected[:12]
    work.mkdir(parents=True,exist_ok=True)
    target.parent.mkdir(parents=True,exist_ok=True)
    partial = target.with_suffix(target.suffix+".part")
    prefix = partial.stat().st_size if partial.exists() else 0
    if prefix>size:
        raise ValueError("Invalid partial file")
    manifest = work/"status.json"
    if manifest.exists():
        state=json.loads(manifest.read_text())
        if state["prefix"]!=prefix:
            raise ValueError("Another process changed partial file")
    chunks=ranges(prefix,size)
    lock=threading.Lock()
    complete=prefix
    def block(interval):
        nonlocal complete
        a,b=interval
        dest=work/str(a)
        tmp=work/(str(a)+".tmp")
        if not dest.exists():
            for n in range(12):
                result=subprocess.run(["curl.exe","--proto","=https","--proto-redir","=https",
                    "-fsSL","--connect-timeout","30","--max-time","360","--range",f"{a}-{b}",
                    "--max-filesize",str(b-a+1),"-D","-","-o",str(tmp),url],capture_output=True)
                header=result.stdout.decode("latin1")
                if (result.returncode==0 and tmp.is_file() and tmp.stat().st_size==b-a+1 and
                    re.search(fr"(?im)^content-range:\s*bytes {a}-{b}/{size}\s*$",header)):
                    tmp.replace(dest)
                    break
                time.sleep(min(60,2**n))
            else:
                raise RuntimeError(f"Unable to obtain bytes {a}-{b}")
        if dest.stat().st_size!=b-a+1:
            raise ValueError("Damaged block")
        with lock:
            complete+=b-a+1
            manifest.write_text(json.dumps(dict(name=name,prefix=prefix,received=complete,total=size,updated=time.time())))
    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
        list(pool.map(block,chunks))
    assembled=work/"complete.safetensors"
    with assembled.open("wb") as stream:
        if prefix:
            with partial.open("rb") as part:
                while data:=part.read(BLOCK):
                    stream.write(data)
        for a,b in chunks:
            stream.write((work/str(a)).read_bytes())
    if not verify(assembled):
        raise ValueError("SHA-256 mismatch: "+name)
    if target.exists():
        raise FileExistsError(target)
    assembled.rename(target)
    for a,b in chunks:
        (work/str(a)).unlink()
    print("verified",name,flush=True)


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--root",type=Path,required=True)
    parser.add_argument("--model",choices=["ace","voice","tokenizer"],required=True)
    parser.add_argument("--workers",type=int,choices=range(1,9),default=4)
    args=parser.parse_args()
    choice=dict(zip(["voice","tokenizer","ace"],MODELS))
    fetch(args.root,choice[args.model],args.workers)
