"""Build and audit the Windows portable ZIP from trusted local build outputs."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import stat
import sys
import tempfile
from zipfile import BadZipFile, ZIP_DEFLATED, ZipFile

if __package__:
    from . import portable_audit as audit
else:
    import portable_audit as audit


EXECUTABLES = ("ais.exe", "ais-ui.exe")
FILES = {*EXECUTABLES, *audit.LICENSES, "portable.txt"}


def verify_archive(archive, extracted, manifest):
    with ZipFile(archive) as package:
        entries = package.infolist()
        if sorted(info.orig_filename for info in entries) != sorted(FILES):
            raise ValueError("unexpected ZIP inventory")
        for info in entries:
            unix_type = stat.S_IFMT(info.external_attr >> 16)
            if unix_type not in (0, stat.S_IFREG) or info.external_attr & stat.FILE_ATTRIBUTE_DIRECTORY:
                raise ValueError("non-file ZIP entry")
            # Only exact root filenames above reach extraction.
            with package.open(info) as source, (extracted / info.filename).open("xb") as target:
                shutil.copyfileobj(source, target)

    report = {"mode": "release", "errors": [], "links": []}
    audit.release(extracted.absolute(), manifest, report)
    if report["errors"]:
        raise ValueError(json.dumps(report))


def build_package(binaries, output):
    assets = {name: binaries / name for name in EXECUTABLES} | audit.LICENSES
    pins = {name: audit.read_file(path, audit.checked(path))[0] for name, path in assets.items()}
    pins["portable.txt"] = hashlib.sha256(b"").hexdigest()

    with tempfile.TemporaryDirectory(prefix="ais-package-", dir=output.parent) as temporary:
        work = Path(temporary)
        manifest = work / "sha256.json"
        manifest.write_text(json.dumps(pins), encoding="utf-8")

        candidate = work / "portable.zip"
        with ZipFile(candidate, "x", compression=ZIP_DEFLATED) as package:
            for name, path in assets.items():
                package.write(path, name)
            package.writestr("portable.txt", b"")

        extracted = work / "extracted"
        extracted.mkdir()
        verify_archive(candidate, extracted, manifest)
        digest, _ = audit.read_file(candidate, audit.checked(candidate))
        candidate.replace(output)

    return {"sha256": digest, "files": pins}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binaries", type=Path, help="directory of trusted release binaries")
    parser.add_argument("output", type=Path, help="output ZIP in an existing directory")
    args = parser.parse_args()
    try:
        report = build_package(args.binaries, args.output)
    except (OSError, ValueError, BadZipFile) as err:
        print(f"Portable ZIP rejected: {err}", file=sys.stderr)
        return 1
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
