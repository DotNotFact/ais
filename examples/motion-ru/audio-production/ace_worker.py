"""AIS queue worker. Submit one ACE-Step 1.5 job to an already running ComfyUI."""
import argparse
import array
import json
import math
import subprocess
import tempfile
import time
import wave
from pathlib import Path
from urllib.error import HTTPError
from urllib.parse import urlencode, urlsplit
from urllib.request import Request, urlopen

RATE = 48000
SECONDS = 968 / 30
# Extra tail aligned to 25 latent steps per second, trimmed in PCM before release.
GEN_SECONDS = 36.0
SAMPLES = 968 * RATE // 30
MODEL = "ace_step_1.5_turbo_aio.safetensors"


def graph(seed, split=False, direct=False):
    # ComfyUI audio_ace_step_1_5_checkpoint template, temporary FLAC output.
    def node(kind, **inputs):
        return {"class_type": kind, "inputs": inputs}

    nodes = {
        "1": node("CheckpointLoaderSimple", ckpt_name=MODEL),
        "2": node("TextEncodeAceStepAudio1.5", clip=["1", 1], seed=seed,
                  bpm=108, duration=GEN_SECONDS, timesignature="4", language="ru",
                  keyscale="A major", generate_audio_codes=True, cfg_scale=2.0,
                  temperature=0.85, top_p=0.9, top_k=0, min_p=0.0,
                  tags="Russian electropop, energetic four on the floor, confident adult female "
                       "lead singer, native Russian diction, rhythmic catchy hook right on the "
                       "first beat. Punchy kick, crisp claps, sidechained bass, bright synth "
                       "arpeggio, polished radio mix. Extended instrumental dance break "
                       "between choruses. Final chorus grows into a full instrumental outro.",
                  lyrics="[Chorus]\nЛови, лови!\nПока горит!\n\n"
                         "[Instrumental]\n\n[Instrumental Break]\n\n"
                         "[Chorus]\nЛови, лови!\nПока горит\n"
                         "Тот самый кадр,\nЧто внутри!\n\n[Outro]\n[Instrumental]"),
        "3": node("ModelSamplingAuraFlow", model=["1", 0], shift=3.0),
        "4": node("ConditioningZeroOut", conditioning=["2", 0]),
        "5": node("EmptyAceStep1.5LatentAudio", seconds=GEN_SECONDS, batch_size=1),
        "6": node("KSampler", model=["3", 0], positive=["2", 0], negative=["4", 0],
                  latent_image=["5", 0], seed=seed, steps=8, cfg=1.0,
                  sampler_name="euler", scheduler="simple", denoise=1.0),
        "7": node("VAEDecodeAudio", samples=["6", 0], vae=["1", 2]),
        "8": node("PreviewAudio", audio=["7", 0]),
    }
    if direct:
        nodes["2"]["inputs"].update(generate_audio_codes=False,
            tags="Russian synthpop advertising soundtrack, upbeat rhythmic pop, adult female lead "
                 "vocal in clear Russian, punchy kick and claps, melodic synth bass. Two short vocal "
                 "hooks, long instrumental interlude, clean studio production.",
            lyrics="[Chorus]\nЛови, лови, пока горит!\n\n[Instrumental Break]\n\n"
                   "[Chorus]\nЛови, лови, пока горит\nТот самый кадр, что внутри!\n[Instrumental Outro]")
    if split:
        nodes["1"]=node("UNETLoader",unet_name="ais_ace_turbo.safetensors",weight_dtype="default")
        nodes["9"]=node("DualCLIPLoader",clip_name1="ais_ace_small.safetensors",
                        clip_name2="ais_ace_large.safetensors",type="ace",device="default")
        nodes["10"]=node("VAELoader",vae_name="ais_ace_vae.safetensors")
        nodes["2"]["inputs"]["clip"]=["9",0]
        nodes["7"]["inputs"]["vae"]=["10",0]
    return nodes


def check_song(path):
    markers = json.loads(Path(__file__).with_name("syllables.json").read_text("utf8"))
    levels = []
    with wave.open(str(path), "rb") as wav:
        if wav.getparams()[:4] != (2, 2, RATE, SAMPLES):
            raise ValueError(f"Unexpected WAV format or length: {wav.getparams()}")
        data = wav.readframes(SAMPLES)
        if len(data) != 4 * SAMPLES:
            raise ValueError("Truncated PCM")
        for marker in markers:
            start, end = (round(marker[k] * RATE) for k in ("start", "end"))
            if not 0 <= start < end <= SAMPLES:
                raise ValueError(f"Invalid syllable window: {marker}")
            values = array.array("h", data[start*4:end*4])
            rms = math.sqrt(sum(x*x for x in values) / len(values))
            if rms == 0:
                raise ValueError(f"Silent syllable window: {marker}")
            levels.append({**marker, "mix_dbfs": round(20 * math.log10(rms / 32768), 2)})
    return {"samples_per_channel": SAMPLES, "sample_rate": RATE, "channels": 2,
            "mix_windows": levels, "vocals_verified": False}


def export_song(flac, out, timeout):
    with tempfile.TemporaryDirectory(dir=out) as folder:
        tmp = Path(folder) / "song.wav"
        subprocess.run(["ffmpeg", "-v", "error", "-nostdin", "-f", "flac", "-i", "pipe:0",
                        "-af", f"aresample={RATE},atrim=end_sample={SAMPLES},"
                               f"afade=t=out:ss={SAMPLES - RATE // 10}:ns={RATE // 10}",
                        "-ac", "2", "-c:a", "pcm_s16le", str(tmp)],
                       input=flac, check=True, timeout=timeout)
        report = check_song(tmp)
        tmp.replace(out / "song.wav")
        return report


def request(url, timeout, path, body=None):
    data = None if body is None else json.dumps(body).encode()
    req = Request(url + path, data=data, headers={"Content-Type": "application/json"})
    try:
        with urlopen(req, timeout=timeout) as response:
            if path == "/free":
                return None
            return response.read() if path.startswith("/view?") else json.load(response)
    except HTTPError as exc:
        raise RuntimeError(f"ComfyUI {exc.code}: {exc.read(2048).decode(errors='replace')}") from exc


def run(api, args, log):
    prompt = graph(args.seed,getattr(args,"split",False),getattr(args,"direct",False))
    log("submit", graph=prompt)
    job = api("/prompt", {"prompt": prompt})["prompt_id"]
    log("queued", prompt_id=job)
    deadline = time.monotonic() + args.timeout
    while True:
        entry = api("/history/" + job).get(job)
        if entry:
            break
        if time.monotonic() >= deadline:
            raise TimeoutError(f"Job {job} timed out. Queue left intact.")
        time.sleep(args.poll)
    try:
        status = entry["status"]
        if status["status_str"] != "success" or not status["completed"]:
            raise RuntimeError(f"ComfyUI job failed: {str(status)[-2000:]}")
        item, = entry["outputs"]["8"]["audio"]
        query = urlencode({key: item[key] for key in ("filename", "subfolder", "type")})
        log("generated", audio=item)
        return export_song(api("/view?" + query), args.out, args.io_timeout)
    finally:
        queue = api("/queue")
        if queue["queue_running"] == [] and queue["queue_pending"] == []:
            api("/free", {"unload_models": True, "free_memory": True})
            log("unload_requested")
        else:
            log("unload_skipped_busy")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--split",action="store_true")
    parser.add_argument("--direct",action="store_true")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--seed", type=int, required=True)
    parser.add_argument("--timeout", type=float, default=1800)
    parser.add_argument("--io-timeout", type=float, default=90)
    parser.add_argument("--poll", type=float, default=2)
    args = parser.parse_args()
    url = urlsplit(args.url)
    if url.scheme != "http" or url.hostname not in ("localhost", "127.0.0.1", "::1"):
        parser.error("Use a local ComfyUI HTTP URL")
    if not 0 <= args.seed < 2**64:
        parser.error("Expected an unsigned 64-bit seed")
    args.out.mkdir(parents=True, exist_ok=True)

    def log(event, **details):
        record = {"time": time.time(), "seed": args.seed, "event": event, **details}
        with (args.out / "ace.jsonl").open("a", encoding="utf8") as stream:
            print(json.dumps(record, ensure_ascii=False), file=stream)
        print(event, details.get("prompt_id", ""), flush=True)

    def api(path, body=None):
        return request(args.url.rstrip("/"), args.io_timeout, path, body)

    try:
        report = run(api, args, log)
        log("exported", **report)
    except Exception as exc:
        log("failed", error=str(exc))
        raise


if __name__ == "__main__":
    main()
