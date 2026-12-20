#!/usr/bin/env python3
"""Проверка контента: панорамы, серверы, каналы. Ошибка -> код возврата 1."""
import json, re, sys, glob, os
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
errs = []
def err(f, m): errs.append(f"{os.path.relpath(f, ROOT)}: {m}")
def load(p):
    try: return json.load(open(p, encoding="utf-8"))
    except Exception as e: err(p, f"не JSON: {e}"); return None
HEX = re.compile(r"^#[0-9a-fA-F]{6}$")
blocks = set(open(f"{ROOT}/schema/blocks.txt").read().split())
prefabs = set(load(f"{ROOT}/schema/prefabs.json") or [])
def pos(f, v, name, n=3):
    if not (isinstance(v, list) and len(v) == n and all(isinstance(x, (int, float)) for x in v)): err(f, f"{name}: ожидается список из {n} чисел")
for f in sorted(glob.glob(f"{ROOT}/panoramas/*.pano.json")):
    d = load(f)
    if not d: continue
    if d.get("format") != 1: err(f, "format должен быть 1")
    pid = os.path.basename(f)[:-len(".pano.json")]
    if d.get("id") != pid: err(f, f"id должен совпадать с именем файла ({pid})")
    for k in ("title", "time", "sky", "terrain", "camera", "player_spot"):
        if k not in d: err(f, f"нет поля {k}")
    for c in (d.get("sky", {}).get("day", []) + d.get("sky", {}).get("night", [])):
        if not HEX.match(str(c)): err(f, f"плохой цвет {c}")
    for l in d.get("terrain", {}).get("layers", []):
        if l.get("block") not in blocks: err(f, f"неизвестный блок {l.get('block')}")
    for ft in d.get("features", []):
        t = ft.get("type")
        if t == "prefab" and ft.get("kind") not in prefabs: err(f, f"неизвестная заготовка {ft.get('kind')}")
        elif t == "blocks":
            for b in ft.get("blocks", []):
                if len(b) != 4 or b[3] not in blocks: err(f, f"плохой блок {b}")
        elif t not in ("prefab", "blocks"): err(f, f"неизвестный тип feature: {t}")
        if "at" in ft: pos(f, ft["at"], "at")
    if "camera" in d: pos(f, d["camera"].get("position"), "camera.position"); pos(f, d["camera"].get("target"), "camera.target")
    if "player_spot" in d: pos(f, d["player_spot"], "player_spot")
    for s in d.get("pet_spots", []): pos(f, s, "pet_spots")
m = load(f"{ROOT}/panorama_map.json") or {"rules": []}
ids = {os.path.basename(p)[:-len('.pano.json')] for p in glob.glob(f"{ROOT}/panoramas/*.pano.json")}
for r in m.get("rules", []):
    if r.get("panorama") not in ids: err(f"{ROOT}/panorama_map.json", f"нет панорамы {r.get('panorama')}")
s = load(f"{ROOT}/servers.json") or {"featured": []}
for x in s.get("featured", []):
    if not x.get("name") or not x.get("address"): err(f"{ROOT}/servers.json", "у сервера нужны name и address")
t = load(f"{ROOT}/telegram.json") or {"channels": []}
for c in t.get("channels", []):
    if not re.match(r"^[A-Za-z0-9_]{4,32}$", c.get("id", "")): err(f"{ROOT}/telegram.json", f"плохой id канала {c.get('id')}")
print("\n".join(errs) if errs else "OK: контент корректен")
sys.exit(1 if errs else 0)
