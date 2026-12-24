#!/usr/bin/env python3
"""Writes crates/shade-sim/src/props.json: sizes, collision boxes and shadow pieces. `--check` only compares."""
import json, math, pathlib, sys

def box(x0, x1, y0, y1, z0, z1):
    return [[x, y, z] for x in (x0, x1) for y in (y0, y1) for z in (z0, z1)]
def block(x0, x1, y0, y1, z0, z1):
    r = lambda v: round(v, 4)
    return {"at": [r((x0+x1)/2), r((y0+y1)/2), r((z0+z1)/2)], "half": [r((x1-x0)/2), r((y1-y0)/2), r((z1-z0)/2)]}
def ring(r, y, n=12):
    return [[round(r*math.cos(math.tau*(i+.5)/n), 4), y, round(r*math.sin(math.tau*(i+.5)/n), 4)] for i in range(n)]

props = {}
def solid(name, handling, parts, turns=False, casts=None, **more):
    props[name] = {"handling": handling, "boxes": [block(*p) for p in parts],
                   "casts": casts if casts is not None else [box(*p) for p in parts], "turns": turns, **more}

solid("crate", "push", [(-.5, .5, 0, 1, -.5, .5)])
solid("drum", "push", [(-.42, .42, 0, .8, -.42, .42)], casts=[ring(.45, 0) + ring(.45, .8)])
solid("steps", "push", [(-.8 + .4*i, .8, .4*i, .4*(i+1), -.35, .35) for i in range(4)], turns=True)
hand = [(-.4, .4, 0, .9, -.3, .3), (-.38, .34, .9, 1.42, -.24, .24), (.34, 1.3, 1.24, 1.4, -.08, .08)]
solid("hand", "push", hand, turns=True)
solid("arch", "push", [(-1.2, -.9, 0, 1.5, -.2, .2), (.9, 1.2, 0, 1.5, -.2, .2), (-1.2, 1.2, 1.5, 1.9, -.2, .2)], turns=True,
      casts=[box(-1.2, -.9, 0, 1.9, -.2, .2), box(.9, 1.2, 0, 1.9, -.2, .2), box(-1.2, 1.2, 1.6, 1.9, -.2, .2),
             [[x, y, z] for x, y in ((.9, 1.1), (.9, 1.6), (.4, 1.6)) for z in (-.2, .2)],
             [[-x, y, z] for x, y in ((.9, 1.1), (.9, 1.6), (.4, 1.6)) for z in (-.2, .2)]])
solid("amphora", "carry", [(-.18, .18, 0, .62, -.18, .18)],
      casts=[ring(.07, 0) + ring(.2, .3) + ring(.2, .38) + ring(.09, .5), ring(.08, .45) + ring(.1, .62)])
solid("lamp.stand", "push", [(-.22, .22, 0, 1.0, -.22, .22)], casts=[], light=[0, 1.6, 0])
solid("lamp.low", "push", [(-.2, .2, 0, .5, -.2, .2)], casts=[], light=[0, .6, 0])
solid("lamp.lantern", "carry", [(-.13, .13, 0, .36, -.13, .13)], casts=[], light=[0, .2, 0])
solid("lamp.mast", "crank", [(-.16, .16, 0, 1.2, -.16, .16)], casts=[], light=[0, 0, 0])
solid("lamp.rail", "crank", [(-.16, .16, 0, 1.1, -.16, .16)], casts=[], light=[0, 0, 0])
solid("lamp.window", "shutter", [], casts=[], light=[0, 0, 0])
out = pathlib.Path(__file__).parent.parent / "crates/shade-sim/src/props.json"
text = ("{\n" + ",\n".join(f"{json.dumps(k)}: {json.dumps(v)}" for k, v in sorted(props.items())) + "\n}\n")
if "--check" in sys.argv:
    if out.read_text() != text:
        sys.exit(f"{out} is not what this script writes: run it")
else:
    out.write_text(text)
