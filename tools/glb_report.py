"""Read bounded GLB headers before opening a heavy asset in Blender. No binary decode."""
import argparse
import json
from pathlib import Path
import struct
import sys


def report(path, budget):
    size=path.stat().st_size
    with path.open("rb") as f:
        magic,version,total,length,kind=struct.unpack("<4sIII4s",f.read(20))
        if (magic,version,total,kind)!=(b"glTF",2,size,b"JSON"):
            raise ValueError("Invalid GLB 2 header")
        if length>min(8*1024**2,size-20) or length%4:
            raise ValueError("Invalid or oversized JSON chunk")
        doc=json.loads(f.read(length).decode("utf8"))
    if doc["asset"]["version"]!="2.0":
        raise ValueError("Expected glTF 2.0")
    accessors=doc["accessors"]
    def count(index):
        if type(index)!=int or not 0<=index<len(accessors):
            raise ValueError("Invalid accessor")
        n=accessors[index]["count"]
        if type(n)!=int or not 0<n<=4294967295:
            raise ValueError("Invalid accessor count")
        return n
    flags=set()
    for item in doc.get("images",[])+doc.get("buffers",[]):
        if "uri" in item and not item["uri"].startswith("data:"):
            flags.add("external_resources")
    faces=vertices=parts=uv=colors=guides=0
    for mesh in doc["meshes"]:
        for primitive in mesh["primitives"]:
            attributes=primitive["attributes"]
            v=count(attributes["POSITION"])
            n=count(primitive["indices"]) if "indices" in primitive else v
            mode=primitive.get("mode",4)
            if mode in (0,1,2,3):
                guides+=1
                continue
            if mode==4 and n%3==0:
                faces+=n//3
            elif mode in (5,6) and n>=3:
                faces+=n-2
            else:
                raise ValueError("Expected triangle geometry")
            vertices+=v
            parts+=1
            uv+=int("TEXCOORD_0" in attributes)
            colors+=int("COLOR_0" in attributes)
    if not faces:
        raise ValueError("No triangles")
    if faces>budget:
        flags.add("over_budget")
    if uv<parts:
        flags.add("missing_uv0")
    if not doc.get("images") and not colors:
        flags.add("no_images_or_vertex_colors")
    return dict(file=path.name,bytes=size,triangles=faces,positions=vertices,primitives=parts,
                guides=guides,animations=len(doc.get("animations",[])),
                uv0=uv,images=len(doc.get("images",[])),flags=sorted(flags))


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("files",type=Path,nargs="+")
    p.add_argument("--max-triangles",type=int,required=True)
    p.add_argument("--strict",action="store_true",help="Fail on any flag, including absent UV0")
    a=p.parse_args()
    if a.max_triangles<1:
        p.error("Expected positive triangle budget")
    code=0
    for file in a.files:
        try:
            row=report(file,a.max_triangles)
            if a.strict and row["flags"]:
                code=2
        except (ValueError,TypeError,KeyError,AttributeError,OSError,struct.error,RecursionError) as e:
            row=dict(file=file.name,error=str(e))
            code=2
        print(json.dumps(row,ensure_ascii=False))
    sys.exit(code)
