#!/usr/bin/env python3
"""What is new for data/models-catalog-v1.json (nu9ve-speech-v1 §2.4). It reads public pages and changes nothing.

    python3 -I scripts/models-news.py [--days 30]

It says:
  * whether what the catalog pins is still there, with the same size and hash;
  * whether its runners and its models have a newer version;
  * whether its cloud models are still served;
  * the speech models people look at now and the language models that came out lately, which the catalog does not know.

A new one is a candidate, not a model: it enters `models` once somebody has seen it work. Exit code: 1 if something
the catalog pins is gone or is not the same, 2 without network.
"""

import argparse
import json
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

CATALOG = Path(__file__).resolve().parent.parent / "data" / "models-catalog-v1.json"
HUGGING = re.compile(r"https://huggingface\.co/([^/]+/[^/]+)/resolve/([0-9a-f]{40})/(.+)")
GITHUB = re.compile(r"https://github\.com/([^/]+/[^/]+)/releases/download/([^/]+)/(.+)")


def get(url: str):
    """The JSON there, or None if there is no such thing."""
    request = urllib.request.Request(url, headers={"User-Agent": "models-news", "Accept": "application/json"})
    try:
        with urllib.request.urlopen(request, timeout=30) as answer:
            return json.load(answer)
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return None
        raise


def pinned(name: str, file: dict) -> tuple[list[str], list[str]]:
    """Problems and news of one file."""
    if found := HUGGING.fullmatch(file["url"]):
        repo, revision, path = found.groups()
        tree = get(f"https://huggingface.co/api/models/{repo}/tree/{revision}")
        there = next((f for f in tree or [] if f["path"] == path), None)
        same = there and there["size"] == file["bytes"] and there.get("lfs", {}).get("oid") == file["sha256"]
        head = (get(f"https://huggingface.co/api/models/{repo}") or {}).get("sha")
        news = [f"{name}: {repo} has changed since the pinned revision"] if head and head != revision else []
        return ([] if same else [f"{name}: {path} is gone or is not the same"]), news
    if found := GITHUB.fullmatch(file["url"]):
        repo, tag, asset = found.groups()
        release = get(f"https://api.github.com/repos/{repo}/releases/tags/{tag}")
        there = next((a for a in (release or {}).get("assets", []) if a["name"] == asset), None)
        # GitHub gives no digest of what was uploaded before mid 2025.
        same = there and there["size"] == file["bytes"] and there.get("digest") in (None, f"sha256:{file['sha256']}")
        latest = (get(f"https://api.github.com/repos/{repo}/releases/latest") or {}).get("tag_name")
        news = [f"{name}: {repo} is at {latest}; the catalog pins {tag}"] if latest and latest != tag else []
        return ([] if same else [f"{name}: {asset} is gone or is not the same"]), news
    return [], [f"{name}: nobody checks {file['url']}"]


def speech(known: str) -> list[str]:
    query = {"pipeline_tag": "automatic-speech-recognition", "sort": "trendingScore", "limit": "25"}
    rows = []
    for m in get("https://huggingface.co/api/models?" + urllib.parse.urlencode(query)) or []:
        if m["id"].lower() in known:
            continue
        license = next((t[8:] for t in m["tags"] if t.startswith("license:")), "no license")
        rows.append(f"{m['id']} ({m['createdAt'][:10]}, {license})")
    return rows


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--days", type=int, default=30, help="how far back a language model is new")
    days = parser.parse_args().days
    text = CATALOG.read_text("utf-8")
    catalog = json.loads(text)
    files = [(m["id"], f) for m in catalog["models"] for f in m.get("files", [])]
    files += [(r["id"], b) for r in catalog["runners"] for b in r["builds"]]
    try:
        with ThreadPoolExecutor(6) as pool:
            served = pool.submit(get, "https://openrouter.ai/api/v1/models")
            heard = pool.submit(speech, text.lower())
            checked = list(pool.map(lambda each: pinned(*each), files))
            served, heard = (served.result() or {}).get("data", []), heard.result()
    except (OSError, ValueError) as error:
        print(f"models-news: {error}", file=sys.stderr)
        return 2
    problems = [p for each in checked for p in each[0]]
    news = sorted({n for each in checked for n in each[1]})
    cloud = {m["id"] for m in catalog["models"] if m["runs"] == "cloud" and m["provider"] == "openrouter"}
    problems += [f"{slug}: OpenRouter no longer serves it" for slug in sorted(cloud - {m["id"] for m in served})]
    since = time.time() - days * 86400
    # Free, routed and alias names cannot be reproduced: the agent refuses them too.
    fresh = sorted(
        (m for m in served if m["created"] >= since and m["id"] not in cloud
         and not re.search(r"^openrouter/|^~|:|latest", m["id"])),
        key=lambda m: -m["created"],
    )
    for title, rows in (
        ("Broken", problems),
        ("Newer", news),
        ("Speech models the catalog does not know", heard),
        (f"Language models of the last {days} days",
         [f"{m['id']} ({time.strftime('%Y-%m-%d', time.gmtime(m['created']))})" for m in fresh]),
    ):
        print(f"{title}: {len(rows)}")
        for row in rows:
            print(f"  {row}")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
