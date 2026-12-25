#!/usr/bin/env python3
"""Writes crates/shade-sim/src/props.json from the kit's descriptor (target/shade-workshop, see
scripts/fetch-kit.sh; or the folder in SHADE_KIT): what collides, what casts a shadow and where a lamp
burns come from the models themselves. How a thing is handled is the game's own. `--check` only compares."""
import json, os, pathlib, sys

HANDLING = {
    "crate": "push", "drum": "push", "steps": "push", "hand": "push", "arch": "push", "amphora": "carry",
    "lamp.stand": "push", "lamp.low": "push", "lamp.lantern": "carry",
}
# The crank that moves a lamp stands for the lamp; the window's lever stands in nobody's way.
FITTINGS = {"lamp.mast": "crank", "lamp.rail": "crank"}
# What moves by itself has its clockwork standing in the room; where its lamp goes is the room's.
# A kit older than the clockwork stands in with the size it has there.
MOTIONS = ["lamp.trolley", "lamp.hoist", "lamp.pendulum", "lamp.turning"]
TURNS = {"steps", "hand", "arch"}

root = pathlib.Path(__file__).parent.parent
kit = pathlib.Path(os.environ.get("SHADE_KIT", root / "target/shade-workshop"))
manifest = json.loads((kit / "manifest.json").read_text())
paths = [a["path"] for asset in manifest["assets"] for a in asset.get("attachments", []) if a["name"] == "shade-workshop-descriptor"]
assets = {asset["role"]: asset for asset in json.loads((kit / paths[0]).read_text())["assets"]}

def tidy(value):
    return round(value, 4) + 0.0
def blocks(role):
    return [{"at": [tidy(v) for v in box["center"]], "half": [tidy(v / 2) for v in box["size"]]} for box in assets[role]["collisionProxies"]]

CLOCKWORK = blocks("clockwork") if "clockwork" in assets else [{"at": [0.0, 0.5, 0.0], "half": [0.18, 0.5, 0.16]}]
props = {}
for name, handling in HANDLING.items():
    asset = assets[name]
    props[name] = {"handling": handling, "boxes": blocks(name),
                   "casts": [[[tidy(v) for v in corner] for corner in hull] for hull in asset.get("shadowHull", [])], "turns": name in TURNS}
    if asset.get("light"):
        props[name]["light"] = asset["light"]
for name, handling in FITTINGS.items():
    props[name] = {"handling": handling, "boxes": blocks("crank"), "casts": [], "turns": False, "light": [0, 0, 0]}
for name in MOTIONS:
    props[name] = {"handling": "start", "boxes": CLOCKWORK, "casts": [], "turns": False, "light": [0, 0, 0]}
props["lamp.window"] = {"handling": "shutter", "boxes": [], "casts": [], "turns": False, "light": [0, 0, 0]}
out = root / "crates/shade-sim/src/props.json"
text = "{\n" + ",\n".join(f"{json.dumps(k)}: {json.dumps(v)}" for k, v in sorted(props.items())) + "\n}\n"
if "--check" in sys.argv:
    if out.read_text() != text:
        sys.exit(f"{out} is not what this script writes: run it")
else:
    out.write_text(text)
