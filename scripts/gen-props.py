#!/usr/bin/env python3
"""Writes crates/shade-sim/src/props.json from the kit's descriptor (target/shade-workshop, see
scripts/fetch-kit.sh; or the folder in SHADE_KIT): what collides, what casts a shadow and where a lamp
burns come from the models themselves. How a thing is handled is the game's own. `--check` only compares."""
import json, math, os, pathlib, sys

HANDLING = {
    "crate": "push", "drum": "push", "steps": "push", "hand": "push", "arch": "push", "amphora": "carry",
    "frieze": "push", "wing": "push",
    "lamp.stand": "push", "lamp.low": "push", "lamp.lantern": "carry",
}
# The crank that moves a lamp stands for the lamp; the window's lever stands in nobody's way.
FITTINGS = {"lamp.mast": "crank", "lamp.rail": "crank"}
# What moves by itself has its clockwork standing in the room; where its lamp goes is the room's.
# A kit older than the clockwork stands in with the size it has there.
MOTIONS = ["lamp.trolley", "lamp.hoist", "lamp.pendulum", "lamp.turning"]
TURNS = {"steps", "hand", "arch", "frieze", "wing"}
# What carries a cast: the piece that moves, and whether a clockwork drives it or the player pushes it off.
CARRIERS = {"carrier.cart": ("cart", True), "carrier.table": ("table", True), "carrier.hoist": ("cradle", True), "carrier.swing": ("cradle", False)}

root = pathlib.Path(__file__).parent.parent
kit = pathlib.Path(os.environ.get("SHADE_KIT", root / "target/shade-workshop"))
manifest = json.loads((kit / "manifest.json").read_text())
paths = [a["path"] for asset in manifest["assets"] for a in asset.get("attachments", []) if a["name"] == "shade-workshop-descriptor"]
assets = {asset["role"]: asset for asset in json.loads((kit / paths[0]).read_text())["assets"]}

def box(x0, x1, y0, y1, z0, z1):
    return {"center": [(x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2], "size": [x1 - x0, y1 - y0, z1 - z0]}
def corners(x0, x1, y0, y1, z0, z1):
    return [[x, y, z] for x in (x0, x1) for y in (y0, y1) for z in (z0, z1)]
def ring(radius, y, count=12):
    return [[round(radius * math.cos(math.tau * (i + 0.5) / count), 4), y, round(radius * math.sin(math.tau * (i + 0.5) / count), 4)] for i in range(count)]
def piece(boxes, hulls=None):
    return {"collisionProxies": [box(*b) for b in boxes], "shadowHull": hulls or [corners(*b) for b in boxes]}
# What a kit older than these pieces stands in with: the sizes they have in the next one.
WING = [(-0.25, 0.5), (0.3, 0.5), (1.3, 1.5), (1.2, 1.72), (-0.25, 1.0)]
for name, spec in {
    "frieze": piece([(-0.55, 0.55, 0, 0.12, -0.24, 0.24), (-1.1, 1.1, 0.12, 1.0, -0.11, 0.11)]),
    "wing": piece([(-0.3, 0.3, 0, 0.5, -0.3, 0.3), (-0.25, 0.45, 0.5, 1.15, -0.09, 0.09), (0.45, 1.25, 0.8, 1.6, -0.09, 0.09)],
                  [corners(-0.3, 0.3, 0, 0.5, -0.3, 0.3), [[x, y, z] for x, y in WING for z in (-0.09, 0.09)]]),
    "cart": piece([(-0.75, 0.75, 0, 0.24, -0.55, 0.55)]),
    "cradle": piece([(-0.75, 0.75, 0, 0.10, -0.55, 0.55)]),
    "table": piece([(-0.62, 0.62, 0, 0.24, -0.62, 0.62)], [ring(0.62, 0) + ring(0.62, 0.14), ring(0.72, 0.14) + ring(0.72, 0.24)]),
}.items():
    assets.setdefault(name, spec)

def tidy(value):
    return round(value, 4) + 0.0
def blocks(role):
    return [{"at": [tidy(v) for v in box["center"]], "half": [tidy(v / 2) for v in box["size"]]} for box in assets[role]["collisionProxies"]]

def hulls(role):
    return [[[tidy(v) for v in corner] for corner in hull] for hull in assets[role].get("shadowHull", [])]

CLOCKWORK = blocks("clockwork") if "clockwork" in assets else [{"at": [0.0, 0.5, 0.0], "half": [0.18, 0.5, 0.16]}]
props = {}
for name, handling in HANDLING.items():
    asset = assets[name]
    props[name] = {"handling": handling, "boxes": blocks(name),
                   "casts": hulls(name), "turns": name in TURNS}
    if asset.get("light"):
        props[name]["light"] = asset["light"]
for name, handling in FITTINGS.items():
    props[name] = {"handling": handling, "boxes": blocks("crank"), "casts": [], "turns": False, "light": [0, 0, 0]}
for name in MOTIONS:
    props[name] = {"handling": "start", "boxes": CLOCKWORK, "casts": [], "turns": False, "light": [0, 0, 0]}
for name, (deck, wound) in CARRIERS.items():
    props[name] = {"handling": "start", "boxes": CLOCKWORK if wound else [], "casts": [], "turns": False, "deck": {"boxes": blocks(deck), "casts": hulls(deck)}}
props["lamp.window"] = {"handling": "shutter", "boxes": [], "casts": [], "turns": False, "light": [0, 0, 0]}
out = root / "crates/shade-sim/src/props.json"
text = "{\n" + ",\n".join(f"{json.dumps(k)}: {json.dumps(v)}" for k, v in sorted(props.items())) + "\n}\n"
if "--check" in sys.argv:
    if out.read_text() != text:
        sys.exit(f"{out} is not what this script writes: run it")
else:
    out.write_text(text)
