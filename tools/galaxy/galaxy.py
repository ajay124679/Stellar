#!/usr/bin/env python3
"""
Stellar's ASCII galaxy, the source of truth.

Generates a deterministic 3D spiral galaxy model with NumPy and renders it as
animated ASCII art. Three ways to use it:

    python galaxy.py                  # live Pygame preview (Esc quits, Space pauses)
    python galaxy.py --export FILE    # write the model + render parameters (.sgal)
    python galaxy.py --frames DIR     # render PNG frames offscreen (SDL dummy driver)
    python galaxy.py --ascii          # print one coloured frame to the terminal

The control panel does not run Python. It loads the exported `.sgal` file and
renders it in JavaScript with the same algorithm (panel/js/galaxy.js), so
Stellar ships with no Python runtime dependency. See docs/adr/0005-ascii-galaxy.md.

Technique, inspired by edwardjones7/ascii-art's NumPy/Pygame pipeline (point
cloud → rotation → perspective → character grid → bloom). This galaxy is
original, and it differs in one important way: instead of a z-buffer where the
nearest point wins, each cell *accumulates* light, which suits a translucent
star field. Accumulated luminance is tone-mapped onto the density ramp
`.,:;+=*#%@`, and dust lanes absorb light rather than emitting it.
"""

from __future__ import annotations

import argparse
import json
import math
import os
import struct
import sys
from dataclasses import dataclass, asdict, field

import numpy as np

MAGIC = b"SGAL"
FORMAT_VERSION = 1

# Star classes, shared with panel/js/galaxy.js through the exported params.
CORE, ARM, ARM_DEEP, KNOT, DISK, HALO, DUST, FIELD = range(8)


@dataclass
class Params:
    """Everything a renderer needs besides the star arrays. Exported as JSON."""

    seed: int = 20261128
    arms: int = 4                       # two dominant + two fainter arms
    pitch_deg: float = 20.0             # logarithmic spiral pitch
    inclination_deg: float = 54.0       # disk tilt towards the viewer
    roll_deg: float = -18.0             # rotation in the screen plane
    camera_distance: float = 3.4
    scale: float = 0.46                 # galaxy radius as a fraction of the min viewport side
    period_s: float = 140.0             # outer-rim orbital period (slow, ambient)
    core_radius: float = 0.12           # where the rotation curve flattens
    exposure: float = 0.62
    gamma: float = 0.72
    dust_strength: float = 0.62
    twinkle: float = 0.18
    ramp: str = " .,:;+=*#%@"
    # rgb per class, from design/tokens.css (snow/frost core, ice arms, glacier,
    # nebula violet knots, silver disk, haze halo); dust has no colour.
    palette: list = field(default_factory=lambda: [
        [238, 243, 251],   # CORE      snow
        [159, 216, 255],   # ARM       ice
        [94, 168, 220],    # ARM_DEEP  glacier
        [168, 156, 255],   # KNOT      nebula (lifted for legibility)
        [199, 207, 221],   # DISK      silver
        [122, 133, 158],   # HALO      haze
        [0, 0, 0],         # DUST      absorbs
        [163, 173, 194],   # FIELD     mist
    ])


def generate(p: Params) -> dict[str, np.ndarray]:
    """Build the star catalogue. Polar coordinates in the galactic plane,
    radius normalised so the visible disk ends near r = 1."""
    rng = np.random.default_rng(p.seed)
    tan_pitch = math.tan(math.radians(p.pitch_deg))

    def arm_angle(r, arm_index):
        # Logarithmic spiral: θ(r) = θ0 + ln(r / r0) / tan(pitch)
        return arm_index * (2 * math.pi / p.arms) + np.log(np.maximum(r, 0.02) / 0.08) / tan_pitch

    parts = []

    # Bulge: dense, bright, slightly flattened.
    n = 2000
    r = np.abs(rng.normal(0, 0.1, n)) + 0.004
    parts.append(dict(r=r, theta=rng.uniform(0, 2 * math.pi, n), z=rng.normal(0, 0.055, n) * (1 - r),
                      b=np.clip(1.0 - r * 3.2, 0.2, 1.0) * rng.uniform(0.45, 0.75, n), cls=np.full(n, CORE)))

    # Arms: exponential radial profile, scatter widening outwards.
    n = 9000
    arm = rng.integers(0, p.arms, n)
    major = arm % 2 == 0
    r = np.clip(rng.exponential(0.36, n) + 0.1, 0.1, 1.05)
    spread = (0.07 + 0.11 * r) * np.where(major, 1.0, 1.4)
    theta = arm_angle(r, arm) + rng.normal(0, 1, n) * spread
    b = rng.uniform(0.4, 1.0, n) * np.where(major, 1.0, 0.6) * (1.2 - 0.6 * r)
    cls = np.where(rng.random(n) < 0.32, ARM_DEEP, ARM)
    parts.append(dict(r=r, theta=theta, z=rng.normal(0, 0.018 + 0.02 * (1 - r), n), b=b, cls=cls))

    # Star-forming knots: tight clusters strung along the major arms.
    k = 46
    kr = rng.uniform(0.22, 0.92, k)
    ka = rng.integers(0, p.arms // 2, k) * 2
    kt = arm_angle(kr, ka) + rng.normal(0, 0.05, k)
    per = 14
    r = np.repeat(kr, per) + rng.normal(0, 0.012, k * per)
    theta = np.repeat(kt, per) + rng.normal(0, 0.03, k * per)
    parts.append(dict(r=np.abs(r), theta=theta, z=rng.normal(0, 0.01, k * per),
                      b=rng.uniform(0.55, 1.0, k * per), cls=np.full(k * per, KNOT)))

    # Inter-arm disk: faint, uniform in angle.
    n = 1500
    r = np.clip(rng.exponential(0.4, n) + 0.05, 0.05, 1.15)
    parts.append(dict(r=r, theta=rng.uniform(0, 2 * math.pi, n), z=rng.normal(0, 0.03, n),
                      b=rng.uniform(0.05, 0.22, n), cls=np.full(n, DISK)))

    # Dust lanes: trail the inner edge of each arm and absorb light.
    n = 2600
    arm = rng.integers(0, p.arms, n)
    r = np.clip(rng.exponential(0.3, n) + 0.1, 0.1, 0.95)
    theta = arm_angle(r, arm) - 0.22 + rng.normal(0, 1, n) * (0.04 + 0.05 * r)
    parts.append(dict(r=r, theta=theta, z=rng.normal(0, 0.012, n),
                      b=rng.uniform(0.4, 1.0, n), cls=np.full(n, DUST)))

    # Halo: sparse, spherical.
    n = 700
    r = 0.25 + np.abs(rng.normal(0, 0.55, n))
    parts.append(dict(r=r, theta=rng.uniform(0, 2 * math.pi, n), z=rng.normal(0, 0.35, n),
                      b=rng.uniform(0.05, 0.3, n), cls=np.full(n, HALO)))

    # Background field: screen-space stars. `r`/`theta` hold u/v in [0, 1).
    n = 900
    parts.append(dict(r=rng.random(n), theta=rng.random(n), z=np.zeros(n),
                      b=rng.uniform(0.04, 0.4, n) ** 1.6, cls=np.full(n, FIELD)))

    out = {key: np.concatenate([part[key] for part in parts]) for key in ("r", "theta", "z", "b", "cls")}
    out["phase"] = rng.random(len(out["r"]))
    out["theta"] = np.where(out["cls"] == FIELD, out["theta"], np.mod(out["theta"], 2 * math.pi))
    return out


# ── Export ────────────────────────────────────────────────────────────────

def export(path: str, p: Params, stars: dict[str, np.ndarray]) -> int:
    """Binary layout (little-endian):
        "SGAL" | u16 version | u32 count | u32 json_len | json params
        r:     u16[count]  (r / 1.6 * 65535)             — field: u * 65535
        theta: u16[count]  (θ / 2π * 65535)              — field: v * 65535
        z:     i16[count]  (z / 1.2 * 32767)
        b:     u8[count]   (brightness * 255)
        cls:   u8[count]
        phase: u8[count]   (twinkle phase * 255)
    """
    is_field = stars["cls"] == FIELD
    r_q = np.where(is_field, stars["r"], stars["r"] / 1.6)
    t_q = np.where(is_field, stars["theta"], stars["theta"] / (2 * math.pi))
    params = json.dumps(asdict(p), separators=(",", ":")).encode()
    count = len(stars["r"])
    with open(path, "wb") as f:
        f.write(MAGIC + struct.pack("<HII", FORMAT_VERSION, count, len(params)) + params)
        f.write(np.clip(np.round(r_q * 65535), 0, 65535).astype("<u2").tobytes())
        f.write(np.clip(np.round(t_q * 65535), 0, 65535).astype("<u2").tobytes())
        f.write(np.clip(np.round(stars["z"] / 1.2 * 32767), -32767, 32767).astype("<i2").tobytes())
        f.write(np.clip(np.round(stars["b"] * 255), 0, 255).astype("u1").tobytes())
        f.write(stars["cls"].astype("u1").tobytes())
        f.write(np.clip(np.round(stars["phase"] * 255), 0, 255).astype("u1").tobytes())
    return count


def load(path: str) -> tuple[Params, dict[str, np.ndarray]]:
    """Read an exported model back. Used to verify exports round-trip."""
    data = open(path, "rb").read()
    assert data[:4] == MAGIC, "not an .sgal file"
    version, count, jlen = struct.unpack_from("<HII", data, 4)
    assert version == FORMAT_VERSION
    off = 14
    p = Params(**json.loads(data[off:off + jlen]))
    off += jlen
    def take(dtype, size):
        nonlocal off
        arr = np.frombuffer(data, dtype=dtype, count=count, offset=off)
        off += count * size
        return arr
    r = take("<u2", 2) / 65535
    t = take("<u2", 2) / 65535
    z = take("<i2", 2) / 32767 * 1.2
    b = take("u1", 1) / 255
    cls = take("u1", 1).astype(int)
    phase = take("u1", 1) / 255
    is_field = cls == FIELD
    stars = dict(r=np.where(is_field, r, r * 1.6), theta=np.where(is_field, t, t * 2 * math.pi), z=z, b=b, cls=cls, phase=phase)
    return p, stars


# ── Rendering (mirrored exactly by panel/js/galaxy.js) ────────────────────

def omega(r: np.ndarray, p: Params) -> np.ndarray:
    """Angular velocity from a flat rotation curve v(r) = v0 (1 - e^(-r/rc)).
    Inner stars complete orbits faster than outer ones (differential rotation)."""
    v0 = 2 * math.pi * 1.0 / p.period_s          # rim speed so r = 1 takes `period_s`
    v = v0 * (1 - np.exp(-np.maximum(r, 1e-3) / p.core_radius)) / (1 - math.exp(-1 / p.core_radius))
    return v / np.maximum(r, 0.03)


def rasterize(p: Params, s: dict[str, np.ndarray], t: float, cols: int, rows: int, cell_w: float, cell_h: float):
    """Return (luminance[rows, cols], rgb[rows, cols, 3]) for time `t`."""
    W, H = cols * cell_w, rows * cell_h
    galaxy = s["cls"] != FIELD
    lum = np.zeros(rows * cols)
    rgb = np.zeros((rows * cols, 3))
    dust = np.zeros(rows * cols)
    palette = np.array(p.palette, dtype=float) / 255.0

    # Galactic plane → rotate in time → tilt → roll → perspective.
    r, th, z = s["r"][galaxy], s["theta"][galaxy], s["z"][galaxy]
    ang = th + omega(r, p) * t
    x, y = r * np.cos(ang), r * np.sin(ang)
    inc = math.radians(p.inclination_deg)
    y2 = y * math.cos(inc) - z * math.sin(inc)
    depth = y * math.sin(inc) + z * math.cos(inc)          # + towards the viewer
    roll = math.radians(p.roll_deg)
    xr = x * math.cos(roll) - y2 * math.sin(roll)
    yr = x * math.sin(roll) + y2 * math.cos(roll)
    k = p.camera_distance / (p.camera_distance - depth)
    size = min(W, H) * p.scale
    sx = W / 2 + xr * k * size
    sy = H / 2 + yr * k * size
    col = (sx / cell_w).astype(int)
    row = (sy / cell_h).astype(int)
    ok = (col >= 0) & (col < cols) & (row >= 0) & (row < rows)
    idx = (row * cols + col)[ok]
    cls = s["cls"][galaxy][ok]
    twinkle = 1 + p.twinkle * np.sin(t * (1.3 + 2.1 * s["phase"][galaxy][ok]) + s["phase"][galaxy][ok] * 6.283)
    nearer = 0.75 + 0.25 * np.clip((depth[ok] + 1) / 2, 0, 1)
    w = s["b"][galaxy][ok] * twinkle * nearer
    emit = cls != DUST
    np.add.at(lum, idx[emit], w[emit])
    np.add.at(rgb, idx[emit], palette[cls[emit]] * w[emit, None])
    np.add.at(dust, idx[~emit], w[~emit])

    # Background field stars sit in screen space and only twinkle.
    fld = ~galaxy
    fx = (s["r"][fld] * cols).astype(int)
    fy = (s["theta"][fld] * rows).astype(int)
    fw = s["b"][fld] * (0.6 + 0.4 * np.sin(t * 0.9 + s["phase"][fld] * 6.283))
    fidx = np.clip(fy, 0, rows - 1) * cols + np.clip(fx, 0, cols - 1)
    np.add.at(lum, fidx, fw)
    np.add.at(rgb, fidx, palette[FIELD] * fw[:, None])

    rgb = rgb / np.maximum(lum, 1e-6)[:, None]
    lum = lum * (1 - np.minimum(0.85, dust * p.dust_strength))
    # Tone map: exposure curve, then gamma, both in [0, 1].
    tone = (1 - np.exp(-lum * p.exposure)) ** p.gamma
    return tone.reshape(rows, cols), rgb.reshape(rows, cols, 3)


def to_chars(p: Params, tone: np.ndarray) -> np.ndarray:
    ramp = np.array(list(p.ramp))
    i = np.clip((tone * (len(ramp) - 1) + 0.5).astype(int), 0, len(ramp) - 1)
    return ramp[i]


# ── Front-ends ────────────────────────────────────────────────────────────

def run_ascii(p: Params, stars, cols: int, rows: int, t: float) -> None:
    tone, rgb = rasterize(p, stars, t, cols, rows, 1.0, 2.0)
    chars = to_chars(p, tone)
    bg = "\x1b[48;2;7;11;23m"
    out = []
    for y in range(rows):
        line = [bg]
        for x in range(cols):
            c = chars[y, x]
            if c == " ":
                line.append(" ")
                continue
            r, g, b = (np.clip(rgb[y, x] * (0.35 + 0.65 * tone[y, x]), 0, 1) * 255).astype(int)
            line.append(f"\x1b[38;2;{r};{g};{b}m{c}")
        out.append("".join(line) + "\x1b[0m")
    print("\n".join(out))


def run_pygame(p: Params, stars, width: int, height: int, frames_dir: str | None, frame_count: int) -> None:
    if frames_dir:
        os.environ.setdefault("SDL_VIDEODRIVER", "dummy")
        os.makedirs(frames_dir, exist_ok=True)
    import pygame  # imported lazily so --export works without pygame

    pygame.init()
    screen = pygame.display.set_mode((width, height))
    pygame.display.set_caption("stellar · galaxy")
    font = pygame.font.SysFont("geistmono,jetbrainsmono,dejavusansmono,menlo,consolas,monospace", 12, bold=True)
    cw, ch = font.size("M")
    cols, rows = width // cw, height // ch
    cache: dict[tuple, pygame.Surface] = {}
    layer = pygame.Surface((width, height))
    clock = pygame.time.Clock()
    t, paused, n = 0.0, False, 0
    bg = (7, 11, 23)

    while True:
        for e in pygame.event.get():
            if e.type == pygame.QUIT or (e.type == pygame.KEYDOWN and e.key == pygame.K_ESCAPE):
                pygame.quit()
                return
            if e.type == pygame.KEYDOWN and e.key == pygame.K_SPACE:
                paused = not paused

        tone, rgb = rasterize(p, stars, t, cols, rows, cw, ch)
        chars = to_chars(p, tone)
        layer.fill((0, 0, 0))
        blits = []
        ys, xs = np.nonzero(chars != " ")
        colour = np.clip(rgb * (0.35 + 0.65 * tone)[..., None], 0, 1)
        q = (colour * 255 // 8 * 8).astype(int)            # quantise → glyph cache hits
        for y, x in zip(ys.tolist(), xs.tolist()):
            key = (chars[y, x], int(q[y, x, 0]), int(q[y, x, 1]), int(q[y, x, 2]))
            surf = cache.get(key)
            if surf is None:
                surf = cache[key] = font.render(key[0], True, key[1:])
            blits.append((surf, (x * cw, y * ch)))
        layer.blits(blits, doreturn=False)
        # Bloom from the star layer only (never the background): downsample,
        # upsample, add — same idea as the reference, composited additively.
        screen.fill(bg)
        screen.blit(layer, (0, 0), special_flags=pygame.BLEND_ADD)
        for div, alpha in ((5, 150), (16, 110)):
            small = pygame.transform.smoothscale(layer, (width // div, height // div))
            glow = pygame.transform.smoothscale(small, (width, height))
            glow.set_alpha(alpha)
            screen.blit(glow, (0, 0), special_flags=pygame.BLEND_ADD)
        pygame.display.flip()

        if frames_dir:
            pygame.image.save(screen, os.path.join(frames_dir, f"galaxy_{n:04d}.png"))
            n += 1
            t += 1 / 30
            if n >= frame_count:
                pygame.quit()
                return
        else:
            dt = clock.tick(60) / 1000
            if not paused:
                t += dt


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--export", metavar="FILE", help="write the model + params (.sgal) and exit")
    ap.add_argument("--frames", metavar="DIR", help="render PNG frames offscreen")
    ap.add_argument("--count", type=int, default=90, help="frames to render with --frames")
    ap.add_argument("--ascii", action="store_true", help="print one frame to the terminal")
    ap.add_argument("--time", type=float, default=12.0, help="time (s) for --ascii")
    ap.add_argument("--size", default="1100x720", help="window size WxH")
    ap.add_argument("--seed", type=int, default=Params.seed)
    args = ap.parse_args(argv)

    p = Params(seed=args.seed)
    stars = generate(p)

    if args.export:
        n = export(args.export, p, stars)
        p2, s2 = load(args.export)
        assert p2 == p and len(s2["r"]) == n
        print(f"wrote {n} stars to {args.export} ({os.path.getsize(args.export) / 1024:.0f} KiB)")
        return 0
    if args.ascii:
        cols, rows = os.get_terminal_size((110, 40)) if sys.stdout.isatty() else (110, 40)
        run_ascii(p, stars, cols, rows - 1, args.time)
        return 0
    w, h = (int(v) for v in args.size.lower().split("x"))
    run_pygame(p, stars, w, h, args.frames, args.count)
    return 0


if __name__ == "__main__":
    sys.exit(main())
