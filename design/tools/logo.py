"""Build PingCraft's logo: design/assets/logo/pingcraft-logo.pcraft (PhotoCraft) and its exports.

    python3 -I design/tools/logo.py --photocraft /path/to/photocraft-cli

The logo is an antenna tower sending a signal, in dark line art on a rounded gold tile (maintainer, 2026-12-06): two
rounded legs, two curved bars between them (arcs around the tip), a dot at the tip and two arcs on each side of it
that keep clear of the tower. All of it is PhotoCraft shape layers, so it stays sharp at every size: "Tile" (1600 px,
radius 224, the brand gold), "Legs", "Bars", "Signal" and "Tip". The 16 px icon is drawn from a simpler mark
(`pingcraft-logo-small.pcraft`, see `SMALL`).

- The gold, #f5c211 (hue 47), sits between AniCraft's yellow (#dac604, hue 54) and LightCraft's orange-gold
  (#f2a516, hue 39) in the Craft launcher's catalogue.
- Exports, all from the .pcraft through `photocraft-cli convert`: PNGs at 16 … 1600 px, `pingcraft.ico`
  (16 … 256), `pingcraft.icns` (PNG chunks, written here; no external tool) and `pingcraft-logo.webp`.

Needs ImageMagick (`magick`) for the resizes.
"""

import argparse
import json
import math
import os
import struct
import subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
LOGO = os.path.join(os.path.dirname(HERE), "assets", "logo")
TILE = "#f5c211"  # brand gold = THEME accent (lib.py)
INK = "#121316"  # the dark ink on the gold (the design's background)
SIZE, RADIUS = 1600, 224  # tile px, corner radius px
TIP = (800, 600)  # the top of the tower, where the signal starts
LEGS = (72, 108)  # the legs' angles from the tip, degrees (y down)


class Mark:
    """One drawing of the mark, in tile pixels."""

    def __init__(self, line, leg, bars, bar_line, dot, signal, span):
        self.line = line  # the legs' and arcs' line width
        self.leg = leg  # the legs' length from the tip
        self.bars = bars  # each curved bar's radius around the tip
        self.bar_line = bar_line  # the bars' line width
        self.dot = dot  # the tip's radius
        self.signal = signal  # each arc's radius around the tip, on each side
        self.span = span  # how far each arc reaches up and down from the horizontal, degrees


FULL = Mark(line=96, leg=760, bars=(420, 620), bar_line=60, dot=135, signal=(280, 450), span=40)
# At 16 px the bars and the second pair of arcs blur into the rest, so that size has heavier lines, no bars and one
# pair of arcs.
SMALL = Mark(line=130, leg=720, bars=(), bar_line=0, dot=210, signal=(520,), span=30)
SMALL_SIZES = (16,)
PNG_SIZES = (16, 32, 48, 64, 128, 256, 512, 1024, 1600)
# ICNS chunk type -> pixel size (PNG payloads)
ICNS = (("icp4", 16), ("icp5", 32), ("icp6", 64), ("ic07", 128), ("ic08", 256), ("ic09", 512), ("ic10", 1024),
        ("ic11", 32), ("ic12", 64), ("ic13", 256), ("ic14", 512))


def run(*cmd):
    subprocess.run(["nice", "-n", "10", *cmd], check=True, stdout=subprocess.DEVNULL)


def point(radius, degrees):
    a = math.radians(degrees)
    return [TIP[0] + radius * math.cos(a), TIP[1] + radius * math.sin(a)]


def arc(radius, a0, a1):
    """An open arc around the tip from `a0` to `a1` degrees (at most 90 apart), as one cubic Bezier."""
    r0, r1 = math.radians(a0), math.radians(a1)
    k = 4 / 3 * math.tan((r1 - r0) / 4) * radius
    p0, p3 = point(radius, a0), point(radius, a1)
    t0, t1 = (-math.sin(r0), math.cos(r0)), (-math.sin(r1), math.cos(r1))
    return {"closed": False, "knots": [
        {"anchor": p0, "in": p0, "out": [p0[0] + k * t0[0], p0[1] + k * t0[1]], "smooth": False},
        {"anchor": p3, "in": [p3[0] - k * t1[0], p3[1] - k * t1[1]], "out": p3, "smooth": False},
    ]}


def ink(width):
    return {"width": width, "color": INK, "align": "center", "cap": "round", "join": "round"}


def build_pcraft(cli, mark, out):
    if os.path.exists(out):
        os.remove(out)
    legs = {"subpaths": [{"closed": False, "knots": [list(TIP), point(mark.leg, a)]} for a in LEGS]}
    signal = []
    for radius in mark.signal:
        # Each arc leans up a little (it ends 20 degrees short of its span below the horizontal), so the lowest end
        # stays clear of the legs.
        signal += [arc(radius, -mark.span, mark.span - 20), arc(radius, 180 - mark.span + 20, 180 + mark.span)]
    steps = [
        ("shape.create", {"kind": "roundedRect", "rect": [0, 0, SIZE, SIZE], "radii": RADIUS, "fill": TILE,
                          "name": "Tile"}),
        ("shape.create", {"kind": "path", "path": legs, "fill": None, "stroke": ink(mark.line), "name": "Legs"}),
    ]
    if mark.bars:
        bars = {"subpaths": [arc(radius, *LEGS) for radius in mark.bars]}
        steps.append(("shape.create", {"kind": "path", "path": bars, "fill": None, "stroke": ink(mark.bar_line),
                                       "name": "Bars"}))
    steps += [
        ("shape.create", {"kind": "path", "path": {"subpaths": signal}, "fill": None, "stroke": ink(mark.line),
                          "name": "Signal"}),
        ("shape.create", {"kind": "ellipse", "rect": [TIP[0] - mark.dot, TIP[1] - mark.dot, 2 * mark.dot,
                                                      2 * mark.dot], "fill": INK, "name": "Tip"}),
        ("layer.delete", {"layer": 2}),  # the new document's empty "Layer 1"; a document must keep one layer
    ]
    args = [cli, "run", "--new", '{"width":%d,"height":%d,"background":"transparent","name":"PingCraft logo"}'
            % (SIZE, SIZE)]
    for cmd, params in steps:
        args += ["--cmd", cmd, "--params", json.dumps(params)]
    run(*args, "--out", out)


def write_icns(pngs, out):
    chunks = b""
    for kind, px in ICNS:
        data = open(pngs[px], "rb").read()
        chunks += kind.encode() + struct.pack(">I", len(data) + 8) + data
    with open(out, "wb") as f:
        f.write(b"icns" + struct.pack(">I", len(chunks) + 8) + chunks)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--photocraft", required=True)
    a = ap.parse_args()
    os.makedirs(LOGO, exist_ok=True)
    pcraft = os.path.join(LOGO, "pingcraft-logo.pcraft")
    build_pcraft(a.photocraft, FULL, pcraft)
    full = os.path.join(LOGO, f"pingcraft-logo-{SIZE}.png")
    run(a.photocraft, "convert", pcraft, full)
    small_pcraft = os.path.join(LOGO, "pingcraft-logo-small.pcraft")
    build_pcraft(a.photocraft, SMALL, small_pcraft)
    small = os.path.join(LOGO, "pingcraft-logo-small-1600.png")
    run(a.photocraft, "convert", small_pcraft, small)
    pngs = {SIZE: full}
    for px in PNG_SIZES:
        if px != SIZE:
            p = os.path.join(LOGO, f"pingcraft-logo-{px}.png")
            run("magick", small if px in SMALL_SIZES else full, "-filter", "Lanczos", "-resize", f"{px}x{px}",
                "-strip", p)
            pngs[px] = p
    os.remove(small)
    run("magick", *[pngs[px] for px in (16, 32, 48, 64, 128, 256)], os.path.join(LOGO, "pingcraft.ico"))
    write_icns(pngs, os.path.join(LOGO, "pingcraft.icns"))
    run("magick", full, "-quality", "90", os.path.join(LOGO, "pingcraft-logo.webp"))
    print("logo:", ", ".join(sorted(os.listdir(LOGO))))


if __name__ == "__main__":
    main()
