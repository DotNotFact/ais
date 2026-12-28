"""One isolated Qwen VoiceDesign process. Called by the AIS queue."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
STYLE = ("Native Russian female voice, young adult, warm airy pop mezzo, close-mic "
         "and intimate, a gentle smile. Fluid conversational phrasing, soft attacks, no announcer cadence. "
         "No music, no room reverb. Keep one consistent voice across the campaign.")


def slot_budget(lines, text):
    return min(l["end"]-l["start"] for l in lines if l["text"]==text)/30


def configure(runtime):
    sys.path.insert(0, str(runtime / "python"))
    sys.path.insert(1, str(HERE.parent))
    sys.path.insert(2, str(HERE))
    os.environ.update(HF_HUB_OFFLINE="1", TRANSFORMERS_OFFLINE="1",
                      HF_HUB_DISABLE_TELEMETRY="1", TOKENIZERS_PARALLELISM="false")


def run(args):
    configure(args.runtime)
    import numpy as np
    import torch
    import soundfile as sf
    from qwen_tts import Qwen3TTSModel
    from arrange import reading, save
    if args.check:
        from phrase_cut import separate
        print("VoiceDesign imports OK", torch.__version__)
        return
    if not args.out:
        raise ValueError("Missing job folder")
    if args.device=="cpu":
        torch.set_num_threads(min(8,torch.get_num_threads()))
    print("Loading Qwen3 VoiceDesign",args.device,flush=True)
    model = Qwen3TTSModel.from_pretrained(
        str(args.runtime / "voice"), device_map=args.device,
        dtype=torch.bfloat16 if args.device == "cuda:0" else torch.float32,
        attn_implementation="sdpa", local_files_only=True)
    script = HERE / "narration-sung-cut.json"
    script_bytes=script.read_bytes()
    lines = json.loads(script_bytes)
    folder = args.out / "takes"
    folder.mkdir()
    # Same prompt, seed and recording for repeated lines, including the closing brand.
    chosen = {}
    report = []
    continuous=os.getenv("AIS_CONTINUOUS_VOICE","1")=="1"
    if continuous:
        from phrase_cut import separate
        texts=list(dict.fromkeys(l["text"] for l in lines))
        windows=[(slot_budget(lines,t),min(slot_budget(lines,t),max(.65,len(t)/13))) for t in texts]
        prompt="\n\n".join(texts)
        for attempt in range(3):
            seed=args.seed+1+attempt
            torch.manual_seed(seed)
            print("Single narrator take",seed,flush=True)
            waves,sr=model.generate_voice_design(text=prompt,language="Russian",instruct=STYLE+
                " Read in one voice. Pronounce Аис as a single Russian word. Pause half a second between sentences.",
                max_new_tokens=320)
            take=np.asarray(waves[0],dtype=np.float32).reshape(-1)
            session=folder/f"session-{seed}.wav"
            sf.write(session,take,sr,subtype="PCM_16")
            # Cut the exact PCM checked at release. Rounding near a silence
            # threshold can otherwise change the detected boundary.
            pcm,rate=sf.read(session,dtype="int16")
            cuts=separate(pcm.astype(float)/32768,rate,windows)
            if cuts:
                args.seed=seed
                break
        if not cuts:
            raise ValueError("No safe phrase boundaries in the continuous recording")
        chosen={text:(part,sr,0) for text,part in zip(texts,cuts,strict=True)}
    for line in lines:
        text = line["text"]
        budget = slot_budget(lines,text)
        print("Voice slot",line["start"],"budget",round(budget,2),flush=True)
        if text not in chosen:
            aliases = [text]*3
            for n,spoken in enumerate(aliases):
                torch.manual_seed(args.seed)
                instruction = STYLE + ["", " Brisk, no lead-in.", " Very concise, quick clean articulation."][n]
                waves, sr = model.generate_voice_design(
                    text=spoken, language="Russian", instruct=instruction, max_new_tokens=128)
                x = np.asarray(waves[0], dtype=np.float32).reshape(-1)
                active = np.flatnonzero(abs(x) > .005)
                if not active.size or not np.isfinite(x).all():
                    continue
                x = x[max(0,active[0]-sr//50):active[-1]+sr//20]
                print("Candidate",n,"seconds",round(len(x)/sr,3),flush=True)
                if .25 < len(x)/sr <= budget * 1.12:
                    chosen[text] = (x, sr, n)
                    break
                sf.write(folder / (str(line["start"])+f"-rejected-{n}.wav"), x, sr, subtype="PCM_16")
            if text not in chosen:
                raise ValueError("No intelligible-duration take at "+str(line["start"]))
        x, sr, n = chosen[text]
        if len(x)/sr > budget*1.12:
            raise ValueError("Repeated line would need excessive compression")
        sf.write(folder / (str(line["start"])+".wav"), x, sr, subtype="PCM_16")
        report.append(dict(frame=line["start"], duration=len(x)/sr, attempt=n, seed=args.seed))
    save(args.out/"voice.wav", reading(folder, script), .77)
    (args.out/"voice.json").write_text(json.dumps(dict(model="Qwen3-TTS-12Hz-1.7B-VoiceDesign",
        segmentation="pause-rank-v2",scriptSha256=hashlib.sha256(script_bytes).hexdigest(),
        instructions=STYLE, continuous=continuous, takes=report, status="NEEDS_AUDITION"), indent=2), encoding="utf8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--runtime", type=Path, required=True)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--device", choices=["cpu","cuda:0"], default="cpu")
    parser.add_argument("--seed", type=int, default=1287)
    parser.add_argument("--check", action="store_true")
    run(parser.parse_args())
