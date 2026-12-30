"""Read-only search. Network queries contain standard task tags only, never the brief."""
import argparse
import datetime as dt
import json
import re
import sys
import tempfile
import hashlib
import io
import zipfile
from urllib.parse import urlencode, urlsplit
from urllib.request import build_opener, HTTPRedirectHandler
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CONFIG = json.loads(Path(__file__).with_name("discovery.json").read_bytes())
GOALS = CONFIG["goals"]
CACHE = ROOT / "cache" / "discovery"
REPO = re.compile(r"[a-zA-Z0-9][a-zA-Z0-9_.-]*/[a-zA-Z0-9][a-zA-Z0-9_.-]*")


def intent(query):
    q = query.casefold().replace("ё", "е")
    if any(w in q for w in ("репетитор", "английск", "tutor", "english")):
        return CONFIG["tutor"]
    return [g for g, v in GOALS.items() if any(t in q for t in v["terms"])]


def inside(root, *parts):
    root = root.resolve()
    target = root.joinpath(*parts).resolve()
    if not target.is_relative_to(root):
        raise ValueError("outside storage")
    return target


def inventory(path, models):
    if path.stat().st_size > 16_000_000:
        raise ValueError("oversized template")
    obj = json.loads(path.read_bytes())
    found = {}
    leads = {}
    for graph in [obj, *obj.get("definitions", {}).get("subgraphs", [])]:
        for node in graph["nodes"]:
            for m in (node.get("properties") or {}).get("models", []):
                folder, name = m["directory"], m["name"]
                if not all(re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_.+-]*", s) for s in (folder, name)):
                    raise ValueError("invalid component")
                file = inside(models, folder, name)
                key = folder + "/" + name
                found[key] = file.is_file() and file.stat().st_size > 0
                # Only expose reviewable coordinates, never execute a URL from a graph.
                src = urlsplit(m.get("url") or "")
                parts = src.path.lstrip("/").split("/")
                if (src.scheme == "https" and src.netloc == "huggingface.co"
                        and len(parts) >= 5 and parts[2] == "resolve" and parts[-1] == name
                        and REPO.fullmatch("/".join(parts[:2]))
                        and all(re.fullmatch(r"[\w-][\w.+-]*", s) for s in parts[3:])):
                    leads[key] = dict(repo="/".join(parts[:2]), ref=parts[3],
                                      filename="/".join(parts[4:]))
    return {"declared": len(found), "present_by_name": sum(found.values()),
            "missing": sorted(k for k, v in found.items() if not v),
            "review_sources": {k:v for k,v in leads.items() if not found[k]}}


def local(goals, templates, models, term=""):
    result = []
    for goal, workflow, repo, use in CONFIG["picks"]:
        if goal not in goals or term not in f"{workflow} {repo} {use}".casefold():
            continue
        row = dict(goal=goal, workflow=workflow, repo=repo, use=use)
        if workflow and templates:
            path = inside(templates, workflow + ".json")
            if not path.is_file():
                row["template"] = "missing"
            elif models:
                try:
                    row["files"] = inventory(path, models)
                except (KeyError, AttributeError, OSError, TypeError, ValueError, RecursionError):
                    row["template"] = "invalid"
            else:
                row["template"] = "found"
        result.append(row)
    other = []
    if templates:
        known = {x[1] for x in CONFIG["picks"]}
        prefixes = tuple(p for g in goals for p in GOALS[g]["prefixes"])
        other = sorted(f.stem for f in templates.glob("*.json")
                       if f.stem not in known and f.stem.startswith(prefixes)
                       and term in f.stem.casefold())
    return result, other


class DirectOnly(HTTPRedirectHandler):
    def redirect_request(self, *args):
        return None


def read_public(url, limit=2_000_000):
    with build_opener(DirectOnly).open(url, timeout=7) as response:
        raw = response.read(limit + 1)
    if len(raw) > limit:
        raise ValueError("metadata too large")
    return raw


def online(tag):
    params = urlencode(dict(pipeline_tag=tag, sort="lastModified", direction=-1, limit=20,
                            full="true"))
    return json.loads(read_public("https://huggingface.co/api/models?" + params))


def workflow_names(read=read_public):
    # Inspect the published distribution's table of contents. Never import or unpack it.
    release = json.loads(read("https://pypi.org/pypi/comfyui-workflow-templates-json/json"))
    wheel = next(w for w in release["urls"] if w["filename"].endswith("-none-any.whl"))
    location = urlsplit(wheel["url"])
    if location.scheme != "https" or location.netloc != "files.pythonhosted.org":
        raise ValueError("unexpected distribution origin")
    size = int(wheel["size"])
    if not 0 < size <= 32_000_000:
        raise ValueError("distribution too large")
    data = read(wheel["url"], size)
    if len(data) != size or hashlib.sha256(data).hexdigest() != wheel["digests"]["sha256"]:
        raise ValueError("distribution mismatch")
    with zipfile.ZipFile(io.BytesIO(data)) as package:
        names = [Path(p).stem for p in package.namelist()
                 if re.fullmatch(r"comfyui_workflow_templates_json/templates/[\w.-]+\.json", p)]
    return [dict(workflow=n, version=release["info"]["version"]) for n in sorted(set(names))]


def _strings(items):
    return isinstance(items, list) and all(isinstance(s, str) for s in items)


def _cached(path, tag):
    try:
        data = json.loads(path.read_bytes())
        stamp = dt.datetime.fromisoformat(data["fetched"])
        rows = data["candidates"]
        if (stamp.tzinfo is None or data["tag"] != tag or not isinstance(rows, list) or not rows):
            raise ValueError("invalid snapshot")
        if tag == "workflows":
            if not all(re.fullmatch(r"[\w.-]+", item["workflow"]) for item in rows):
                raise ValueError("invalid workflow name")
        else:
            previous = data.get("previous", [])
            for item in rows + previous:
                if (not REPO.fullmatch(item["repo"]) or ".." in item["repo"]
                        or not _strings(item.get("tags", []))
                        or not _strings(item.get("licenses", []))
                        or (item.get("revision") is not None
                            and not re.fullmatch("[a-f0-9]{40}", item["revision"]))):
                    raise ValueError("invalid candidate")
            for item in previous:
                if not item["revision"] or dt.datetime.fromisoformat(item["seen"]).tzinfo is None:
                    raise ValueError("invalid history")
        return data
    except (OSError, ValueError, TypeError, KeyError, RecursionError):
        return None


def _model_rows(tag, items):
    rows = []
    for item in items:
        if (not REPO.fullmatch(item["id"]) or ".." in item["id"]
                or item.get("pipeline_tag") != tag):
            continue
        tags = item.get("tags", [])
        sha = item.get("sha")
        if not _strings(tags) or (sha is not None and not re.fullmatch("[a-f0-9]{40}", sha)):
            raise ValueError("invalid metadata")
        rows.append(dict(repo=item["id"], revision=sha, gated=item.get("gated"),
                         modified=item.get("lastModified"), tags=tags,
                         licenses=[t[8:] for t in tags if t.startswith("license:")]))
    return rows


def _history(rows, old):
    """Keep the last distinct pinned revision per repository still in this result."""
    if not old:
        return []
    fresh = {row["repo"]: row["revision"] for row in rows}
    previous = {}
    for item in old["candidates"] + old.get("previous", []):
        repo = item["repo"]
        if (repo in fresh and item.get("revision") and item["revision"] != fresh[repo]
                and repo not in previous):
            previous[repo] = dict(item, seen=item.get("seen", old["fetched"]))
    return list(previous.values())


def matches(row, term="", language="", style="", license_id=""):
    """Match exact declared tags, never infer rights from a name or popularity."""
    tags = {tag.casefold() for tag in row.get("tags", [])}
    licenses = {label.casefold() for label in row.get("licenses", [])}
    lang, kind = language.casefold(), style.casefold()
    return (term.casefold() in row["repo"].casefold()
            and (not lang or lang in tags or f"language:{lang}" in tags)
            and (not kind or kind in tags or f"style:{kind}" in tags)
            and (not license_id or license_id.casefold() in licenses))


def snapshot(tag, refresh=False, fetch=online, cache=CACHE, workflows=workflow_names):
    if tag != "workflows" and not any(tag in g["tags"] for g in GOALS.values()):
        raise ValueError("unknown tag")
    path = cache / (tag + ".json")
    old = _cached(path, tag)
    error = None
    if refresh:
        try:
            rows = workflows() if tag == "workflows" else _model_rows(tag, fetch(tag))
            if not rows:
                raise ValueError("empty response")
            data = dict(tag=tag, fetched=dt.datetime.now(dt.timezone.utc).isoformat(), candidates=rows)
            if tag != "workflows":
                data["previous"] = _history(rows, old)
            cache.mkdir(parents=True, exist_ok=True)
            with tempfile.NamedTemporaryFile(dir=cache, delete=False, mode="w", encoding="utf8") as f:
                json.dump(data, f)
            Path(f.name).replace(path)
            return dict(data, source="live")
        except Exception as exc:
            error = type(exc).__name__
    if old:
        return dict(old, source="cache", refresh_error=error)
    return dict(tag=tag, source="unavailable", candidates=[], refresh_error=error)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("query")
    parser.add_argument("--templates", type=Path)
    parser.add_argument("--models", type=Path)
    parser.add_argument("--match", default="")
    parser.add_argument("--language", default="", help="Exact language tag, e.g. ru")
    parser.add_argument("--style", default="", help="Exact style tag")
    parser.add_argument("--license", default="", help="Exact declared license id")
    parser.add_argument("--refresh", action="store_true", help="Update public Hugging Face metadata only")
    parser.add_argument("--refresh-workflows", action="store_true", help="Inspect PyPI template wheel names")
    args = parser.parse_args()
    goals = intent(args.query)
    if not goals:
        parser.error("Уточните направление: фото, видео, 3D, SVG, голос, моушен или репетитор")
    if args.models and not args.templates or any(p and not p.is_dir() for p in (args.models, args.templates)):
        parser.error("Проверьте папки. Для --models укажите --templates.")
    term = args.match.casefold()
    filters = dict(language=args.language, style=args.style, license_id=args.license)
    filtered = any(filters.values())
    if filtered and args.refresh_workflows:
        parser.error("Фильтры метаданных доступны только для моделей.")
    picks, other = ([], []) if filtered else local(goals, args.templates, args.models, term)
    sources = []
    refresh = args.refresh
    for goal in goals:
        for tag in GOALS[goal]["tags"]:
            block = snapshot(tag, refresh)
            if block.get("refresh_error"):
                refresh = False
            for key in ("candidates", "previous"):
                block[key] = [c for c in block.get(key, []) if matches(c, term, **filters)]
            sources.append(block)
    published = (dict(source="not_applicable", candidates=[]) if filtered
                 else snapshot("workflows", args.refresh_workflows))
    prefixes = tuple(p for g in goals for p in GOALS[g]["prefixes"])
    published["candidates"] = [c for c in published["candidates"]
                               if c["workflow"].startswith(prefixes) and term in c["workflow"].casefold()
                               and re.fullmatch(r"[\w.-]+",c["workflow"])
                               and (not args.templates or not (args.templates / (c["workflow"]+".json")).is_file())]
    report = dict(status="REVIEW_ONLY", goals=goals, filters=filters, shortlist=picks,
                  other_template_names=other, recent=sources, published_templates=published)
    sys.stdout.buffer.write((json.dumps(report, ensure_ascii=False, indent=2)+"\n").encode())
    failed = args.refresh and any(s["source"] != "live" for s in sources)
    return 2 if failed or (args.refresh_workflows and published["source"] != "live") else 0


if __name__ == "__main__":
    sys.exit(main())
