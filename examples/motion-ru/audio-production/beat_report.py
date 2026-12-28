"""Local rhythm diagnostic. A candidate tempo is never a vocal or creative approval."""
import argparse
import json
from pathlib import Path
import wave
import numpy as np


def bass_grid(bins):
    # Independent estimate from strong 50–100 Hz transients, once per kick.
    energy=bins[:,2:5].sum(axis=1)
    if not energy.size or energy.max()<=0:
        return None
    hits=[]
    for i in np.argsort(-energy):
        if energy[i]<energy.max()*.43:
            break
        if all(abs(i-j)>29 for j in hits):
            hits.append(int(i))
    if len(hits)<9:
        return None
    t=np.sort(hits)*.01+.02
    d=np.diff(t)
    spacing=float(np.median(d))
    if not .38<=spacing<=.81:
        return None
    steps=np.rint(d/spacing)
    if np.mean((steps==1)&(abs(d-spacing)<.035))<.8:
        return None
    indices=np.r_[0,np.cumsum(steps)]
    period,base=np.polyfit(indices,t,1)
    if max(abs(t-(base+period*indices)))>.04:
        return None
    return dict(bpm=round(float(60/period),1),hitFrames=np.rint(t*30).astype(int).tolist())


def resolve_tempo(bins, bass, spectral):
    """Compare recurrence on the same passages. The requested BPM is not a vote."""
    if not bass:
        return dict(method="unconfirmed",bpm=None,windows=[])
    bpm=bass["bpm"]
    if abs(bpm-spectral)<=2:
        return dict(method="agreement",bpm=bpm,windows=[])
    # Positive flux outside the kick band. A single spectral peak can be
    # a subdivision rather than the distance between successive attacks.
    env=np.maximum(0,np.diff(np.log1p(bins[:,5:300]),axis=0)).mean(axis=1)
    def correlation(x,tempo):
        delay=round(6000/tempo)
        a,b=x[:-delay],x[delay:]
        a=a-a.mean()
        b=b-b.mean()
        return round(float(a@b/max(1e-10,np.linalg.norm(a)*np.linalg.norm(b))),3)
    first,last=[round(bass["hitFrames"][i]*100/30) for i in (0,-1)]
    region=env[first:last]
    windows=[]
    if len(region)>=3*6*6000/min(bpm,spectral):
        for x in np.array_split(region,3):
            windows.append(dict(bassLag=correlation(x,bpm),spectralLag=correlation(x,spectral)))
    decisive=bool(windows) and all(w["bassLag"]>=.3 and w["bassLag"]-w["spectralLag"]>=.2 for w in windows)
    return dict(method="bass+recurrence" if decisive else "conflict",
                bpm=bpm if decisive else None,windows=windows)


def offbeats(signal, rate, hits):
    """Strongest audible attack in the middle half of each kick interval."""
    samples=rate//30
    pcm=signal[:len(signal)//samples*samples].reshape(-1,samples)
    db=10*np.log10(np.maximum(1e-12,np.mean(pcm**2,axis=1)))
    result=[]
    for left,right in zip(hits,hits[1:]):
        margin=(right-left+2)//4
        peaks=[i for i in range(max(1,left+margin),min(len(db),right-margin+1))
               if db[i]>-48 and db[i]-db[i-1]>=.75]
        result.append(max(peaks,key=lambda i:(db[i]-db[i-1],-abs(2*i-left-right)),default=None))
    return result


def pulses(signal, rate=48000, expected=108):
    hop=rate//100
    frames=np.lib.stride_tricks.sliding_window_view(signal,hop*4)[::hop]
    bins=np.abs(np.fft.rfft(frames*np.hanning(hop*4),axis=1))
    # Positive spectral flux with a separate low percussion band.
    def flux(m):
        f=np.maximum(0,np.diff(np.log1p(m),axis=0)).mean(axis=1)
        return np.minimum(f/max(1e-8,np.percentile(f,95)),2)
    envelope=.6*flux(bins[:,2:8])+.4*flux(bins[:,8:300])
    envelope=np.maximum(0,envelope-np.median(envelope))
    samples=np.arange(len(envelope))*.01+.03
    def score(bpm):
        period=60/bpm
        x=np.exp(2j*np.pi*samples/period)@envelope
        phase=(np.angle(x)/(2*np.pi)%1)*period
        return float(abs(x)/max(1e-9,envelope.sum())),float(phase)
    tempo=max((n/10 for n in range(750,1551)),key=lambda t:score(t)[0])
    strength,offset=score(tempo)
    bass=bass_grid(bins)
    if bass:
        bass["offbeatFrames"]=offbeats(signal,rate,bass["hitFrames"])
    decision=resolve_tempo(bins,bass,tempo)
    spectral=tempo
    if decision["method"]=="bass+recurrence":
        tempo=decision["bpm"]
        strength,_=score(tempo)
        offset=(bass["hitFrames"][0]/30)%(60/tempo)
    return dict(candidateBpm=tempo,coherence=round(strength,3),bass=bass,
        spectralBpm=spectral,decision=decision,tempoConflict=decision["method"]=="conflict",
        expectedBpm=expected,expectedCoherence=round(score(expected)[0],3),
        phaseSeconds=round(offset,3),status="NEEDS_LISTENING",
        candidateFrames=[round(float(t)*30) for t in np.arange(offset,len(signal)/rate,60/tempo)])


def inspect(path):
    import subprocess
    raw=subprocess.check_output(["ffmpeg","-v","error","-nostdin","-f","wav","-i",str(path),
                                 "-t","33","-ar","48000","-ac","2","-f","s16le","pipe:1"],timeout=30)
    x=np.frombuffer(raw,dtype="<i2").reshape(-1,2)
    return pulses(x.mean(axis=1)/32768)


if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("song",type=Path)
    args=p.parse_args()
    print(json.dumps(inspect(args.song),indent=2))
