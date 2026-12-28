"""Split one recording only at measured, quiet inter-phrase boundaries."""
import numpy as np


def separate(x, sr, windows):
    # Candidate pauses are at least 90 ms. Never cut to force a target duration.
    hop=sr//100
    n=len(x)//hop
    if n==0 or not windows or not np.isfinite(x).all():
        return None
    peak=np.max(np.abs(x[:n*hop].reshape(n,hop)),axis=1)
    active=np.flatnonzero(peak>max(.004,float(np.max(peak))*.024))
    if not active.size:
        return None
    gaps=np.flatnonzero(np.diff(active)>=10)
    # The prompt requests long inter-sentence pauses. Never move a syllable
    # to the next line merely because the resulting duration fits better.
    ranked=sorted(gaps,key=lambda i:active[i+1]-active[i],reverse=True)
    needed=len(windows)-1
    if len(ranked)<needed:
        return None
    if needed:
        width=lambda i:active[i+1]-active[i]-1
        if width(ranked[needed-1])<24 or (len(ranked)>needed and
                width(ranked[needed-1])-width(ranked[needed])<4):
            return None
    cuts=[(active[0],active[0])]+[(active[i]+1,active[i+1]) for i in sorted(ranked[:needed])]+[(active[-1]+1,active[-1]+1)]
    parts=[]
    for (budget,estimate),prev,nxt in zip(windows,cuts[:-1],cuts[1:],strict=True):
        a=max(0,prev[1]-3)*hop
        b=min(len(x),(nxt[0]+5)*hop)
        if not max(.3,estimate*.46)<=(b-a)/sr<=budget*1.12:
            return None
        parts.append(x[a:b])
    return parts
