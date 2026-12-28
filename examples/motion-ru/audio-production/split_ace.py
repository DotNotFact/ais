"""Stream the verified ACE checkpoint into the standard Comfy split layout."""
import hashlib
import json
from pathlib import Path

PARTS={
    "model.diffusion_model.":"diffusion_models/ais_ace_turbo.safetensors",
    "text_encoders.qwen3_06b.transformer.":"text_encoders/ais_ace_small.safetensors",
    "text_encoders.qwen3_2b.transformer.":"text_encoders/ais_ace_large.safetensors",
    "vae.":"vae/ais_ace_vae.safetensors",
}


def unpack(source, destination):
    destination.mkdir(parents=True,exist_ok=True)
    with source.open("rb") as stream:
        count=int.from_bytes(stream.read(8),"little")
        assert 0<count<100_000_000
        entries=json.loads(stream.read(count))
        for prefix,relative in PARTS.items():
            output=destination/relative
            output.parent.mkdir(parents=True,exist_ok=True)
            selected=[(k[len(prefix):],d) for k,d in entries.items() if k.startswith(prefix)]
            if not selected:
                raise ValueError(prefix)
            header={}
            offset=0
            for key,desc in selected:
                start,end=desc["data_offsets"]
                header[key]=dict(desc,data_offsets=[offset,offset+end-start])
                offset+=end-start
            encoded=json.dumps(header,separators=(",",":")).encode()
            encoded+=b" "*(-len(encoded)%8)
            chunk=output.with_suffix(".partial")
            digest=hashlib.sha256()
            with chunk.open("wb") as target:
                def emit(data):
                    target.write(data)
                    digest.update(data)
                emit(len(encoded).to_bytes(8,"little"))
                emit(encoded)
                for key,desc in selected:
                    start,end=desc["data_offsets"]
                    stream.seek(8+count+start)
                    while start<end:
                        data=stream.read(min(end-start,8*1024*1024))
                        if not data:
                            raise ValueError("Truncated tensor "+key)
                        emit(data)
                        start+=len(data)
            chunk.replace(output)
            print(relative,len(header),digest.hexdigest(),flush=True)
    config={"ais_audio":{"base_path":str(destination.resolve()),"diffusion_models":"diffusion_models",
                         "text_encoders":"text_encoders","vae":"vae"}}
    settings=destination/"paths.yaml"
    settings.write_text(json.dumps(config),encoding="utf8")
    return settings
