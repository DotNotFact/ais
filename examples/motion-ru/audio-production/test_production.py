import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from produce import preflight,device,reuse_voice
from fetch_weights import ranges,BLOCK
from voice_worker import HERE,slot_budget
from ace_worker import graph,SECONDS
from split_ace import unpack,PARTS
from beat_report import pulses
from phrase_cut import separate
import numpy as np

class Production(unittest.TestCase):
    def test_adjacent_edits_do_not_return_to_unrelated_original(self):
        import wave,hashlib
        from arrange_song import arrange
        with tempfile.TemporaryDirectory() as root:
            src=Path(root)/"take.wav"
            out=Path(root)/"edited.wav"
            with wave.open(str(src),"wb") as w:
                w.setparams((2,2,48000,0,"NONE",""))
                pcm=np.repeat([100,100,900,900,900,900],24000*2).astype("<i2")
                w.writeframes(pcm.tobytes())
            edit=dict(sourceSha256=hashlib.sha256(src.read_bytes()).hexdigest(),
                      bpm=120,crossfadeMs=64,beats=[[0,1,2],[1,2,5]])
            arrange(src,out,edit)
            with wave.open(str(out)) as w:
                w.setpos(21000)
                self.assertTrue(np.all(np.frombuffer(w.readframes(6000),dtype="<i2")==900))

    def test_tempo_resolution_requires_repeated_support(self):
        from beat_report import resolve_tempo
        bins=np.zeros((2401,300))
        bass=dict(bpm=120,hitFrames=list(range(0,721,15)))
        bins[::50,10]=5
        self.assertEqual(resolve_tempo(bins,bass,150)["bpm"],120)
        bins[1600:]=0
        self.assertEqual(resolve_tempo(bins,bass,150)["method"],"conflict")
        bins[1600::40,10]=5
        self.assertIsNone(resolve_tempo(bins,bass,150)["bpm"])
        self.assertIsNone(resolve_tempo(bins,None,150)["bpm"])
        self.assertEqual(resolve_tempo(bins,bass,120)["method"],"agreement")

    def test_arranged_song_only_with_exact_digest(self):
        from produce import reuse_song
        import hashlib,wave
        with tempfile.TemporaryDirectory() as root:
            src=Path(root)/"film-1"/"audio"
            out=Path(root)/"film-2"/"audio"
            src.mkdir(parents=True)
            out.mkdir(parents=True)
            (src/"ace.jsonl").write_text('{}\n')
            with wave.open(str(src/"song.wav"),"wb") as w:
                w.setparams((2,2,48000,0,"NONE",""))
                w.writeframes(np.arange(96000,dtype="<i2").tobytes())
            raw=(src/"song.wav").read_bytes()
            with patch.dict("os.environ",AIS_REUSE_SONG_JOB="film-1",AIS_CHORUS_EDIT="0",AIS_SONG_SHA256="bad"):
                with self.assertRaisesRegex(ValueError,"digest"):
                    reuse_song(out)
                self.assertFalse((out/"song.wav").exists())
                with patch.dict("os.environ",AIS_SONG_SHA256=hashlib.sha256(raw).hexdigest()):
                    self.assertTrue(reuse_song(out))
                    self.assertEqual(raw,(out/"song.wav").read_bytes())

    def test_seedless_single_row_cannot_certify_a_session(self):
        from voice_proof import proof
        with tempfile.TemporaryDirectory() as root:
            p=Path(root)
            (p/"voice.json").write_text(json.dumps(dict(continuous=True,takes=[{}])))
            with self.assertRaisesRegex(ValueError,"Invalid voice provenance"):
                proof(p)

    def test_arrangement_is_take_bound_and_preserves_length(self):
        from arrange_song import arrange
        import wave,hashlib
        with tempfile.TemporaryDirectory() as root:
            src,out=Path(root)/"in.wav",Path(root)/"out.wav"
            samples=np.repeat(np.arange(4,dtype="<i2"),48000)
            with wave.open(str(src),"wb") as w:
                w.setparams((2,2,48000,0,"NONE","not compressed"))
                w.writeframes(samples.tobytes())
            edit=dict(sourceSha256="",bpm=120,crossfadeMs=24,beats=[[0,1,2]])
            with self.assertRaisesRegex(ValueError,"another take"):
                arrange(src,out,edit)
            self.assertFalse(out.exists())
            edit["sourceSha256"]=hashlib.sha256(src.read_bytes()).hexdigest()
            arrange(src,out,edit)
            with wave.open(str(out)) as w:
                self.assertEqual(w.getnframes(),96000)
                self.assertEqual(np.frombuffer(w.readframes(5000),dtype="<i2")[-1],2)
            with self.assertRaises(FileExistsError):
                arrange(src,out,edit)

    def test_offbeat_uses_recorded_onset_not_midpoint(self):
        from beat_report import offbeats
        signal=np.full(1600*50,.01)
        signal[1600*10:1600*11]=.08
        signal[1600*18:1600*19]=.9  # next kick, outside the central half
        self.assertEqual(offbeats(signal,48000,[4,20,36]),[10,None])
        self.assertEqual(offbeats(signal*.0001,48000,[4,20]),[None])
        self.assertEqual(offbeats(np.zeros_like(signal),48000,[4,20]),[None])

    def test_bass_grid_needs_regular_hits(self):
        from beat_report import bass_grid
        bins=np.zeros((2000,6))
        self.assertIsNone(bass_grid(bins))
        bins[np.rint(np.arange(20)*60*100/108).astype(int),3]=1
        self.assertAlmostEqual(bass_grid(bins)["bpm"],108,delta=.1)
        bins[::32,3]=2
        self.assertIsNone(bass_grid(bins))

    def test_voice_reuse_requires_exact_script_and_audio(self):
        import hashlib
        with tempfile.TemporaryDirectory() as root:
            src=Path(root)/"film-1"/"audio"
            out=Path(root)/"film-2"/"audio"
            src.mkdir(parents=True)
            out.mkdir(parents=True)
            script=(HERE/"narration-sung-cut.json").read_bytes()
            meta=dict(model="Qwen3-TTS-12Hz-1.7B-VoiceDesign",continuous=True,segmentation="pause-rank-v2",
                      takes=[dict(frame=x["start"],seed=19) for x in json.loads(script)])
            (src/"takes").mkdir()
            (src/"takes"/"session-19.wav").write_bytes(b"session")
            (src/"voice.wav").write_bytes(b"fixture")
            with patch.dict("os.environ",AIS_REUSE_VOICE_JOB="film-1",
                            AIS_VOICE_SHA256=hashlib.sha256(b"fixture").hexdigest()):
                for stale in (None,hashlib.sha256(script+b" ").hexdigest()):
                    meta["scriptSha256"]=stale
                    (src/"voice.json").write_text(json.dumps(meta))
                    with self.assertRaisesRegex(ValueError,"script digest"):
                        reuse_voice(out)
                    self.assertFalse((out/"voice.wav").exists())
                meta["scriptSha256"]=hashlib.sha256(script).hexdigest()
                (src/"voice.json").write_text(json.dumps(meta))
                self.assertTrue(reuse_voice(out))
                self.assertEqual((out/"takes"/"session-19.wav").read_bytes(),b"session")
                self.assertEqual((out/"voice.wav").read_bytes(),b"fixture")

    def test_phrase_cut_only_at_pauses(self):
        x=np.r_[np.ones(1000),np.zeros(300),-np.ones(800)]
        cuts=separate(x,1000,[(1.1,1),(.9,.8)])
        self.assertEqual(len(cuts),2)
        self.assertTrue(np.all(cuts[0]>=0) and np.all(cuts[1]<=0))
        self.assertIsNone(separate(np.ones(2000),1000,[(1.1,1),(1.1,1)]))

    def test_acronym_keeps_last_syllable_even_if_shorter_cut_fits_better(self):
        name=np.r_[np.ones(260),np.zeros(430),np.ones(270),np.zeros(140),np.ones(330)]
        x=np.r_[name,np.zeros(580),-np.ones(1030)]
        a,b=separate(x,1000,[(1.37,.69),(2.1,1.5)])
        self.assertEqual(np.count_nonzero(a),860)
        self.assertTrue(np.all(b<=0))
        self.assertIsNone(separate(x,1000,[(1,.69),(2.1,1.5)]))
        self.assertIsNone(separate(np.r_[name,np.zeros(440),-np.ones(1030)],1000,[(1.37,.69),(2.1,1.5)]))
    def test_detects_tempo_instead_of_copying_the_prompt(self):
        x=np.zeros(48000*12)
        for t in np.arange(.15,11.9,.5):
            x[int(t*48000):int(t*48000)+200]=np.hanning(200)
        result=pulses(x,expected=108)
        self.assertAlmostEqual(result["candidateBpm"],120,delta=.2)
        self.assertGreater(result["coherence"],result["expectedCoherence"])
        self.assertEqual(result["status"],"NEEDS_LISTENING")
    def test_split_without_cast_or_tensor_loss(self):
        with tempfile.TemporaryDirectory() as work:
            path=Path(work)
            header={prefix+"example":{"dtype":"U8","shape":[1],"data_offsets":[n,n+1]}
                    for n,prefix in enumerate(PARTS)}
            data=json.dumps(header).encode()
            source=path/"original.safetensors"
            source.write_bytes(len(data).to_bytes(8,"little")+data+bytes(range(4)))
            unpack(source,path/"split")
            for n,filename in enumerate(PARTS.values()):
                blob=(path/"split"/filename).read_bytes()
                length=int.from_bytes(blob[:8],"little")
                self.assertEqual(json.loads(blob[8:8+length])["example"]["data_offsets"],[0,1])
                self.assertEqual(blob[8+length:],bytes([n]))
            nodes=graph(9,True)
            self.assertEqual(nodes["2"]["inputs"]["clip"],["9",0])
            self.assertEqual(nodes["7"]["inputs"]["vae"],["10",0])
    def test_repeated_brand_fits_shortest_slot(self):
        lines=json.loads((HERE/"narration-sung-cut.json").read_text("utf8"))
        self.assertEqual(slot_budget(lines,"Аис."),41/30)
        self.assertEqual([x["start"] for x in lines if x["text"]=="Аис."],[323,927])
        self.assertGreaterEqual(lines[0]["start"],167)

    def test_synthesis_covers_codec_rounding(self):
        nodes=graph(1)
        seconds=nodes["5"]["inputs"]["seconds"]
        self.assertGreater(seconds,SECONDS)
        self.assertEqual(seconds,nodes["2"]["inputs"]["duration"])
        self.assertTrue((seconds*25).is_integer())

    def test_partial_is_not_a_model(self):
        with tempfile.TemporaryDirectory() as work:
            folder=Path(work)/"data/ais-audio/voice"
            folder.mkdir(parents=True)
            (folder/"model.safetensors.part").write_bytes(b"partial")
            with self.assertRaisesRegex(ValueError,"incomplete weights"):
                preflight(Path(work))

    def test_exact_byte_ranges(self):
        chunks=ranges(891003939,10025478736)
        self.assertEqual(chunks[0][0],891003939)
        self.assertEqual(chunks[-1][1],10025478735)
        self.assertTrue(all(b+1==c for (a,b),(c,d) in zip(chunks,chunks[1:])))
        self.assertTrue(all(b-a<BLOCK for a,b in chunks))

    def test_insufficient_gpu_no_fallback(self):
        with patch.dict("os.environ",{"AIS_AUDIO_CPU":"0"}), patch("subprocess.check_output",return_value="811"):
            with self.assertRaisesRegex(RuntimeError,"GPU memory"):
                device()

    def test_cpu_is_explicit(self):
        with patch.dict("os.environ",{"AIS_AUDIO_CPU":"1"}):
            self.assertEqual(device(),"cpu")

    def test_dialogue_and_singing_separate(self):
        dialogue=json.loads((HERE/"narration-sung-cut.json").read_text("utf8"))
        vocal=json.loads((HERE/"syllables.json").read_text("utf8"))
        for note in vocal:
            for row in dialogue:
                self.assertTrue(row["end"]<=round(note["start"]*30) or row["start"]>=round(note["end"]*30))
