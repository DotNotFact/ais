"""Read-only checks for AIS SVG and motion candidates. Never renders or launches a tool."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import sys
from xml.parsers import expat

ROOT = Path(__file__).resolve().parents[1]
CATALOG = ROOT / "crates/studio-market/data/catalog.json"
LOCK = ROOT / "examples/motion-ru/package-lock.json"
SVG = "ais.svg.editable"
MOTION = "ais.motion.local"
NS = "http://www.w3.org/2000/svg "
NUMBER = r"[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?"
SEPARATOR = r"(?:\s*,\s*|\s+)"
GEOMETRY = {
    "svg": {"viewBox", "width", "height"},
    "g": set(), "text": {"x", "y", "font-size"},
    "rect": {"x", "y", "width", "height", "rx", "ry"},
    "circle": {"cx", "cy", "r"}, "ellipse": {"cx", "cy", "rx", "ry"},
    "line": {"x1", "x2", "y1", "y2"}, "polygon": {"points"}, "polyline": {"points"},
}
PAINT = {"id", "fill", "stroke", "stroke-width", "opacity"}
POSITIVE = {"width", "height", "r", "rx", "ry", "font-size"}
REQUIRED = {"rect": {"width", "height"}, "circle": {"r"}, "ellipse": {"rx", "ry"}}


def candidate(kit_id):
    catalog = json.loads(CATALOG.read_bytes())
    return next(kit for kit in catalog["kits"] if kit["id"] == kit_id)


def numbers(value):
    tokens = re.split(SEPARATOR, value.strip())
    if not all(re.fullmatch(NUMBER, token) and math.isfinite(float(token)) for token in tokens):
        raise ValueError("Ожидались конечные числа в координатах SVG")
    return [float(token) for token in tokens]


def attribute(key, value):
    if key == "id":
        return re.fullmatch(r"[a-zA-Z_][\w.-]*", value)
    if key in ("fill", "stroke"):
        return re.fullmatch(r"(?:#[0-9a-fA-F]{3}|#[0-9a-fA-F]{6}|[a-zA-Z]+)", value)
    if key == "viewBox":
        box = numbers(value)
        return len(box) == 4 and box[2] > 0 and box[3] > 0
    if key == "points":
        return len(numbers(value)) % 2 == 0
    values = numbers(value)
    return len(values) == 1 and (key not in POSITIVE or values[0] > 0)


def inspect_svg(data):
    """Streaming XML allowlist for a deliberately narrow, editable primitive profile."""
    parser = expat.ParserCreate(namespace_separator=" ")
    stack, ids, groups = [], set(), []
    shapes = 0

    def reject(*_):
        raise ValueError("Внешние ресурсы, DTD, сущности и инструкции запрещены")

    def start(name, attrs):
        nonlocal shapes
        tag = name.removeprefix(NS)
        if name != NS + tag or tag not in GEOMETRY:
            raise ValueError(f"Недопустимый элемент SVG: {name}")
        if (tag == "svg") != (not stack) or (stack and stack[-1] not in ("svg", "g")):
            raise ValueError("Проверьте корень SVG и вложенность групп")
        for key, value in attrs.items():
            if key not in GEOMETRY[tag] | PAINT or not attribute(key, value):
                raise ValueError(f"Недопустимый атрибут {tag}.{key}")
        if "id" in attrs:
            if attrs["id"] in ids:
                raise ValueError("Повтор id в SVG")
            ids.add(attrs["id"])
        if tag == "svg":
            if "viewBox" not in attrs:
                raise ValueError("Укажите viewBox")
        elif tag == "g":
            if "id" not in attrs:
                raise ValueError("Нужен уникальный id группы")
            groups.append(attrs["id"])
        elif "g" not in stack:
            raise ValueError("Поместите графику в именованную группу")
        elif tag != "text":
            if not REQUIRED.get(tag, set()) <= attrs.keys():
                raise ValueError(f"Не задан размер {tag}")
            if tag in ("polygon", "polyline"):
                coords = numbers(attrs.get("points", ""))
                if len(set(zip(coords[::2], coords[1::2]))) < (3 if tag == "polygon" else 2):
                    raise ValueError("Недостаточно точек")
            if tag == "line" and all(float(attrs.get(a, 0)) == float(attrs.get(b, 0))
                                      for a, b in [("x1", "x2"), ("y1", "y2")]):
                raise ValueError("Нулевая длина линии")
            shapes += 1
        stack.append(tag)

    def text(value):
        if value.strip() and (not stack or stack[-1] != "text"):
            raise ValueError("Текст разрешён только в элементе text")

    parser.StartElementHandler = start
    parser.EndElementHandler = lambda _: stack.pop()
    parser.CharacterDataHandler = text
    parser.StartDoctypeDeclHandler = reject
    parser.ExternalEntityRefHandler = reject
    parser.ProcessingInstructionHandler = reject
    parser.Parse(data, True)
    if not groups or not shapes:
        raise ValueError("Нужна именованная группа с векторной геометрией")
    return {"groups": groups, "shapes": shapes}


def runtime_files():
    kit = candidate(MOTION)
    return kit["components"] + kit["local_fonts"]


def inspect_motion(files, pins):
    """Compare local bytes with a trusted version-to-digest manifest. No tool execution."""
    components = {c["id"]: c for c in runtime_files()}
    if not isinstance(pins, dict) or set(files) != components.keys() or set(pins) != components.keys():
        raise ValueError("Требуются файлы и подтверждённые версии для " + ", ".join(components))
    renderer = json.loads(LOCK.read_bytes())["packages"]["node_modules/@remotion/renderer"]["version"]
    verified = {}
    for key, component in components.items():
        pin = pins[key]
        if (not isinstance(pin, dict) or not isinstance(pin.get("version"), str)
                or not re.fullmatch(r"[0-9]+(?:\.[0-9]+)+(?:[-+][\w.-]+)?", pin["version"])
                or not isinstance(pin.get("sha256"), str)
                or not re.fullmatch("[a-f0-9]{64}", pin["sha256"])):
            raise ValueError(f"{key}: нужны точная версия и SHA-256")
        if component["version"] not in ("unknown", pin["version"]):
            raise ValueError(f"{key}: версия отличается от каталога")
        path = files[key]
        if not path.is_file() or path.stat().st_size == 0:
            raise ValueError(f"{key}: нет файла")
        with path.open("rb") as stream:
            actual = hashlib.file_digest(stream, "sha256").hexdigest()
        if actual != pin["sha256"]:
            raise ValueError(f"{key}: SHA-256 не совпадает с версией {pin['version']}")
        if key == "renderer.remotion":
            package = json.loads(path.read_bytes())
            if (not isinstance(package, dict) or package.get("name") != "@remotion/renderer"
                    or package.get("version") != renderer or renderer != pin["version"]):
                raise ValueError(f"{key}: ожидается @remotion/renderer {renderer}")
        verified[key] = pin["version"]
    return {"versions_by_digest": verified}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="mode", required=True)
    modes.add_parser("svg").add_argument("input", type=Path)
    motion = modes.add_parser("motion")
    motion.add_argument("--pins", type=Path, required=True)
    for component in runtime_files():
        motion.add_argument("--" + component["id"], type=Path, required=True)
    args = parser.parse_args()
    try:
        if args.mode == "svg":
            kit, result = SVG, inspect_svg(args.input.read_bytes())
        else:
            files = {c["id"]: vars(args)[c["id"]] for c in runtime_files()}
            kit, result = MOTION, inspect_motion(files, json.loads(args.pins.read_bytes()))
    except (ValueError, LookupError, TypeError, OSError, expat.ExpatError) as exc:
        parser.error(str(exc))
    report = dict(kit=kit, version=candidate(kit)["version"], status="STATIC_CHECK_ONLY", **result)
    sys.stdout.buffer.write((json.dumps(report, ensure_ascii=False, indent=2) + "\n").encode())


if __name__ == "__main__":
    main()
