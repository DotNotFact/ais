"""Apply a reviewed beat edit only to the exact approved input take."""
import argparse
import hashlib
import json
from pathlib import Path
import wave
import numpy as np


def arrange(src, dest, plan):
    raw=src.read_bytes()
    if hashlib.sha256(raw).hexdigest()!=plan["sourceSha256"]:
        raise ValueError("Song edit belongs to another take")
    import io
    with wave.open(io.BytesIO(raw)) as f:
        params=f.getparams()
        if params.sampwidth!=2 or params.framerate!=48000 or params.nchannels!=2:
            raise ValueError("Expected stereo 48 kHz PCM16")
        x=np.frombuffer(f.readframes(params.nframes),dtype="<i2").reshape(-1,2).astype(float)
    step=48000*60/plan["bpm"]
    fade=round(48*plan["crossfadeMs"])
    if not 96<=fade<=4800 or not 60<=plan["bpm"]<=200:
        raise ValueError("Invalid edit timing")
    y=x.copy()
    last=0
    ramp=(.5-.5*np.cos(np.linspace(0,np.pi,fade)))[:,None]
    for i,(begin,end,source) in enumerate(plan["beats"]):
        a,b,s=[round(i*step) for i in (begin,end,source)]
        if a<last or s<0 or b>len(x) or b-a<2*fade or s+b-a>len(x):
            raise ValueError("Unusable beat range")
        last=b
        part=x[s:s+b-a].copy()
        if i and plan["beats"][i-1][1]==begin:
            pass  # The previous clip already transitioned to this source.
        elif a:
            part[:fade]=y[a:a+fade]*(1-ramp)+part[:fade]*ramp
        else:
            part[:fade]*=ramp
        following=plan["beats"][i+1:i+2]
        if following and following[0][0]==end:
            next_start=round(following[0][2]*step)
            if next_start<fade or next_start>len(x):
                raise ValueError("Missing preroll for joined cuts")
            part[-fade:]=part[-fade:]*(1-ramp)+x[next_start-fade:next_start]*ramp
        else:
            part[-fade:]=part[-fade:]*(1-ramp)+x[b-fade:b]*ramp
        y[a:b]=part
    with dest.open("xb") as stream, wave.open(stream,"wb") as w:
        w.setparams(params)
        w.writeframes(np.rint(y).astype("<i2").tobytes())


if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("source",type=Path)
    p.add_argument("plan",type=Path)
    p.add_argument("output",type=Path)
    args=p.parse_args()
    arrange(args.source,args.output,json.loads(args.plan.read_text("utf8")))
