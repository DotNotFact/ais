"""Owned by the AIS queue. Never attach to a user's active ComfyUI server."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import socket
import shutil
import subprocess
import sys
import time
from urllib.request import build_opener, ProxyHandler

HERE = Path(__file__).resolve().parent
MODELS = {
    "data/ais-audio/voice/model.safetensors": (3833402552, "391e8db219f292c515297cdceeb43e4eae67cdde35fa57e79a6a8a532fca0522"),
    "data/ais-audio/voice/speech_tokenizer/model.safetensors": (682293092, "836b7b357f5ea43e889936a3709af68dfe3751881acefe4ecf0dbd30ba571258"),
    "ComfyUI/ComfyUI/models/checkpoints/ace_step_1.5_turbo_aio.safetensors": (10025478736, "67b0f43aa5c51c840bd0228e6a935d8ff416ec87e5df2fc0637da17a561252bc")
}


def preflight(root):
    missing = [name for name,(size,_) in MODELS.items()
               if not (root/name).is_file() or (root/name).stat().st_size != size]
    if missing:
        raise ValueError("Missing or incomplete weights: "+", ".join(missing))
    for name,(_,expected) in MODELS.items():
        with (root/name).open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != expected:
                raise ValueError("Weight digest mismatch: "+name)


def device():
    if os.getenv("AIS_AUDIO_CPU") == "1":
        return "cpu"
    info = subprocess.check_output(["nvidia-smi","--id=0","--query-gpu=memory.free","--format=csv,noheader,nounits"],text=True)
    if int(info.strip()) < 12288:
        raise RuntimeError("Less than 12 GiB free GPU memory. Close other models or use AIS_AUDIO_CPU=1")
    return "cuda:0"


def reuse_voice(folder):
    source=os.getenv("AIS_REUSE_VOICE_JOB","")
    if not source:
        return False
    import re
    if not re.fullmatch("film-[0-9]{1,39}",source):
        raise ValueError("Invalid voice job")
    topic=folder.parent.parent.resolve()
    original=topic/source/"audio"
    if original.resolve().parent.parent!=topic:
        raise ValueError("Voice source outside topic")
    wav=original/"voice.wav"
    meta=original/"voice.json"
    if any(p.resolve().parent!=original.resolve() for p in (wav,meta)):
        raise ValueError("Invalid voice file")
    data=json.loads(meta.read_text("utf8"))
    if os.getenv("AIS_CONTINUOUS_VOICE","1")=="1" and (data.get("continuous") is not True or data.get("segmentation")!="pause-rank-v2"):
        raise ValueError("Expected one continuous narrator recording")
    script_bytes=(HERE/"narration-sung-cut.json").read_bytes()
    if data.get("scriptSha256")!=hashlib.sha256(script_bytes).hexdigest():
        raise ValueError("Missing or stale voice script digest")
    script=json.loads(script_bytes)
    if data["model"]!="Qwen3-TTS-12Hz-1.7B-VoiceDesign" or [x["frame"] for x in data["takes"]]!=[x["start"] for x in script]:
        raise ValueError("Incompatible voice timeline")
    if data.get("continuous"):
        seed=data["takes"][0].get("seed")
        if type(seed)!=int or any(t.get("seed")!=seed for t in data["takes"]):
            raise ValueError("Invalid voice seed")
        session=original/"takes"/f"session-{seed}.wav"
        if session.resolve().parent!=original.resolve()/"takes" or session.stat().st_size>16000000:
            raise ValueError("Invalid narrator session")
        (folder/"takes").mkdir()
        shutil.copyfile(session,folder/"takes"/session.name)
    shutil.copyfile(wav,folder/"voice.wav")
    with (folder/"voice.wav").open("rb") as stream:
        if hashlib.file_digest(stream,"sha256").hexdigest()!=os.environ.get("AIS_VOICE_SHA256"):
            raise ValueError("Voice digest mismatch")
    data["reusedFrom"]=source
    (folder/"voice.json").write_text(json.dumps(data,indent=2),encoding="utf8")
    return True


def reuse_song(folder):
    """Lock a reviewed arrangement for visual iterations, without regenerating music."""
    import re
    source=os.getenv("AIS_REUSE_SONG_JOB","")
    if not source:
        return False
    if not re.fullmatch("film-[0-9]{1,39}",source) or os.getenv("AIS_CHORUS_EDIT")=="1":
        raise ValueError("Invalid source or duplicate arrangement")
    topic=folder.parent.parent.resolve()
    original=topic/source/"audio"
    if original.resolve()!=original:
        raise ValueError("Unexpected song source")
    remount=os.getenv("AIS_REEDIT_ORIGINAL")=="1"
    stem="song-original.wav" if remount else "song.wav"
    for name in (stem,"ace.jsonl"):
        path=original/name
        if path.resolve()!=path or not path.is_file() or path.stat().st_size>64*1024**2:
            raise ValueError("Invalid song file")
    sha=os.getenv("AIS_SONG_SHA256","")
    raw=(original/stem).read_bytes()
    if hashlib.sha256(raw).hexdigest()!=sha:
        raise ValueError("Song digest mismatch")
    if remount:
        from arrange_song import arrange
        edit=json.loads((HERE/"chorus-edit.json").read_text("utf8"))
        with (folder/stem).open("xb") as dest:
            dest.write(raw)
        arrange(folder/stem,folder/"song.wav",edit)
        (folder/"song-edit.json").write_text(json.dumps(edit,indent=2),encoding="utf8")
    else:
        (folder/"song.wav").write_bytes(raw)
    shutil.copyfile(original/"ace.jsonl",folder/"ace.jsonl")
    with (folder/"ace.jsonl").open("a",encoding="utf8") as f:
        f.write(json.dumps(dict(event="reused",job=source,sha256=sha,stem=stem))+"\n")
    from beat_report import inspect
    (folder/"rhythm.json").write_text(json.dumps(inspect(folder/"song.wav"),indent=2),encoding="utf8")
    return True


def produce(root, folder):
    preflight(root)
    portable = root/"ComfyUI"
    python = portable/"python_embeded/python.exe"
    runtime = root/"data/ais-audio"
    os.environ.update(HF_HUB_OFFLINE="1",TRANSFORMERS_OFFLINE="1",NO_PROXY="localhost,127.0.0.1",PYTHONUTF8="1",PYTHONUNBUFFERED="1")
    with (folder/"production.log").open("w",encoding="utf8") as log:
        output = dict(stdout=log,stderr=subprocess.STDOUT)
        def run(*cmd):
            subprocess.run(cmd, check=True, **output)
        if not reuse_voice(folder):
            run(python,"-s","-B",HERE/"voice_worker.py","--runtime",runtime,"--out",folder,"--device",device())
        if reuse_song(folder):
            return
        # The TTS process has exited. The next model never shares its CUDA context.
        with socket.socket() as sock:
            sock.bind(("127.0.0.1",0))
            port = str(sock.getsockname()[1])
        url = "http://127.0.0.1:"+port
        user = folder/"comfy-user"
        user.mkdir()
        cmd = [python,"-s","ComfyUI/main.py","--listen","127.0.0.1","--port",port,
               "--offline","--disable-all-custom-nodes","--disable-auto-launch",
               "--user-directory",user,"--temp-directory",folder/"temporary",
               "--output-directory",folder/"work"]
        extra=[]
        if os.getenv("AIS_ACE_DIRECT")=="1":
            extra.append("--direct")
        if device()=="cpu":
            from split_ace import unpack
            paths=unpack(root/next(k for k in MODELS if "checkpoints" in k),runtime/"ace-split")
            cmd.extend(["--extra-model-paths-config",paths])
            extra.append("--split")
            cmd.extend(["--cpu","--bf16-unet","--bf16-text-enc","--disable-dynamic-vram","--disable-pinned-memory"])
            os.environ["OMP_NUM_THREADS"]="8"
        server = subprocess.Popen(cmd,cwd=portable,**output)
        try:
            opener = build_opener(ProxyHandler({}))
            for _ in range(180):
                if server.poll() is not None:
                    raise RuntimeError("Private ComfyUI failed to start")
                try:
                    with opener.open(url+"/system_stats",timeout=2) as reply:
                        if "system" in json.load(reply):
                            break
                except OSError:
                    time.sleep(1)
            else:
                raise TimeoutError("ComfyUI startup")
            run(sys.executable,"-B",HERE/"ace_worker.py","--url",url,"--out",folder,"--seed",os.getenv("AIS_SONG_SEED","6293"),"--timeout","3600",*extra)
        finally:
            if server.poll() is None:
                server.terminate()
                server.wait(timeout=20)
    from beat_report import inspect
    if os.getenv("AIS_CHORUS_EDIT")=="1":
        from arrange_song import arrange
        edit=json.loads((HERE/"chorus-edit.json").read_text("utf8"))
        raw=folder/"song-original.wav"
        (folder/"song.wav").rename(raw)
        arrange(raw,folder/"song.wav",edit)
        (folder/"song-edit.json").write_text(json.dumps(edit,indent=2),encoding="utf8")
    (folder/"rhythm.json").write_text(json.dumps(inspect(folder/"song.wav"),indent=2),encoding="utf8")


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--root",type=Path,required=True)
    parser.add_argument("--out",type=Path,required=True)
    args=parser.parse_args()
    produce(args.root,args.out)
