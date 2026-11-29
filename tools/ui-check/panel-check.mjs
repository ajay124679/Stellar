#!/usr/bin/env node
// End-to-end check of the control panel against a stand-in Steam.
//
//   cargo build -p stellar-cli && node tools/ui-check/panel-check.mjs
//
// Starts fixture "Steam windows", a headless Chromium exposing them over
// CDP, and the real `stellar run --panel` binary with the example packages.
// Then it drives the panel the way a person would and asserts on what is
// rendered: navigation, toggles, the grant flow, phone layout, reduced
// motion, and an empty console. Screenshots go to artifacts/ui/.
//
// Requires Playwright (`npm i -g playwright` or a local install).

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
const out = join(root, 'artifacts', 'ui');
mkdirSync(out, { recursive: true });

let failures = 0;
const check = (ok, what) => { console.log(`${ok ? '✓' : '✕'} ${what}`); if (!ok) failures++; };

// 1. Fixture Steam windows.
const pages = { Steam: 'Library', 'Friends List': 'Friends', 'Steam Big Picture Mode': 'Big Picture' };
const fixture = createServer((req, res) => {
  const title = decodeURIComponent(req.url.slice(1)) || 'Steam';
  res.writeHead(200, { 'content-type': 'text/html' });
  res.end(`<!doctype html><title>${title}</title><body style="margin:0;background:#1b2838;color:#c7d5e0;font:14px Arial"><div style="padding:20px">${pages[title] || title}</div>`);
}).listen(0, '127.0.0.1');
await new Promise((r) => fixture.once('listening', r));
const origin = `http://127.0.0.1:${fixture.address().port}`;

// 2. Stand-in Steam: Chromium with a Steam user agent and remote debugging.
const cdpPort = 20000 + Math.floor(Math.random() * 20000);
const steam = await chromium.launch({ args: [`--remote-debugging-port=${cdpPort}`, '--user-agent=Mozilla/5.0 Chrome/126 Valve Steam Client'] });
const steamCtx = await steam.newContext();
for (const t of Object.keys(pages)) await (await steamCtx.newPage()).goto(`${origin}/${encodeURIComponent(t)}`);

// 3. Stellar home with the examples and a profile treating the fixture as Steam.
const home = mkdtempSync(join(tmpdir(), 'stellar-ui-'));
cpSync(join(root, 'examples', 'themes'), join(home, 'themes'), { recursive: true });
cpSync(join(root, 'examples', 'plugins'), join(home, 'plugins'), { recursive: true });
mkdirSync(join(home, 'plugins', 'account-badge'), { recursive: true });
writeFileSync(join(home, 'plugins', 'account-badge', 'stellar.toml'), 'manifest = 1\nid = "account-badge"\nkind = "plugin"\nname = "Account Badge"\nversion = "0.2.0"\ndescription = "Reads the session cookie."\npermissions = ["dom-write", "cookies"]\n[[inject]]\ntargets = ["main-window"]\njs = ["badge.js"]\n');
writeFileSync(join(home, 'plugins', 'account-badge', 'badge.js'), 'void document.cookie;\n');
writeFileSync(join(home, 'config.toml'), 'enabled = ["theme:glacier", "plugin:session-clock", "plugin:account-badge"]\n');
writeFileSync(join(home, 'steam-profile.toml'), `name = "ui-check"\nloopback_origins = ["${origin}", "about:blank"]\n[[rules]]\nkind = "main-window"\ntitle = { equals = "Steam" }\n[[rules]]\nkind = "friends-list"\ntitle = { equals = "Friends List" }\n[[rules]]\nkind = "big-picture"\ntitle = { equals = "Steam Big Picture Mode" }\n`);

// 4. The real daemon.
const daemon = spawn(bin, ['--color', 'never', '--endpoint', `127.0.0.1:${cdpPort}`, 'run', '--panel'], { env: { ...process.env, STELLAR_HOME: home } });
const url = await new Promise((resolve, reject) => {
  let buf = '';
  const t = setTimeout(() => reject(new Error('daemon did not print a panel URL:\n' + buf)), 20000);
  daemon.stdout.on('data', (d) => { buf += d; const m = /panel\s+(http:\/\/\S+)/.exec(buf); if (m) { clearTimeout(t); resolve(m[1]); } });
  daemon.on('exit', (c) => reject(new Error('daemon exited ' + c + '\n' + buf)));
});

const browser = await chromium.launch();
try {
  const errors = [];
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto(url);
  await page.waitForSelector('#boot[hidden]', { state: 'attached', timeout: 15000 });
  await page.waitForFunction(() => document.querySelector('#link')?.dataset.state === 'connected', null, { timeout: 15000 });
  check(true, 'panel boots and reports a live Steam link');
  check(!/token=/.test(await page.evaluate(() => location.href)), 'token is scrubbed from the address bar');
  check((await page.locator('[data-view="overview"] .row').count()) >= 3, 'overview lists the open Steam windows');
  await page.mouse.move(720, 890);
  await page.screenshot({ path: join(out, 'overview.png') });

  for (const r of ['library', 'trust', 'activity', 'system', 'overview']) {
    await page.click(`.nav a[data-route="${r}"]`);
    await page.waitForFunction((r) => !document.querySelector(`[data-view="${r}"]`).hidden && document.querySelector(`.nav a[data-route="${r}"]`).getAttribute('aria-current') === 'page', r);
  }
  check(true, 'every route renders and marks its nav item current');

  await page.click('.nav a[data-route="library"]');
  const sw = page.locator('.pkg[data-id="theme:glacier"] .switch');
  await sw.click();
  await page.waitForFunction(() => document.querySelector('.pkg[data-id="theme:glacier"] .switch').getAttribute('aria-checked') === 'false');
  await sw.click();
  await page.waitForFunction(() => document.querySelector('.pkg[data-id="theme:glacier"] .chip[data-state="active"]'));
  check(true, 'theme toggles off and on through the daemon');

  await page.click('.nav a[data-route="trust"]');
  await page.click('[data-view="trust"] .pending-row button');
  await page.fill('#confirm', 'nope');
  check(await page.locator('.modal .btn-primary').isDisabled(), 'grant stays disabled until the plugin id is typed');
  await page.fill('#confirm', 'account-badge');
  await page.screenshot({ path: join(out, 'grant.png') });
  await page.click('.modal .btn-primary');
  await page.waitForFunction(() => !document.querySelector('[data-view="trust"] .pending-row'));
  check(true, 'sensitive grant unblocks the plugin');
  check(!(await page.locator('.modal').innerText()).includes('[object'), 'modal renders text, not object placeholders');

  await page.click('.nav a[data-route="activity"]');
  check((await page.locator('.log li').count()) > 0, 'activity shows host events');

  const phone = await browser.newPage({ viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true });
  phone.on('pageerror', (e) => errors.push('phone: ' + e.message));
  await phone.goto(url);
  await phone.waitForSelector('#boot[hidden]', { state: 'attached', timeout: 15000 });
  check(!(await phone.evaluate(() => document.documentElement.scrollWidth > innerWidth)), 'no horizontal scroll at 390px');
  await phone.screenshot({ path: join(out, 'phone.png') });
  const stray = await phone.evaluate(() => [...document.querySelectorAll('main *')]
    .filter((el) => [...el.childNodes].some((n) => n.nodeType === 3 && /^(null|undefined)$/.test(n.textContent.trim())))
    .map((el) => el.outerHTML.slice(0, 120)));
  check(stray.length === 0, `no stray null/undefined text${stray.length ? ': ' + stray.join(' | ') : ''}`);

  // In a browser the window controls don't exist.
  check(await page.locator('.window-controls').isHidden(), 'browser: no window controls');

  // The desktop app (WebView2), simulated: the same marker the app sets, and a
  // message channel that records the window commands the panel sends.
  const desk = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  desk.on('pageerror', (e) => errors.push('desktop: ' + e.message));
  await desk.addInitScript(() => {
    window.__stellarShell = 'desktop';
    window.__sent = [];
    window.ipc = { postMessage: (m) => window.__sent.push(m) };
  });
  await desk.goto(url);
  await desk.waitForSelector('#boot[hidden]', { state: 'attached', timeout: 15000 });
  const sent = () => desk.evaluate(() => window.__sent.splice(0));
  check((await sent()).includes('win:hello') && await desk.locator('.window-controls').isVisible(), 'desktop: title bar shows window controls');
  await desk.locator('[data-win="minimize"]').click();
  await desk.locator('[data-win="maximize"]').click();
  await desk.locator('[data-win="close"]').click();
  check(JSON.stringify(await sent()) === '["win:minimize","win:maximize","win:close"]', 'desktop: buttons send minimize, maximize, close');
  const crumb = await desk.locator('.crumb').boundingBox();
  await desk.mouse.move(crumb.x + crumb.width + 60, crumb.y + 4);
  await desk.mouse.down(); await desk.mouse.up();
  await desk.waitForTimeout(700); // so the double-click below isn't counted as a triple
  await desk.mouse.dblclick(crumb.x + crumb.width + 60, crumb.y + 4);
  await desk.locator('.nav a[data-route="library"]').click();
  const drags = (await sent()).join(', ');
  check(drags === 'win:drag, win:drag, win:maximize', `desktop: dragging the bar moves the window, double-click maximizes, links don't drag (${drags})`);
  await desk.mouse.move(640, 1); await desk.mouse.down(); await desk.mouse.up();
  check((await sent()).includes('win:resize:n'), 'desktop: the top edge resizes');
  await desk.evaluate(() => window.__stellarShellState({ maximized: true, focused: true }));
  const maxState = await desk.evaluate(() => ({ href: document.querySelector('[data-win="maximize"] use').getAttribute('href'), label: document.querySelector('[data-win="maximize"]').getAttribute('aria-label'), edges: getComputedStyle(document.querySelector('.resize-edges')).display }));
  check(maxState.href === '#i-win-restore' && maxState.label === 'Restore' && maxState.edges === 'none', 'desktop: maximized shows the restore icon and drops the resize edge');
  await desk.evaluate(() => window.__stellarShellState({ maximized: false, focused: true }));
  await desk.locator('.nav a[data-route="overview"]').click();
  await desk.waitForTimeout(900);
  await desk.locator('[data-win="close"]').hover();
  await desk.waitForTimeout(250);
  await desk.screenshot({ path: join(out, 'desktop.png') });
  await desk.screenshot({ path: join(out, 'desktop-titlebar.png'), clip: { x: 780, y: 0, width: 500, height: 56 } });

  const calm = await browser.newPage({ viewport: { width: 1280, height: 800 }, reducedMotion: 'reduce' });
  calm.on('pageerror', (e) => errors.push('reduced: ' + e.message));
  await calm.goto(url);
  await calm.waitForSelector('#boot[hidden]', { state: 'attached', timeout: 15000 });
  const rm = await calm.evaluate(() => ({ snow: getComputedStyle(document.getElementById('snow')).opacity, lenis: document.documentElement.classList.contains('lenis'), running: window.__stellarPanel.galaxy?.running }));
  check(rm.snow === '0' && !rm.lenis && rm.running === false, 'reduced motion: no snow, no smooth scroll, still galaxy');

  // No Steam at all: a second daemon pointed at a closed port. The overview
  // should offer to start Steam (or restart it, on a machine where Steam is
  // open without debugging). Not clicked: on a real PC that would start Steam.
  const home2 = mkdtempSync(join(tmpdir(), 'stellar-ui-nosteam-'));
  const lonely = spawn(bin, ['--color', 'never', '--endpoint', '127.0.0.1:1', 'run', '--panel'], { env: { ...process.env, STELLAR_HOME: home2 } });
  try {
    const url2 = await new Promise((resolve, reject) => {
      let buf = '';
      const t = setTimeout(() => reject(new Error('second daemon did not print a panel URL:\n' + buf)), 20000);
      lonely.stdout.on('data', (d) => { buf += d; const m = /panel\s+(http:\/\/\S+)/.exec(buf); if (m) { clearTimeout(t); resolve(m[1]); } });
    });
    const waiting = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    waiting.on('pageerror', (e) => errors.push('waiting: ' + e.message));
    await waiting.goto(url2);
    await waiting.waitForSelector('#boot[hidden]', { state: 'attached', timeout: 15000 });
    const btn = waiting.locator('.hero-actions .btn-primary');
    await btn.waitFor({ timeout: 15000 });
    const label = (await btn.innerText()).trim();
    check(/^(Start Steam|Restart Steam with debugging)$/.test(label), `without Steam, the overview offers "${label}"`);
    await waiting.screenshot({ path: join(out, 'waiting.png') });
  } finally {
    lonely.kill('SIGTERM');
    await new Promise((r) => lonely.once('exit', r));
    rmSync(home2, { recursive: true, force: true });
  }

  check(errors.length === 0, `no console errors${errors.length ? ': ' + errors.join(' | ') : ''}`);
} catch (e) {
  console.error(e);
  failures++;
} finally {
  await browser.close();
  daemon.kill('SIGTERM');
  await new Promise((r) => daemon.once('exit', r));
  await steam.close();
  fixture.close();
  rmSync(home, { recursive: true, force: true });
}
console.log(failures ? `\n${failures} check(s) failed` : '\nall panel checks passed');
process.exit(failures ? 1 : 0);
