"""Export rehearsal sheet and MIDI for a sung cut. No audio engine or render."""
import json
import struct
from pathlib import Path

HOME = Path(__file__).resolve().parent.parent
OUT = HOME / "checks" / "audio-production"
PPQ = 480
BPM = 108
FPS = 30
END = 968

# Eighth-note start, duration in eighths, MIDI pitch, sung syllable, accent.
HOOK = [
    (1, 1, 57, "Ло", False), (2, 2, 61, "ви", True),
    (5, 1, 59, "ло", False), (6, 2, 64, "ви", True),
    (9, 1, 61, "по", False), (10, 2, 64, "ка", True),
    (13, 1, 59, "го", False), (14, 1.5, 61, "рит", True),
]
REPLY = [
    (96, 1, 57, "Тот", False), (98, 2, 61, "са", True),
    (100, 1, 59, "мый", False), (102, 2, 66, "кадр", True),
    (105, 1, 64, "что", False), (107, 1, 59, "вну", False),
    (108, 3, 64, "три", True),
]


def variable(number):
    data = bytes([number & 127])
    while number > 127:
        number >>= 7
        data = bytes([128 | (number & 127)]) + data
    return data


def track(events):
    data = bytearray()
    previous = 0
    for tick, event in sorted(events, key=lambda pair: pair[0]):
        data.extend(variable(tick - previous))
        data.extend(event)
        previous = tick
    data.extend(variable(round(END * PPQ * BPM / (60 * FPS)) - previous))
    data.extend(b"\xff\x2f\x00")
    return b"MTrk" + struct.pack(">I", len(data)) + data


def export():
    lines = json.loads((HOME / "narration-ais.json").read_text(encoding="utf-8-sig"))
    chosen = [line for line in lines if 141 <= line["start"] <= 588 or line["start"] == 935]
    if [line["start"] for line in chosen] != [173, 249, 325, 370, 438, 515, 588, 935]:
        raise ValueError("Check narration edit against new storyboard")
    # Leave two frames after the final sung syllable. Start the spoken logo on the pickup.
    chosen[-1]["start"] = 927
    chosen[2]["start"] = 323
    notes = HOOK + [(i + 80, d, p, s, a) for i, d, p, s, a in HOOK] + REPLY
    tempo = round(60_000_000 / BPM).to_bytes(3, "big")
    events = [(0, b"\xff\x51\x03" + tempo), (0, b"\xff\x58\x04\x04\x02\x18\x08"),
              (0, b"\xff\x59\x02\x03\x00"), (0, b"\xc0\x00")]
    sheet = []
    previous = 0
    for i, duration, pitch, syllable, accent in notes:
        start, stop = [round(x * PPQ / 2) for x in (i, i + duration)]
        t0, t1 = [tick * 60 / (BPM * PPQ) for tick in (start, stop)]
        if not previous <= t0 < t1 <= END / FPS:
            raise ValueError("Overlapping melody or invalid length")
        if any(t0 < line["end"]/FPS and t1 > line["start"]/FPS for line in chosen):
            raise ValueError("Overlapping lead and narration")
        previous = t1
        text = syllable.encode("utf-8")
        events.extend([(start, b"\xff\x05" + variable(len(text)) + text),
                       (start, bytes([144, pitch, 92 if accent else 65])),
                       (stop, bytes([128, pitch, 0]))])
        sheet.append(dict(start=round(t0, 4), end=round(t1, 4), midi=pitch,
                          syllable=syllable, accent=accent))
    OUT.mkdir(exist_ok=True, parents=True)
    header = struct.pack(">4sIHHH", b"MThd", 6, 0, 1, PPQ)
    (OUT / "lead.mid").write_bytes(header + track(events))
    for name, data in [("syllables", sheet), ("narration-sung-cut", chosen)]:
        (OUT / (name + ".json")).write_text(
            json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"{len(notes)} syllables, {len(chosen)} lines, no overlaps")


if __name__ == "__main__":
    export()
