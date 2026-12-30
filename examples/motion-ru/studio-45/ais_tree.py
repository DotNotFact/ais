"""M04: audit the existing edit and model a timing change without rendering or JS."""
import argparse
import json
from math import dist, isfinite
from pathlib import Path
import re
import subprocess
import sys

HERE = Path(__file__).resolve().parent
FPS = 30
BEAT = .625
START, STOP = 950, 1175  # tree entry, first frame with nonzero wipe


def ease(x, a, b):
    t = min(1., max(0., (x-a)/(b-a)))
    return t*t*(3-2*t)


def local(frame):
    b = frame / FPS / BEAT
    return b - 28 + .52*ease(b, 51.25, 54.1) - .52*ease(b, 59, 62.66)


def geometry(source, revised=False):
    js = re.sub(r'\s+', '', source)
    for fragment in (
        'letb=t/.625;', 'draw(f/30)', 'if(b>50.64&&b<64.04)at(-W*ease(b,62.66,64)',
        'tree(b-28+.52*ease(b,51.25,54.1)-.52*ease(b,59,62.66))',
        'if(i===0)returnlet[u,v,w]=skeleton[p]', 'times[i]=start+l',
        ('constlength=(b-25.5)*390' if revised else 'constlength=(b-28)*500'), 'Math.floor((length-start)/l*60)',
        'if(n<1||i===0)return', 'at(218,895,1,-.671,1,()=>{',
        ('letgrowth=ease(b,25.39,26.24)' if revised else 'letgrowth=ease(b,27.89,28.64)'), 'c.rect(-345,-65,355*growth,130)',
        ('lett=25.5+times[i+20]/390,v=out(b,t,t+.46)' if revised else 'lett=26.2+(i*7%5)*.24,v=out(b,t,t+.46)'), 'if(a<=.0001||z<=0)return',
        'out=(x,a,b)=>1-(1-lin(x,a,b))**3',
    ):
        if fragment not in js:
            raise ValueError(f'Unsupported source: {fragment}')
    names = re.findall(r"^const names='([^']+)'\.split\(' '\)$", source, re.M)
    if len(names) != 1 or len(names[0].split()) != 30:
        raise ValueError('Expected thirty names')
    arrays = []
    for key, n, width in [('joints', 20, 4), ('tips', 30, 3)]:
        raw = re.findall(r'^const '+key+r'=(.+)$', source, re.M)
        if len(raw) != 1:
            raise ValueError(key)
        rows = json.loads(raw[0])
        if not isinstance(rows, list) or len(rows) != n or not all(
                isinstance(row, list) and len(row) == width
                and all(type(x) in (float, int) and isfinite(x) for x in row) for row in rows):
            raise ValueError(key)
        arrays.append(rows)
    joints, tips = arrays
    if joints[0][3] != -1 or joints[1][:2] != [218, 895]:
        raise ValueError('Unexpected root placement')
    nodes = joints + [[x, y, 1.3, p] for p, x, y in tips]
    distances = [0.]
    for i, (x, y, _, p) in enumerate(nodes[1:], 1):
        if type(p) is not int or not 0 <= p < min(20, i):
            raise ValueError('Bad parent')
        length = dist([x, y], joints[p][:2])
        if not length:
            raise ValueError('Zero length')
        distances.append(distances[p] + length)
    return list(zip(names[0].split(), distances[20:])), distances[1]


def first(test):
    return next((f for f in range(START, STOP) if test(local(f))), STOP)


def measure(geometry_data, proposed=False):
    tips, root = geometry_data
    origin, speed, root_start, root_stop = ((25.5, 390, 25.39, 26.24) if proposed
                                           else (28., 500, 27.89, 28.64))
    rows = []
    for i, (name, distance) in enumerate(tips):
        t = origin + distance/speed if proposed else 26.2 + (i*7 % 5)*.24
        tip = first(lambda b: (b-origin)*speed >= distance)
        label = first(lambda b: 1-(1-min(1., max(0., (b-t)/.46)))**3 > .0001)
        full = first(lambda b: b >= t+.46)
        rows.append(dict(name=name, branch_frame=tip, label_frame=label,
                         full_frame=full, lead_frames=tip-label))
    all_tips = max(r['branch_frame'] for r in rows)
    last = max(all_tips, max(r['full_frame'] for r in rows))
    worst = max(rows, key=lambda r: r['lead_frames'])
    # Letterform clip must reveal x=1 before the first child can grow.
    terminal = first(lambda b: -345 + 355*ease(b, root_start, root_stop) >= 1)
    child = first(lambda b: (b-origin)*speed >= root)
    return dict(origin=origin, speed=speed, root_terminal_frame=terminal, root_distance_frame=child,
                early=sum(r['lead_frames'] > 0 for r in rows),
                largest_lead_frames=worst['lead_frames'], largest_lead_label=worst['name'] if worst['lead_frames'] > 0 else None,
                all_tips_window=[all_tips, STOP], all_tips_seconds=(STOP-all_tips)/FPS,
                all_full_window=[last, STOP], all_full_seconds=(STOP-last)/FPS,
                labels=rows)


def sample(video):
    """Count dark pixels at the late tip and root. Evidence only, not text recognition."""
    import numpy as np
    frames = [1035, 1055, 1120, 1174]
    select = '+'.join(f'eq(n\\,{n})' for n in frames)
    data = subprocess.check_output(['ffmpeg', '-v', 'error', '-threads', '3', '-i', str(video),
                                    '-vf', 'select='+select, '-fps_mode', 'passthrough',
                                    '-pix_fmt', 'rgb24', '-an', '-f', 'rawvideo', '-'])
    images = np.frombuffer(data, np.uint8).reshape((len(frames), 1080, 1920, 3))
    regions = dict(late_label=(1625,130,1890,229), root=(49,882,241,1060))
    return {f: {name: int((im[y:Y,x:X].max(axis=2) < 120).sum())
                for name, (x,y,X,Y) in regions.items()} for f, im in zip(frames, images)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--video', action='store_true', help='Sample existing MP4 via ffmpeg')
    parser.add_argument('--details', action='store_true')
    args = parser.parse_args()
    try:
        geo = geometry((HERE/'master.cjs').read_text(encoding='utf8'))
        variant = HERE/'master-tree.cjs'
        if variant.exists():
            new_geo = geometry(variant.read_text(encoding='utf8'), revised=True)
            if geo != new_geo:
                raise ValueError('Tree coordinates or names changed')
            result = dict(before=measure(geo), after_source=measure(new_geo, True))
        else:
            result = dict(before=measure(geo), after_simulated=measure(geo, True))
        if not args.details:
            for report in result.values():
                report.pop('labels')
        if args.video:
            result['before_dark_pixels'] = sample(HERE/'master-video.mp4')
    except (OSError, ValueError, KeyError, TypeError, ZeroDivisionError, subprocess.SubprocessError) as err:
        print(f'Tree check failed: {err}', file=sys.stderr)
        return 1
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
