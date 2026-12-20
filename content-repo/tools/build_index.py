#!/usr/bin/env python3
"""index.json: список файлов контента с SHA-256 — лаунчер скачивает только изменившееся."""
import hashlib, json, os, glob
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
files = ["telegram.json", "servers.json", "panorama_map.json", "versions.json"] + sorted(os.path.relpath(p, ROOT).replace(os.sep, "/") for p in glob.glob(f"{ROOT}/panoramas/*.pano.json"))
idx = {"schema": 1, "files": {f: hashlib.sha256(open(f"{ROOT}/{f}", "rb").read()).hexdigest() for f in files if os.path.exists(f"{ROOT}/{f}")}}
json.dump(idx, open(f"{ROOT}/index.json", "w"), indent=1)
print(f"index.json: {len(idx['files'])} файлов")
