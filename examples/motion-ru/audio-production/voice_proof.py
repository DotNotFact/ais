"""Verify the assembled voice against one PCM session, including repeated lines."""
import hashlib
import json
from pathlib import Path
import sys
import tempfile
import wave
import numpy as np
from phrase_cut import separate
from voice_worker import HERE, slot_budget
sys.path.insert(0,str(HERE.parent))
from arrange import reading, save


def proof(folder):
    script=HERE/"narration-sung-cut.json"
    lines=json.loads(script.read_bytes())
    meta=json.loads((folder/"voice.json").read_bytes())
    rows=meta["takes"]
    seed=rows[0].get("seed") if rows else None
    if (type(seed)!=int or not 0<=seed<=2**32-1 or
        meta.get("model")!="Qwen3-TTS-12Hz-1.7B-VoiceDesign" or
        meta.get("scriptSha256")!=hashlib.sha256(script.read_bytes()).hexdigest() or
        meta.get("continuous") is not True or meta.get("segmentation")!="pause-rank-v2" or
        len(rows)!=len(lines) or any(type(r.get("seed"))!=int or r["seed"]!=seed or
            r.get("frame")!=line["start"] for r,line in zip(rows,lines))):
        raise ValueError("Invalid voice provenance")
    session=folder/"takes"/f"session-{seed}.wav"
    if session.resolve().parent!=folder.resolve()/"takes" or session.stat().st_size>16000000:
        raise ValueError("Invalid session file")
    with wave.open(str(session),"rb") as f:
        rate=f.getframerate()
        if f.getnchannels()!=1 or f.getsampwidth()!=2 or rate!=24000:
            raise ValueError("Expected 24 kHz mono PCM16")
        x=np.frombuffer(f.readframes(f.getnframes()),dtype="<i2")
    texts=list(dict.fromkeys(l["text"] for l in lines))
    windows=[(slot_budget(lines,t),min(slot_budget(lines,t),max(.65,len(t)/13))) for t in texts]
    parts=separate(x.astype(float)/32768,rate,windows)
    if not parts:
        raise ValueError("Cannot reproduce session boundaries")
    by_text=dict(zip(texts,parts,strict=True))
    with tempfile.TemporaryDirectory() as tmp:
        for line,row in zip(lines,rows):
            part=by_text[line["text"]]
            if abs(row["duration"]-len(part)/rate)>1e-6:
                raise ValueError("Voice duration changed")
            with wave.open(str(Path(tmp)/f"{line['start']}.wav"),"wb") as w:
                w.setparams((1,2,rate,0,"NONE",""))
                w.writeframes(np.rint(part*32768).astype("<i2").tobytes())
        target=Path(tmp)/"assembled.wav"
        save(target,reading(Path(tmp),script),.77)
        digest=hashlib.sha256(target.read_bytes()).hexdigest()
    if digest!=hashlib.sha256((folder/"voice.wav").read_bytes()).hexdigest():
        raise ValueError("Session does not reproduce voice.wav")
    return dict(seed=seed,sessionSha256=hashlib.sha256(session.read_bytes()).hexdigest(),
                voiceSha256=digest,lines=len(lines))


if __name__=="__main__":
    print(json.dumps(proof(Path(sys.argv[1]))))
