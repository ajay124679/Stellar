# Third-party assets

| File | Project | Version | License |
|---|---|---|---|
| `gsap.min.js` | [GSAP](https://gsap.com) | 3.13.0 | GSAP Standard "no charge" license, https://gsap.com/standard-license (free, including commercial use) |
| `lenis.min.js`, `lenis.css` | [Lenis](https://github.com/darkroomengineering/lenis) | 1.3.4 | MIT |
| `../fonts/Geist-Variable.woff2`, `../fonts/GeistMono-Variable.woff2` | [Geist](https://github.com/vercel/geist-font) | 1.4.2 (npm `geist`) | SIL Open Font License 1.1 (`../fonts/OFL.txt`) |

These are vendored rather than fetched from a CDN so that the panel works offline and its
Content-Security-Policy can forbid every remote origin.
