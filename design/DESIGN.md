# Stellar visual identity: "snow over deep space"

Stellar's interface should feel like the console of an instrument in orbit. The background
is cold and dark, the readouts are precise, and the frost is lit faintly from behind by a
galaxy. These rules apply to everything Stellar draws: the control panel, notifications,
loading states, the docs site, and the optional `stellar-base` stylesheet that themes can
build on.

Tokens live in [`tokens.css`](tokens.css). Components use **semantic** tokens
(`--stellar-text-secondary`), never raw palette tokens.

## Principles

1. **Function first, atmosphere second.** The galaxy and snow sit behind the content at
   the lowest z-layer, with `pointer-events: none`. They never sit behind dense text at
   full strength. Readability wins every conflict.
2. **One light source.** Light comes from the galaxy core, which reads as upper right on
   the dashboard. Illuminated borders (`--stellar-line-lit`) appear only on the element
   that is *active* or *focused*. If everything glows, nothing does.
3. **Frost, not plastic.** Glass surfaces use a low-alpha fill, an 18px blur and a single
   hairline border. They are never stacked more than two levels deep, and never used for
   tiny elements like chips or badges.
4. **Data in mono, prose in sans.** Numbers, ids, ports, versions and status codes use
   Geist Mono. Labels and copy use Geist. Uppercase is reserved for mono micro labels,
   with tracking of `0.14em`.
5. **Restraint in motion.** Motion confirms an action or orients the user after a
   navigation. Durations are 90–480ms. Only the opening scene may use 900ms. There is no
   bounce and no elastic easing, and everything respects `prefers-reduced-motion`.

## Colour roles

| Role | Token | Use |
|---|---|---|
| Canvas | `--stellar-bg` `#070b17` | App background |
| Deep | `--stellar-bg-deep` `#04060d` | Behind the galaxy, inset wells |
| Raised | `--stellar-bg-raised` `#0b1122` | Navigation rail, opaque panels |
| Glass | `--stellar-surface` | Frosted cards (sparingly) |
| Text | `--stellar-text-primary` / `-secondary` / `-tertiary` | Snow `#eef3fb`, mist `#a3adc2`, haze `#7a859e` |
| Accent | `--stellar-accent` `#9fd8ff` | Focus, active indicators, links |
| Hairline | `--stellar-line` / `-strong` / `-lit` | Borders, dividers, focus rings |
| States | `--stellar-positive` / `-caution` / `-critical` | Aurora, ember, rose. All desaturated |
| Highlight | `--stellar-gradient-nebula` | **Only** active indicators and the galaxy core |

Contrast, measured against the canvas: primary text is 17.6:1, secondary 8.7:1 and tertiary
5.3:1, so all three pass AA. On the slate surface tertiary text is still 4.7:1. Disabled
(dusk) is 2.0:1, which is intentionally below AA, so it is never used for information.

## Type

| Step | Size | Use |
|---|---|---|
| 2xs | 11 | Mono caps labels (`CONNECTION`, `PORT 8080`) |
| xs | 12 | Captions, timestamps |
| sm | 13 | Dense lists, table cells |
| md | 14 | Body, controls (the default) |
| lg | 16 | Emphasised values |
| xl | 20 | Section titles |
| 2xl | 28 | Page title, at most one per view |

No hero-sized headings. The galaxy is the hero.

## Space and shape

* 4px grid: 4, 8, 12, 16, 24, 32, 48, 64.
* Radii: 3 (inputs, tags), 6 (buttons, rows), 10 (panels), 14 (modals). Only chips and
  status dots are fully round.
* Shadows are inset highlights plus long, soft, low-opacity drops. They suggest depth
  without outlines.

## Motion vocabulary (GSAP)

| Intent | Ease | Duration | Example |
|---|---|---|---|
| Enter | `expo.out` | 480ms, 40ms stagger | Dashboard sections fade up 8px |
| Navigate | `power3.inOut` | 260ms | Active indicator glides between nav items |
| Feedback | `power2.out` | 160ms | Toggle thumb, button press (scale 0.98) |
| Status | `power2.out` | 260ms | Connection dot colour and halo |
| Atmosphere | linear (rAF) | continuous | Galaxy rotation, snow drift |

Reduced motion means no transforms or parallax. Opacity-only cross-fades are capped at
160ms. The galaxy renders one still frame and the snow is not drawn.

## Signature elements

* **ASCII galaxy.** A rotating spiral built from `.,:;+=*#%@`. The welcome screen shows it
  full-bleed. The dashboard shows it as a dimmed backdrop (opacity 0.35–0.55), masked away
  from content. It renders through canvas, pauses when hidden, and caps its frame rate.
* **Snowfall.** Three depth layers, a few dozen to a couple of hundred flakes depending on
  viewport area, gentle sinusoidal drift, and occasionally a faintly glowing flake. It
  never renders above content.
* **Orbit indicator.** The active navigation item has a 2px vertical bar filled with the
  nebula gradient, which glides between items. It replaces the generic highlighted
  sidebar row.

## Don'ts

Random gradients · neon outlines · glow on more than one element per region · emoji as
icons · oversized rounded cards · giant headings · decorative icons that carry no
meaning · placeholder data · animating everything on hover · global smooth-scroll hijacking.
