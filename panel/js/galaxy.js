// ASCII galaxy renderer for the control panel.
//
// Renders the model exported by tools/galaxy/galaxy.py (.sgal) with the same
// algorithm as the Python reference: differential rotation → tilt → roll →
// perspective → per-cell light accumulation → dust absorption → tone map →
// density ramp. All tunables come from the file, so Python stays the single
// source of truth and no Python runs at runtime.

const FIELD = 7;
const DUST = 6;

export async function loadModel(url) {
  const buf = await (await fetch(url)).arrayBuffer();
  const dv = new DataView(buf);
  const magic = String.fromCharCode(...new Uint8Array(buf, 0, 4));
  if (magic !== 'SGAL') throw new Error('not a galaxy model');
  const version = dv.getUint16(4, true);
  if (version !== 1) throw new Error('unsupported galaxy model version ' + version);
  const count = dv.getUint32(6, true);
  const jlen = dv.getUint32(10, true);
  const params = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 14, jlen)));
  let off = 14 + jlen;
  const u16 = () => { const a = new Uint16Array(count); for (let i = 0; i < count; i++) a[i] = dv.getUint16(off + i * 2, true); off += count * 2; return a; };
  const i16 = () => { const a = new Int16Array(count); for (let i = 0; i < count; i++) a[i] = dv.getInt16(off + i * 2, true); off += count * 2; return a; };
  const u8 = () => { const a = new Uint8Array(buf.slice(off, off + count)); off += count; return a; };
  const rq = u16(), tq = u16(), zq = i16(), bq = u8(), cls = u8(), ph = u8();

  // Split into galaxy stars and screen-space field stars, dequantised.
  let ng = 0;
  for (let i = 0; i < count; i++) if (cls[i] !== FIELD) ng++;
  const g = { r: new Float32Array(ng), theta: new Float32Array(ng), z: new Float32Array(ng), b: new Float32Array(ng), cls: new Uint8Array(ng), phase: new Float32Array(ng), omega: new Float32Array(ng) };
  const f = { u: new Float32Array(count - ng), v: new Float32Array(count - ng), b: new Float32Array(count - ng), phase: new Float32Array(count - ng) };
  const v0 = 2 * Math.PI / params.period_s;
  const norm = 1 - Math.exp(-1 / params.core_radius);
  for (let i = 0, gi = 0, fi = 0; i < count; i++) {
    if (cls[i] === FIELD) {
      f.u[fi] = rq[i] / 65535; f.v[fi] = tq[i] / 65535; f.b[fi] = bq[i] / 255; f.phase[fi] = ph[i] / 255; fi++;
    } else {
      const r = rq[i] / 65535 * 1.6;
      g.r[gi] = r; g.theta[gi] = tq[i] / 65535 * 2 * Math.PI; g.z[gi] = zq[i] / 32767 * 1.2;
      g.b[gi] = bq[i] / 255; g.cls[gi] = cls[i]; g.phase[gi] = ph[i] / 255;
      // Flat rotation curve, as in galaxy.py `omega()`.
      const v = v0 * (1 - Math.exp(-Math.max(r, 1e-3) / params.core_radius)) / norm;
      g.omega[gi] = v / Math.max(r, 0.03);
      gi++;
    }
  }
  return { params, g, f };
}

/** Two passes of a separable 3-tap box blur over an RGBA grid, in place. */
function boxBlur(px, w, h, tmp) {
  for (let pass = 0; pass < 2; pass++) {
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const o = (y * w + x) * 4, l = x > 0 ? o - 4 : o, r = x < w - 1 ? o + 4 : o;
        for (let c = 0; c < 4; c++) tmp[o + c] = (px[l + c] + px[o + c] + px[r + c]) / 3;
      }
    }
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const o = (y * w + x) * 4, u = y > 0 ? o - w * 4 : o, d = y < h - 1 ? o + w * 4 : o;
        for (let c = 0; c < 4; c++) px[o + c] = (tmp[u + c] + tmp[o + c] + tmp[d + c]) / 3;
      }
    }
  }
}

export class GalaxyRenderer {
  /**
   * @param {HTMLCanvasElement} canvas
   * @param {object} model from loadModel()
   * @param {object} opts { cell (px), fps, centerX, centerY, scale, still }
   */
  constructor(canvas, model, opts = {}) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d', { alpha: true });
    this.model = model;
    this.p = model.params;
    this.opts = Object.assign({ cell: 13, fps: 30, centerX: 0.5, centerY: 0.5, scale: 1, still: false, time: 18, glowCanvas: null, budget: 0.3 }, opts);
    // Bloom lives in its own tiny canvas that CSS scales up, so the
    // compositor (not the main thread) does the full-size work.
    this.glowCanvas = this.opts.glowCanvas;
    this.drawMs = 8;
    this.fieldCanvas = document.createElement('canvas');
    this.fieldAt = -1;
    this.t = this.opts.time;
    this.running = false;
    this.visible = true;
    this.atlas = new Map();
    this.glowSmall = document.createElement('canvas');
    this.glowTiny = document.createElement('canvas');
    this._frame = this._frame.bind(this);
    this.resize();
    this._ro = new ResizeObserver(() => { this.resize(); if (!this.running) this.draw(); });
    this._ro.observe(canvas);
    this._io = new IntersectionObserver(([e]) => { this.visible = e.isIntersecting; });
    this._io.observe(canvas);
    this._onVis = () => { if (!document.hidden && this.running) this._last = performance.now(); };
    document.addEventListener('visibilitychange', this._onVis);
  }

  resize() {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = Math.max(1, this.canvas.clientWidth);
    const h = Math.max(1, this.canvas.clientHeight);
    this.dpr = dpr;
    this.canvas.width = Math.round(w * dpr);
    this.canvas.height = Math.round(h * dpr);
    this.cellH = this.opts.cell;
    this.cellW = Math.round(this.opts.cell * 0.62 * 100) / 100;
    this.cols = Math.max(8, Math.floor(w / this.cellW));
    this.rows = Math.max(6, Math.floor(h / this.cellH));
    const n = this.cols * this.rows;
    this.lum = new Float32Array(n); this.cr = new Float32Array(n); this.cg = new Float32Array(n); this.cb = new Float32Array(n); this.dust = new Float32Array(n);
    this.glowSmall.width = this.cols; this.glowSmall.height = this.rows;
    if (this.glowCanvas) { this.glowCanvas.width = this.cols; this.glowCanvas.height = this.rows; }
    this.fieldCanvas.width = this.canvas.width; this.fieldCanvas.height = this.canvas.height;
    this.fieldAt = -1;
    this.glowTiny.width = Math.max(1, Math.ceil(this.cols / 4)); this.glowTiny.height = Math.max(1, Math.ceil(this.rows / 4));
    this.glowData = this.glowSmall.getContext('2d').createImageData(this.cols, this.rows);
    this.blurTmp = null;
    this.atlas.clear();
    this.atlasCanvas = null;
  }

  /** Lazily rasterised glyph sprites keyed by char + quantised colour. */
  glyph(ch, r, g, b) {
    const key = ch + (r << 16 | g << 8 | b);
    let s = this.atlas.get(key);
    if (s) return s;
    const gw = Math.ceil(this.cellW * this.dpr) + 2, gh = Math.ceil(this.cellH * this.dpr) + 2;
    if (!this.atlasCanvas || this.atlasX + gw > this.atlasCanvas.width && this.atlasY + 2 * gh > this.atlasCanvas.height) {
      this.atlasCanvas = document.createElement('canvas');
      this.atlasCanvas.width = 2048; this.atlasCanvas.height = 2048;
      this.atlasCtx = this.atlasCanvas.getContext('2d');
      this.atlasCtx.textBaseline = 'middle'; this.atlasCtx.textAlign = 'center';
      this.atlasCtx.font = `600 ${Math.round(this.cellH * 0.86 * this.dpr)}px "Geist Mono", ui-monospace, Menlo, Consolas, monospace`;
      this.atlasX = 0; this.atlasY = 0;
    }
    if (this.atlasX + gw > this.atlasCanvas.width) { this.atlasX = 0; this.atlasY += gh; }
    const c = this.atlasCtx;
    c.fillStyle = `rgb(${r},${g},${b})`;
    c.fillText(ch, this.atlasX + gw / 2, this.atlasY + gh / 2);
    s = { canvas: this.atlasCanvas, x: this.atlasX, y: this.atlasY, w: gw, h: gh };
    this.atlasX += gw;
    this.atlas.set(key, s);
    return s;
  }

  /** Rasterise and draw the frame for the current time. */
  draw() {
    const { p, model: { g, f } } = this;
    const { cols, rows, cellW, cellH, lum, cr, cg, cb, dust } = this;
    lum.fill(0); cr.fill(0); cg.fill(0); cb.fill(0); dust.fill(0);
    const W = cols * cellW, H = rows * cellH;
    const t = this.t;
    const inc = p.inclination_deg * Math.PI / 180, roll = p.roll_deg * Math.PI / 180;
    const ci = Math.cos(inc), si = Math.sin(inc), cr0 = Math.cos(roll), sr0 = Math.sin(roll);
    const D = p.camera_distance;
    const size = Math.min(W, H) * p.scale * this.opts.scale;
    const cx = W * this.opts.centerX, cy = H * this.opts.centerY;
    const pal = p.palette;
    const tw = p.twinkle;

    for (let i = 0, n = g.r.length; i < n; i++) {
      const r = g.r[i], ang = g.theta[i] + g.omega[i] * t, z = g.z[i];
      const x = r * Math.cos(ang), y = r * Math.sin(ang);
      const y2 = y * ci - z * si;
      const depth = y * si + z * ci;
      const xr = x * cr0 - y2 * sr0, yr = x * sr0 + y2 * cr0;
      const k = D / (D - depth);
      const col = ((cx + xr * k * size) / cellW) | 0;
      const row = ((cy + yr * k * size) / cellH) | 0;
      if (col < 0 || col >= cols || row < 0 || row >= rows) continue;
      const idx = row * cols + col;
      const ph = g.phase[i];
      const twinkle = 1 + tw * Math.sin(t * (1.3 + 2.1 * ph) + ph * 6.283);
      const nearer = 0.75 + 0.25 * Math.min(1, Math.max(0, (depth + 1) / 2));
      const w = g.b[i] * twinkle * nearer;
      const c = g.cls[i];
      if (c === DUST) { dust[idx] += w; continue; }
      lum[idx] += w;
      const rgb = pal[c];
      cr[idx] += rgb[0] * w; cg[idx] += rgb[1] * w; cb[idx] += rgb[2] * w;
    }
    const ctx = this.ctx, dpr = this.dpr;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
    // Background field: slow twinkle, so it is re-rendered twice a second
    // into its own layer and composited with a single blit.
    if (this.fieldAt < 0 || Math.abs(t - this.fieldAt) > 0.5) this.drawField(t);
    ctx.drawImage(this.fieldCanvas, 0, 0);
    const ramp = p.ramp, last = ramp.length - 1;
    const gd = this.glowData.data;
    const exposure = p.exposure, gamma = p.gamma, ds = p.dust_strength;
    for (let idx = 0, n = cols * rows; idx < n; idx++) {
      let L = lum[idx];
      const o = idx * 4;
      if (L <= 0) { gd[o + 3] = 0; continue; }
      const inv = 1 / L;
      L *= 1 - Math.min(0.85, dust[idx] * ds);
      const tone = Math.pow(1 - Math.exp(-L * exposure), gamma);
      const k = 0.35 + 0.65 * tone;
      const r = Math.min(255, cr[idx] * inv * k), gg = Math.min(255, cg[idx] * inv * k), b = Math.min(255, cb[idx] * inv * k);
      gd[o] = r; gd[o + 1] = gg; gd[o + 2] = b; gd[o + 3] = Math.min(255, tone * 255);
      const ci2 = (tone * last + 0.5) | 0;
      if (ci2 <= 0) continue;
      // 16 levels per channel keeps the atlas small with no visible banding.
      const s = this.glyph(ramp[ci2], (r >> 4) << 4, (gg >> 4) << 4, (b >> 4) << 4);
      const col = idx % cols, row = (idx / cols) | 0;
      ctx.drawImage(s.canvas, s.x, s.y, s.w, s.h, (col * cellW) * dpr - 1, (row * cellH) * dpr - 1, s.w, s.h);
    }

    // Bloom: blur the low-resolution light grid on the CPU (a few thousand
    // cells) and hand it to a separate canvas that CSS scales up with
    // bilinear filtering. No full-size drawing happens on the main thread.
    boxBlur(gd, cols, rows, this.blurTmp || (this.blurTmp = new Float32Array(gd.length)));
    if (this.glowCanvas) this.glowCanvas.getContext('2d').putImageData(this.glowData, 0, 0);
  }

  drawField(t) {
    const { f } = this.model, { cols, rows, cellW, cellH, dpr } = this;
    const fc = this.fieldCanvas.getContext('2d');
    fc.setTransform(1, 0, 0, 1, 0, 0);
    fc.clearRect(0, 0, this.fieldCanvas.width, this.fieldCanvas.height);
    const fr = this.p.palette[FIELD], ramp = this.p.ramp, last = ramp.length - 1;
    for (let i = 0, n = f.u.length; i < n; i++) {
      const w = f.b[i] * (0.6 + 0.4 * Math.sin(t * 0.9 + f.phase[i] * 6.283));
      const tone = Math.pow(1 - Math.exp(-w * this.p.exposure), this.p.gamma);
      const ci = (tone * last + 0.5) | 0;
      if (ci <= 0) continue;
      const k = 0.35 + 0.65 * tone;
      const s = this.glyph(ramp[ci], ((fr[0] * k) >> 4) << 4, ((fr[1] * k) >> 4) << 4, ((fr[2] * k) >> 4) << 4);
      const col = Math.min(cols - 1, (f.u[i] * cols) | 0), row = Math.min(rows - 1, (f.v[i] * rows) | 0);
      fc.drawImage(s.canvas, s.x, s.y, s.w, s.h, col * cellW * dpr - 1, row * cellH * dpr - 1, s.w, s.h);
    }
    this.fieldAt = t;
  }

  start() {
    if (this.running) return;
    this.running = true;
    this._last = performance.now();
    if (this.opts.still) { this.draw(); this.running = false; return; }
    requestAnimationFrame(this._frame);
  }

  stop() { this.running = false; }

  _frame(now) {
    if (!this.running) return;
    requestAnimationFrame(this._frame);
    // Adaptive pacing: never spend more than `budget` of the main thread on
    // the galaxy. Fast machines get `fps`; slow ones get fewer, still-smooth
    // frames instead of a janky UI.
    const minDt = Math.max(1000 / this.opts.fps, this.drawMs / this.opts.budget);
    if (now - this._last < minDt - 1) return;
    const dt = Math.min(0.25, (now - this._last) / 1000);
    this._last = now;
    if (document.hidden || !this.visible) return;
    this.t += dt;
    const a = performance.now();
    this.draw();
    this.drawMs = this.drawMs * 0.85 + (performance.now() - a) * 0.15;
  }

  /** Smoothly adjustable presentation (driven by GSAP on route changes). */
  set centerX(v) { this.opts.centerX = v; if (!this.running) this.draw(); }
  get centerX() { return this.opts.centerX; }
  set scale(v) { this.opts.scale = v; if (!this.running) this.draw(); }
  get centerY() { return this.opts.centerY; }
  set centerY(v) { this.opts.centerY = v; if (!this.running) this.draw(); }
  get scale() { return this.opts.scale; }

  destroy() {
    this.stop();
    this._ro.disconnect();
    this._io.disconnect();
    document.removeEventListener('visibilitychange', this._onVis);
  }
}
