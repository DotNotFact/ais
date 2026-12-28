"""Original 108 BPM arrangement for the AIS demo. No downloaded samples.

python arrange.py checks/new-take [--reading path-to-approved-phrase-wavs --narration script.json]
Requires NumPy and ffmpeg. Use only with the bundled 968-frame storyboard.
"""
import argparse
import json
from pathlib import Path
import subprocess
import wave

import numpy as np

HOME = Path(__file__).resolve().parent
SR = 48000
FPS = 30
N = 968 * SR // FPS
BEAT = 60 / 108
TAU = 2 * np.pi
HITS = (15, 30, 45, 51, 77, 97, 125, 135, 189, 270, 307, 435, 476, 510, 669, 836, 936)


def clock(seconds):
    return np.arange(round(seconds * SR)) / SR


def score():
    random = np.random.default_rng(108)
    music = np.zeros((N, 2))

    def put(at, signal, pan=0):
        i = round(at * SR)
        if i >= N:
            return
        y = signal[:N-i].copy()
        fade = min(len(y), SR // 50)
        y[-fade:] *= np.linspace(1, 0, fade)
        music[i:i+len(y)] += y[:, None] * np.sqrt([1-pan, 1+pan])

    def key(at, midi, level, pan=0, decay=.35):
        t = clock(min(3, decay * 6))
        phase = TAU * 440 * 2 ** ((midi-69)/12) * t
        tone = np.sin(phase + .95 * np.sin(phase * 2.003) * np.exp(-14*t))
        tone += .27 * np.sin(phase * 1.004) + .17 * np.sin(phase * 2) * np.exp(-6*t)
        env = (1 - np.exp(-350*t)) * np.exp(-t/decay)
        put(at, level * tone * env, pan)
        put(at + .75 * BEAT, level * .16 * tone * env, -.85*pan)

    # Bass, close piano voicing and an answering figure in the gaps.
    changes = [
        (38, (57, 61, 64, 66)), (37, (56, 59, 61, 64)),
        (35, (54, 57, 61, 62)), (33, (52, 56, 59, 61)),
        (38, (54, 57, 61, 64)), (40, (56, 59, 62, 66)),
        (30, (52, 57, 61, 64)), (37, (56, 59, 61, 64)),
        (38, (57, 61, 64, 66)), (35, (57, 61, 62, 66)),
        (40, (56, 59, 62, 66)), (42, (57, 61, 64, 68)),
        (38, (54, 57, 61, 64)), (40, (56, 59, 62, 66)),
        (33, (52, 57, 61, 71))]
    for bar, (root, chord) in enumerate(changes):
        at = bar * 4 * BEAT
        for j, note in enumerate(chord):
            key(at + .019*j, note, .086, (j-1.5)*.37, .98)
        for k, j in enumerate((2, 1, 3, 0)):
            if bar in (1, 6, 12) or bar == 14:
                break
            key(at + BEAT*(.75, 1.5, 2.5, 3.25)[k], chord[j]+12,
                .048 if bar < 8 else .067, (-1)**k*.49, .19)
        for delay, span in ((0, 2.1), (2.5, 1.25)):
            t = clock(span * BEAT)
            p = TAU * 440 * 2 ** ((root-69)/12) * t
            put(at + delay*BEAT, .21*(np.sin(p)+.23*np.sin(2*p)) *
                (1-np.exp(-21*t))*np.exp(-1.9*t))
    for beat in range(57):
        at = beat * BEAT
        if beat < 4 or 16 <= beat < 20 or 50 <= beat < 56:
            continue
        if beat % 2 == 0 or beat % 8 == 7:
            t = clock(.38)
            put(at, .32*np.sin(TAU*(50*t + 1.8*(1-np.exp(-58*t)))) *
                (1-np.exp(-550*t))*np.exp(-13*t))
        else:
            t = clock(.21)
            air = random.normal(size=len(t))
            put(at+.011, (.098*np.sin(TAU*194*t) + .15*np.convolve(
                air, np.ones(6)/6, mode='same')) * (1-np.exp(-520*t))*np.exp(-27*t))
        t = clock(.13)
        put(at+BEAT*.52, .026*np.diff(random.normal(size=len(t)+1)) *
            (1-np.exp(-300*t))*np.exp(-40*t), .36)
    # Exact picture cues stay on film time, independent of the drum grid.
    for frame, note in zip(HITS, (69,73,76,78,76,73,71,66,73,69,76,76,73,69,76,73,81)):
        at = frame/FPS
        if frame in (135,270,435,510,669,836):
            t = clock(.38)
            whoosh = np.convolve(random.normal(size=len(t)), np.ones(29)/29, mode='same')
            put(at-.28, .046*whoosh*np.sin(np.pi*t/.38)**3, -.35)
        key(at, note, .089, .21 if frame%2 else -.21, .43 if frame >= 669 else .16)
    # Short physical taps for the rail pair, typing, lens, render steps and twigs.
    for frame in (15, 30, 45, 59, 76, 96, 130, 162, 174, 186, 198, 210, 222,
                  269, 307, 348, 382, 387, 391, 394, 399, 403, 408, 435, 439,
                  476, 490, 512, 530, 551, 578, 613, 647, 670, 721, 741, 753,
                  766, 780, 840, 870, 904, 936):
        t = clock(.16)
        pitch = 253 + (frame * 37) % 228
        phase = TAU*pitch*(t+.0024*(1-np.exp(-150*t)))
        body = np.sin(phase)+.35*np.sin(phase*1.62)+.19*np.sin(phase*2.35)
        tick = np.convolve(random.normal(size=len(t)), np.ones(7)/7, mode='same')
        tap = (body*np.exp(-47*t)+tick*np.exp(-125*t))*(1-np.exp(-2800*t))
        put(frame/FPS, (.068 if 380<frame<415 else .14)*tap, .35*np.sin(frame))
    # Let the opening impacts speak before the harmonic bed swells in.
    music[:SR*2] *= np.linspace(.22, 1, SR*2)[:,None]**.62
    music[-SR:] *= np.linspace(1,0,SR)[:, None]**2
    return music


def reading(folder, script):
    voice = np.zeros(N)
    previous = 0
    for line in json.loads(script.read_text(encoding='utf-8-sig')):
        a, b = [line[k]*SR//FPS for k in ('start', 'end')]
        if not previous <= a < b <= N:
            raise ValueError('Invalid narration timing')
        previous = b
        file = folder / f"{line['start']}.wav"
        if not file.is_file() or file.stat().st_size > 16*1024**2:
            raise ValueError(file)
        raw = subprocess.check_output([
            'ffmpeg','-nostdin','-v','error','-f','wav','-i',str(file),
            '-t','10','-ac','1','-ar',str(SR),'-f','f32le',
            '-af','highpass=f=78,equalizer=f=320:t=q:w=1:g=-1.7,lowpass=f=9100','-'
        ], timeout=15)
        x = np.frombuffer(raw, '<f4')
        edges = np.flatnonzero(abs(x) > .001)
        if not len(edges):
            raise ValueError(f'Silent line {file}')
        x = x[max(0,edges[0]-2400):edges[-1]+4800]
        if len(x) > b-a:
            rate = len(x)/(b-a-2400)
            if rate > 1.28:
                raise ValueError(f'Record a shorter take for {file}')
            x = np.frombuffer(subprocess.check_output([
                'ffmpeg','-v','error','-f','f32le','-ac','1','-ar',str(SR),'-i','pipe:0',
                '-af',f'atempo={rate:.6f}','-f','f32le','pipe:1'
            ], input=x.tobytes(), timeout=12), '<f4')
            if len(x) > b-a or not len(x):
                raise ValueError(f'Voice slot overflow: {file}')
        voice[a:a+len(x)] = np.tanh(.105*x/np.sqrt(np.mean(x*x)))
    return voice[:,None]


def save(path, audio, peak):
    if not np.all(np.isfinite(audio)) or not np.any(audio):
        raise ValueError(path)
    samples = np.rint(audio*(32767*peak/np.max(abs(audio)))).astype('<i2')
    with wave.open(str(path),'wb') as out:
        out.setparams((samples.shape[1], 2, SR, N, 'NONE',''))
        out.writeframes(samples.tobytes())


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('destination', type=Path)
    parser.add_argument('--reading', type=Path)
    parser.add_argument('--narration', type=Path, default=HOME/'narration.json')
    args = parser.parse_args()
    narration = reading(args.reading, args.narration) if args.reading else None
    args.destination.mkdir(parents=True, exist_ok=False)
    save(args.destination/'song.wav', score(), .54)
    if narration is not None:
        save(args.destination/'voice.wav', narration, .77)
