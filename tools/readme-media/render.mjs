// Renders the README media from hero.html with the panel's own galaxy and
// snow code: docs/media/hero.webp (still) and docs/media/hero-animated.webp.
//
//   node tools/readme-media/render.mjs        (needs Playwright and ffmpeg with libwebp)
import { createServer } from 'node:http';
import { readFile, mkdtemp, rm } from 'node:fs/promises';
import { execFileSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../..');
const out = path.join(root, 'docs/media');
const types = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.woff2': 'font/woff2', '.sgal': 'application/octet-stream' };

const server = createServer(async (req, res) => {
  const file = path.join(root, decodeURIComponent(new URL(req.url, 'http://x').pathname));
  if (!file.startsWith(root)) { res.writeHead(403).end(); return; }
  try { res.writeHead(200, { 'content-type': types[path.extname(file)] || 'application/octet-stream' }).end(await readFile(file)); }
  catch { res.writeHead(404).end(); }
}).listen(0, '127.0.0.1');
await new Promise((r) => server.once('listening', r));
const url = `http://127.0.0.1:${server.address().port}/tools/readme-media/hero.html`;

const W = 1280, H = 440, FPS = 15, SECONDS = 4;
const browser = await chromium.launch();
try {
  // Still, at 2x for sharp text.
  const still = await browser.newPage({ viewport: { width: W, height: H }, deviceScaleFactor: 2 });
  await still.clock.install();
  await still.goto(url);
  await still.clock.runFor(1500);
  await still.waitForFunction(() => window.__ready);
  await still.clock.runFor(2500);
  await still.screenshot({ path: path.join(out, 'hero.png') });
  execFileSync('ffmpeg', ['-v', 'error', '-y', '-i', path.join(out, 'hero.png'), '-c:v', 'libwebp', '-quality', '88', path.join(out, 'hero.webp')]);
  await rm(path.join(out, 'hero.png'));

  // Animation: drive time with Playwright's fake clock so every frame is exactly 1/FPS apart.
  const tmp = await mkdtemp(path.join(tmpdir(), 'stellar-hero-'));
  const anim = await browser.newPage({ viewport: { width: W, height: H }, deviceScaleFactor: 1 });
  await anim.clock.install();
  await anim.goto(url);
  await anim.clock.runFor(1500);
  await anim.waitForFunction(() => window.__ready);
  await anim.clock.runFor(3000);
  for (let i = 0; i < FPS * SECONDS; i++) {
    await anim.clock.runFor(1000 / FPS);
    await anim.screenshot({ path: path.join(tmp, `f${String(i).padStart(3, '0')}.png`) });
  }
  execFileSync('ffmpeg', ['-v', 'error', '-y', '-framerate', String(FPS), '-i', path.join(tmp, 'f%03d.png'),
    '-c:v', 'libwebp_anim', '-quality', '72', '-loop', '0', '-compression_level', '6', path.join(out, 'hero-animated.webp')]);
  await rm(tmp, { recursive: true });
} finally {
  await browser.close();
  server.close();
}
console.log('wrote docs/media/hero.webp and docs/media/hero-animated.webp');
