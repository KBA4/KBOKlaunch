#!/usr/bin/env python3
"""Берёт список версий Mojang и сопоставляет каждой панораму по panorama_map.json -> versions.json.
Новые версии появляются в лаунчере сами. Тест без сети: --manifest файл.json"""
import json, sys, os, urllib.request
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
URL = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"
def vt(v):
    p = []
    for x in v.split("."):
        n = "".join(c for c in x if c.isdigit())
        p.append(int(n) if n else 0)
    return tuple((p + [0, 0, 0])[:3])
def pick(rules, ver):
    best = None
    for r in rules:
        if vt(r["min"]) <= ver and (best is None or vt(r["min"]) >= vt(best["min"])): best = r
    return best["panorama"] if best else rules[0]["panorama"]
args = sys.argv[1:]
if "--manifest" in args: man = json.load(open(args[args.index("--manifest") + 1]))
else: man = json.load(urllib.request.urlopen(URL, timeout=30))
rules = json.load(open(f"{ROOT}/panorama_map.json"))["rules"]
vers = sorted(man["versions"], key=lambda v: v["releaseTime"])
releases = [v for v in vers if v["type"] == "release"]
out = []
for v in vers:
    if v["type"] == "release": ver = vt(v["id"])
    elif v["type"] == "snapshot":
        nxt = next((r for r in releases if r["releaseTime"] >= v["releaseTime"]), releases[-1])
        ver = vt(nxt["id"])
    else: ver = (0, 0, 0)
    out.append({"id": v["id"], "type": v["type"], "panorama": pick(rules, ver)})
out.reverse()
json.dump({"schema": 1, "latest": man.get("latest", {}), "versions": out}, open(f"{ROOT}/versions.json", "w"), ensure_ascii=False, indent=1)
print(f"versions.json: {len(out)} версий")
