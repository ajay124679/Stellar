# ADR-0005: The ASCII galaxy. Python authors it, the browser renders it

* Status: **Accepted**
* Date: 2026-11-28
* Scope: `tools/galaxy/`, `panel/js/galaxy.js`, `panel/data/galaxy.sgal`

## Requirements

* An original, animated 3D spiral galaxy built from ASCII characters
  (`.,:;+=*#%@`), with a bright core, multiple arms, thousands of stars, depth, dust, slow
  motion, varied brightness and smooth rotation.
* **Python-powered**, following the NumPy and Pygame technique of the
  `edwardjones7/ascii-art` reference.
* **No blind Python runtime dependency** in a Rust application. It must not interfere with
  the UI or hurt performance.

## Options

| | How | Pros | Cons |
|---|---|---|---|
| A. Live Python | Rust spawns Python and streams frames over IPC | The Python *is* the renderer | Every user needs Python + NumPy (+ Pygame). Process management, IPC framing, CPU cost per frame, and a fixed resolution unless it streams per viewport. A packaging nightmare on Windows |
| B. Pre-rendered frames | Python renders a loop of frames once and the panel plays them back | No runtime Python, trivially cheap playback | Fixed grid size (blurry or blocky at other viewports), megabytes of frames, a visible loop seam, and it can't respond to layout (moving the galaxy between views) |
| C. Native Rust renderer | Port the algorithm to Rust and stream to the GUI, or compile to WASM | One language | The renderer lives in the browser anyway. WASM adds a toolchain and gains nothing at about 17k points per frame. And the Python reference becomes dead code |
| **D. Python model + shared algorithm** | Python generates the galaxy *model* (stars and every render parameter) and exports it. The browser renders it in real time with the same algorithm | No Python at runtime. A 153 KiB asset. Resolution independent, no loop seam, and layout-aware (the galaxy glides behind content between views) | The algorithm exists twice (Python reference and JS). Mitigated by keeping all tunables in the exported file |

## Decision

**Option D.** Python, through NumPy, is the source of truth: `galaxy.py` generates the
model deterministically from a seed. It also *is* a full renderer (a Pygame window, PNG
frame export, and coloured ASCII in the terminal), which the panel's renderer is checked
against. The `.sgal` export carries the stars **and** the parameters (inclination, pitch,
rotation curve, exposure, gamma, ramp, palette). The JS renderer reads both and has no
look-defining constants of its own.

## The algorithm (both implementations)

1. **Model.** A bulge, four logarithmic spiral arms (two dominant, two faint), knots of
   star formation along the major arms, an inter-arm disk, dust lanes trailing the inner
   edge of each arm, a halo, and a screen-space background field. About 17k points.
2. **Motion.** Differential rotation from a flat rotation curve
   `v(r) = v0 (1 − e^(−r/rc))`, so inner stars orbit faster. Per-star twinkle.
3. **Projection.** Tilt (inclination), roll, then perspective `k = D / (D − depth)`.
4. **Light, not a z-buffer.** Each character cell *accumulates* light. Dust subtracts it.
   This is where it differs from the reference, whose nearest-point-wins z-buffer suits
   opaque surfaces rather than a translucent star field.
5. **Tone mapping.** `(1 − e^(−L·exposure))^γ` is mapped onto the density ramp. Colour is
   the brightness-weighted mean of the contributing stars' palette colours.
6. **Bloom.** A blurred low-resolution copy of the light grid is added on top.

## Performance budget (panel)

* The galaxy and the background field are separate layers. The field twinkles slowly, so
  it re-renders twice a second and costs one blit per frame.
* Bloom is box-blurred on the low-resolution grid and put into its own small canvas, which
  CSS scales up. The compositor does the full-size work.
* **Adaptive pacing.** The frame interval is `max(1/fps, drawTime / 0.3)`, so the galaxy
  never takes more than about 30% of the main thread. A slow machine gets fewer frames,
  not a janky UI.
* Rendering pauses when the tab is hidden or the canvas is off-screen. Reduced motion
  renders one still frame.
* Measured in headless Chromium **without a GPU** (the worst case): the page went from 13
  to 32–35 fps after these changes, with long tasks limited to the boot sequence. Desktop
  browsers rasterise 2D canvas on the GPU and do much better.

## Regenerating

```bash
pip install -r tools/galaxy/requirements.txt
```

```bash
python tools/galaxy/galaxy.py
```

The second command opens a live preview. To export the model for the panel:

```bash
python tools/galaxy/galaxy.py --export panel/data/galaxy.sgal
```
