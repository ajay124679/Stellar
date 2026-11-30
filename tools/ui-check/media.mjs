#!/usr/bin/env node
// Screenshots of the control panel for the README (docs/media/panel-*.png).
//
//   cargo build -p stellar-cli && node tools/ui-check/media.mjs
//
// The same stand-in Steam as panel-check.mjs, without the fake update, so the
// pictures show the panel as people see it. Converting to .webp is left to
// whatever tool you have (`cwebp`, or Pillow: Image.save(..., 'WEBP')).

import { createServer } from 'node:http';
import { spawn } from 'node:child_process';
import { mkdtempSync, mkdirSync, cpSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');
const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const bin = join(root, 'target', 'debug', process.platform === 'win32' ? 'stellar.exe' : 'stellar');
const out = join(root, 'artifacts', 'media');
mkdirSync(out, { recursive: true });

const pages = { Steam: 'Library', 'Friends List': 'Friends', 'Steam Big Picture Mode': 'Big Picture' };
const fixture = createServer((req, res) => {
  const title = decodeURIComponent(req.url.slice(1)) || 'Steam';
  res.writeHead(200, { 'content-type': 'text/html' });
  res.end(`<!doctype html><title>${title}</title><body style="margin:0;background:#1b2838;color:#c7d5e0;font:14px Arial">${pages[title] || title}</body>`);
}).listen(0, '127.0.0.1');
await new Promise((r) => fixture.once('listening', r));
const origin = `http://127.0.0.1:${fixture.address().port}`;

const cdpPort = 20000 + Math.floor(Math.random() * 20000);
const steam = await chromium.launch({ args: [`--remote-debugging-port=${cdpPort}`, '--user-agent=Mozilla/5.0 Chrome/126 Valve Steam Client'] });
const steamCtx = await steam.newContext();
for (const t of Object.keys(pages)) await (await steamCtx.newPage()).goto(`${origin}/${encodeURIComponent(t)}`);

const home = mkdtempSync(join(tmpdir(), 'stellar-media-'));
cpSync(join(root, 'examples', 'themes'), join(home, 'themes'), { recursive: true });
cpSync(join(root, 'examples', 'plugins'), join(home, 'plugins'), { recursive: true });
writeFileSync(join(home, 'config.toml'), 'enabled = ["theme:spacetheme-for-steam", "plugin:session-clock", "plugin:command-palette", "plugin:faceit-stats"]\n');
writeFileSync(join(home, 'steam-profile.toml'), `name = "media"\nloopback_origins = ["${origin}", "about:blank"]\n[[rules]]\nkind = "main-window"\ntitle = { equals = "Steam" }\n[[rules]]\nkind = "friends-list"\ntitle = { equals = "Friends List" }\n[[rules]]\nkind = "big-picture"\ntitle = { equals = "Steam Big Picture Mode" }\n`);

const daemon = spawn(bin, ['--color', 'never', '--endpoint', `127.0.0.1:${cdpPort}`, 'run', '--panel'], { env: { ...process.env, STELLAR_HOME: home, STELLAR_NO_UPDATE_CHECK: '1' } });
const url = await new Promise((resolve, reject) => {
  let buf = '';
  const t = setTimeout(() => reject(new Error('no panel URL:\n' + buf)), 20000);
  daemon.stdout.on('data', (d) => { buf += d; const m = /panel\s+(http:\/\/\S+)/.exec(buf); if (m) { clearTimeout(t); resolve(m[1]); } });
});

const browser = await chromium.launch();
try {
  const shoot = async (opts, file) => {
    const page = await browser.newPage(opts);
    await page.goto(url);
    await page.waitForSelector('#boot[hidden]', { state: 'attached', timeout: 15000 });
    await page.waitForFunction(() => document.querySelector('#link')?.dataset.state === 'connected', null, { timeout: 15000 });
    // The galaxy settles and the reveal animations finish.
    await page.waitForTimeout(4000);
    await page.mouse.move(2, (opts.viewport.height / 2) | 0);
    await page.screenshot({ path: join(out, file) });
    console.log('wrote', join(out, file));
  };
  await shoot({ viewport: { width: 1440, height: 900 } }, 'panel-overview.png');
  await shoot({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true }, 'panel-phone.png');
} finally {
  await browser.close();
  daemon.kill('SIGTERM');
  await new Promise((r) => daemon.once('exit', r));
  await steam.close();
  fixture.close();
  rmSync(home, { recursive: true, force: true });
}
