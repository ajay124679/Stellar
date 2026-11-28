// Snowfall: three depth layers of drifting flakes on one canvas.
//
// Budget-conscious by design: particle count scales with viewport area and is
// capped; sprites are pre-rendered once; the loop runs at ≤ 40 fps, stops
// when the tab is hidden, and never starts under reduced motion. The canvas
// has `pointer-events: none` in CSS, so it can never block interaction.

const LAYERS = [
  // far: tiny, slow, faint · mid · near: larger, faster, rarer
  { share: 0.55, r: [0.5, 1.1], vy: [6, 12], drift: [4, 10], alpha: [0.18, 0.38] },
  { share: 0.32, r: [1.0, 1.7], vy: [12, 22], drift: [8, 18], alpha: [0.28, 0.55] },
  { share: 0.13, r: [1.6, 2.6], vy: [22, 36], drift: [14, 26], alpha: [0.35, 0.7] },
];
const rand = (a, b) => a + Math.random() * (b - a);

export class Snow {
  constructor(canvas, opts = {}) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.opts = Object.assign({ density: 1, maxFlakes: 220, minFlakes: 36, fps: 40, glowChance: 0.025 }, opts);
    this.flakes = [];
    this.running = false;
    this.wind = 0;
    this._tick = this._tick.bind(this);
    this.sprites = this._sprites();
    this.resize();
    this._ro = new ResizeObserver(() => this.resize());
    this._ro.observe(canvas);
  }

  _sprites() {
    const mk = (radius, glow) => {
      const size = Math.ceil((radius + (glow ? 6 : 1)) * 2 * 2);
      const c = document.createElement('canvas');
      c.width = c.height = size;
      const g = c.getContext('2d');
      const grad = g.createRadialGradient(size / 2, size / 2, 0, size / 2, size / 2, size / 2);
      if (glow) {
        grad.addColorStop(0, 'rgba(238,243,251,1)');
        grad.addColorStop(0.18, 'rgba(205,238,255,0.75)');
        grad.addColorStop(0.5, 'rgba(159,216,255,0.16)');
        grad.addColorStop(1, 'rgba(159,216,255,0)');
      } else {
        grad.addColorStop(0, 'rgba(238,243,251,1)');
        grad.addColorStop(0.55, 'rgba(238,243,251,0.6)');
        grad.addColorStop(1, 'rgba(238,243,251,0)');
      }
      g.fillStyle = grad;
      g.fillRect(0, 0, size, size);
      return c;
    };
    return { plain: mk(2, false), glow: mk(2, true) };
  }

  resize() {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = this.canvas.clientWidth, h = this.canvas.clientHeight;
    this.dpr = dpr; this.w = w; this.h = h;
    this.canvas.width = Math.round(w * dpr);
    this.canvas.height = Math.round(h * dpr);
    const target = Math.round(Math.min(this.opts.maxFlakes, Math.max(this.opts.minFlakes, (w * h) / 9000)) * this.opts.density);
    while (this.flakes.length < target) this.flakes.push(this._spawn(true));
    this.flakes.length = target;
  }

  _spawn(anywhere) {
    const roll = Math.random();
    let acc = 0, layer = LAYERS[0], li = 0;
    for (let i = 0; i < LAYERS.length; i++) { acc += LAYERS[i].share; if (roll <= acc) { layer = LAYERS[i]; li = i; break; } }
    return {
      x: Math.random() * this.w,
      y: anywhere ? Math.random() * this.h : -8,
      r: rand(...layer.r),
      vy: rand(...layer.vy),
      drift: rand(...layer.drift),
      freq: rand(0.15, 0.45),
      phase: Math.random() * Math.PI * 2,
      alpha: rand(...layer.alpha),
      glow: Math.random() < this.opts.glowChance && li > 0,
      layer: li,
    };
  }

  start() {
    if (this.running) return;
    this.running = true;
    this._last = performance.now();
    this._t = 0;
    requestAnimationFrame(this._tick);
  }

  stop() {
    this.running = false;
    this.ctx.clearRect(0, 0, this.canvas.width, this.canvas.height);
  }

  _tick(now) {
    if (!this.running) return;
    requestAnimationFrame(this._tick);
    if (now - this._last < 1000 / this.opts.fps - 1) return;
    const dt = Math.min(0.1, (now - this._last) / 1000);
    this._last = now;
    if (document.hidden) return;
    this._t += dt;
    const { ctx, dpr, sprites } = this;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, this.w, this.h);
    for (const f of this.flakes) {
      f.y += f.vy * dt;
      f.x += (Math.sin(this._t * f.freq * 2 * Math.PI + f.phase) * f.drift + this.wind * (f.layer + 1)) * dt;
      if (f.y > this.h + 8) Object.assign(f, this._spawn(false));
      if (f.x < -8) f.x += this.w + 16; else if (f.x > this.w + 8) f.x -= this.w + 16;
      const size = f.glow ? f.r * 7 : f.r * 2.2;
      ctx.globalAlpha = f.alpha * (f.glow ? 0.9 : 1);
      ctx.drawImage(f.glow ? sprites.glow : sprites.plain, f.x - size / 2, f.y - size / 2, size, size);
    }
    ctx.globalAlpha = 1;
  }

  destroy() {
    this.stop();
    this._ro.disconnect();
  }
}
