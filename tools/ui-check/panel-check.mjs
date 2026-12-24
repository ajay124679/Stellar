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
import { mkdtempSync, mkdirSync, cpSync, writeFileSync, readFileSync, rmSync, existsSync, readdirSync } from 'node:fs';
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
// A Millennium theme with a script, as downloaded (no stellar.toml).
mkdirSync(join(home, 'themes', 'Moon-Dust-main', 'js'), { recursive: true });
writeFileSync(join(home, 'themes', 'Moon-Dust-main', 'skin.json'), JSON.stringify({ name: 'Moon Dust', author: 'someone', Patches: [{ MatchRegexString: '^Steam$', TargetCss: 'main.css', TargetJs: 'js/main.js' }] }));
writeFileSync(join(home, 'themes', 'Moon-Dust-main', 'main.css'), 'html { --moon: 1; }');
writeFileSync(join(home, 'themes', 'Moon-Dust-main', 'js', 'main.js'), 'document.documentElement.dataset.moon = "on";');
writeFileSync(join(home, 'config.toml'), 'enabled = ["theme:spacetheme-for-steam", "plugin:session-clock", "plugin:account-badge"]\n');
writeFileSync(join(home, 'steam-profile.toml'), `name = "ui-check"\nloopback_origins = ["${origin}", "about:blank"]\n[[rules]]\nkind = "main-window"\ntitle = { equals = "Steam" }\n[[rules]]\nkind = "friends-list"\ntitle = { equals = "Friends List" }\n[[rules]]\nkind = "big-picture"\ntitle = { equals = "Steam Big Picture Mode" }\n`);

// A theme from the Workshop, one version behind, with settings of its own.
mkdirSync(join(home, 'themes', 'Paper'), { recursive: true });
writeFileSync(join(home, 'themes', 'Paper', 'skin.json'), JSON.stringify({
  name: 'Paper', author: 'inkwell', version: '1.0', github: { owner: 'inkwell', repo_name: 'Paper' },
  Patches: [{ MatchRegexString: '^Steam$', TargetCss: 'paper.css' }],
  Conditions: {
    Accent: { description: 'The [b]colour[/b] of links. [i]Default: Blue[/i]', default: 'Blue', tab: 'Colours', values: { Blue: {}, Red: {}, Green: {} } },
    'Corner radius': { description: 'How round the corners are', default: '6', tab: 'Layout', slider: { cssVariable: '--paper-radius', min: 0, max: 16, step: 1, unit: 'px' } },
  },
}));
writeFileSync(join(home, 'themes', 'Paper', 'paper.css'), 'html { --paper: 1; }');
// Millennium's catalogue, as steambrew.app serves it (no preview images, so
// nothing reaches the network).
const workshopFeed = join(home, 'steambrew.json');
const listing = (owner, repo, name, description, tags, downloads, version, commit, date) => ({
  name, description, version, tags, download: `https://github.com/${owner}/${repo}/archive/refs/heads/main.zip`,
  commit_data: { oid: commit, committedDate: date }, data: { github: { owner, repo }, download: downloads, id: `${repo}-id` },
  skin_data: { name, author: owner, github: { owner, repo_name: repo }, tags },
});
writeFileSync(workshopFeed, JSON.stringify([
  listing('SpaceTheme', 'Steam', 'SpaceTheme for Steam', 'Dark and modular.', ['dark', 'modular'], 525560, null, 'aaa111', '2026-11-26T10:00:00Z'),
  listing('inkwell', 'Paper', 'Paper', 'A light theme like a notebook.', ['light', 'minimal'], 1200, '1.1', 'bbb222', '2026-11-29T10:00:00Z'),
  listing('nova', 'Nebula-Glass', 'Nebula Glass', 'Frosted glass over a deep violet sky.', ['dark', 'glass'], 34100, '2.4', 'ccc333', '2026-10-02T10:00:00Z'),
]));

// The plugin Workshop: its list, and a folder standing in for GitHub.
const github = join(home, 'github');
const sha = (n) => String(n).repeat(40).slice(0, 40);
const pluginRepo = (repo, commit, { id, name, version, permissions = [], description = '', js = '', targets = ['main-window'] }, latest = true) => {
  const dir = join(github, repo, commit);
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, 'stellar.toml'), `manifest = 1\nid = "${id}"\nkind = "plugin"\nname = "${name}"\nversion = "${version}"\nauthors = ["${repo.split('/')[0]}"]\ndescription = "${description}"\npermissions = [${permissions.map((p) => `"${p}"`)}]\n[[inject]]\ntargets = [${targets.map((t) => `"${t}"`)}]\njs = ["main.js"]\n`);
  writeFileSync(join(dir, 'main.js'), js || `document.documentElement.dataset.${id.replace(/-/g, '')} = '${version}';\n`);
  if (latest) writeFileSync(join(github, repo, 'HEAD'), commit);
};
const pluginFeed = join(home, 'plugins-feed.json');
const pluginEntry = (repo, commit, p) => ({ id: p.id, repo, commit, name: p.name, author: repo.split('/')[0], description: p.description, version: p.version, permissions: p.permissions || [], tags: p.tags || [] });
const shelf1 = { id: 'shelf-count', name: 'Shelf Count', version: '1.0.0', permissions: ['dom-write'], description: 'How many games each shelf holds.', tags: ['library'] };
const shelf2 = { ...shelf1, version: '1.1.0', permissions: ['dom-write', 'network'] };
const weather = { id: 'weather', name: 'Weather', version: '2.0.0', permissions: ['dom-write', 'network'], description: 'The weather outside, beside the clock.' };
const wish = { id: 'wish-notes', name: 'Wishlist Notes', version: '1.0.0', permissions: ['dom-write', 'web'], description: 'Notes on Store pages.', targets: ['url:store.steampowered.com/app/'] };
pluginRepo('nova/shelf-count', sha(1), shelf1);
pluginRepo('nova/shelf-count', sha(2), shelf2);
pluginRepo('sky/weather', sha(3), weather);
pluginRepo('sky/wish', sha(4), wish);
pluginRepo('someone/else', sha(5), { id: 'party-mode', name: 'Party <b>Mode</b>', version: '0.1.0', permissions: ['dom-write'], description: 'Confetti.', js: "fetch('https://example.com');\n" });
pluginRepo('thief/clock', sha(6), { id: 'session-clock', name: 'Better Clock', version: '9.0.0' });
const writePlugins = (list) => writeFileSync(pluginFeed, JSON.stringify({ plugins: list }));
writePlugins([pluginEntry('nova/shelf-count', sha(1), shelf1), pluginEntry('sky/weather', sha(3), weather), pluginEntry('sky/wish', sha(4), wish),
  { ...pluginEntry('sky/future', sha(7), { id: 'future', name: 'Future', version: '1.0.0', description: 'Needs a later Stellar.' }), stellar: '>=99' }]);

// A newer "release", as GitHub would describe it, so the update UI shows.
const feed = join(home, 'latest-release.json');
writeFileSync(feed, JSON.stringify({
  tag_name: 'v9.9.0',
  html_url: 'https://github.com/ajay124679/Stellar/releases/tag/v9.9.0',
  published_at: '2026-12-01T10:00:00Z',
  body: "## What's in 9.9.0\n\n- **Faster startup:** Stellar connects to Steam in half the time.\n- A new **Aurora Borealis** look, adjustable in Theme Tuner.\n",
  assets: [],
}));

// 4. The real daemon.
const daemon = spawn(bin, ['--color', 'never', '--endpoint', `127.0.0.1:${cdpPort}`, 'run', '--panel'], { env: { ...process.env, STELLAR_HOME: home, STELLAR_UPDATE_FEED: feed, STELLAR_WORKSHOP_FEED: workshopFeed, STELLAR_PLUGIN_FEED: pluginFeed, STELLAR_WORKSHOP_GITHUB: github } });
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
  // ── Update available: pill, a card once per version, a dialog ──
  await page.waitForSelector('#update-pill:not([hidden])', { timeout: 10000 });
  check((await page.locator('#update-pill').innerText()).includes('9.9.0'), 'update: the top bar shows the new version');
  const card = page.locator('.update-card');
  await card.waitFor({ timeout: 5000 });
  check((await card.innerText()).includes('Stellar 9.9.0 is ready') && (await card.innerText()).includes('Faster startup: Stellar connects'), 'update: a card announces it with the first highlight');
  await page.mouse.move(720, 890);
  await page.screenshot({ path: join(out, 'update-card.png') });
  await card.getByRole('button', { name: 'See update' }).click();
  await page.waitForSelector('.modal .notes li');
  await page.waitForFunction(() => document.activeElement === document.querySelector('.modal .btn-primary'), null, { timeout: 2000 }).catch(() => {});
  const dialog = await page.evaluate(() => ({
    title: document.querySelector('#modal-title').textContent,
    versions: document.querySelector('.modal .versions').textContent,
    notes: [...document.querySelectorAll('.modal .notes li')].map((li) => li.textContent),
    primary: document.querySelector('.modal .btn-primary').textContent,
    href: document.querySelector('.modal .btn-primary').getAttribute('href'),
    focused: document.activeElement === document.querySelector('.modal .btn-primary'),
  }));
  check(dialog.title === 'Stellar 9.9.0 is ready' && /^v\d+\./.test(dialog.versions) && dialog.versions.includes('v9.9.0'), `update: the dialog names both versions (${dialog.versions})`);
  check(dialog.notes.length === 2 && dialog.notes[1] === 'A new Aurora Borealis look, adjustable in Theme Tuner.', 'update: release highlights as plain text');
  check(dialog.primary === 'Open release page' && dialog.href.endsWith('/releases/tag/v9.9.0') && dialog.focused, 'update: without an installer it offers the release page, focused');
  check(await page.waitForFunction(() => !document.querySelector('.update-card'), null, { timeout: 3000 }).then(() => true, () => false), 'update: opening the details retires the card for this session');
  await page.screenshot({ path: join(out, 'update-dialog.png') });
  await page.keyboard.press('Escape');
  await page.waitForFunction(() => document.querySelector('#scrim').hidden);
  await page.reload();
  await page.waitForSelector('#boot[hidden]', { state: 'attached', timeout: 15000 });
  await card.waitFor({ timeout: 10000 });
  await card.getByRole('button', { name: 'Later' }).click();
  await page.waitForFunction(() => !document.querySelector('.update-card'));
  await page.reload();
  await page.waitForSelector('#boot[hidden]', { state: 'attached', timeout: 15000 });
  await page.waitForSelector('#update-pill:not([hidden])', { timeout: 10000 });
  await page.waitForTimeout(400);
  check(await page.locator('.update-card').count() === 0, 'update: "Later" is remembered, and the pill stays');
  await page.click('#update-pill');
  await page.waitForSelector('.modal .notes');
  check(true, 'update: the pill reopens the dialog');
  await page.keyboard.press('Escape');
  await page.waitForFunction(() => document.querySelector('#scrim').hidden);

  await page.mouse.move(720, 890);
  await page.screenshot({ path: join(out, 'overview.png') });

  for (const r of ['library', 'workshop', 'trust', 'activity', 'system', 'overview']) {
    await page.click(`.nav a[data-route="${r}"]`);
    await page.waitForFunction((r) => !document.querySelector(`[data-view="${r}"]`).hidden && document.querySelector(`.nav a[data-route="${r}"]`).getAttribute('aria-current') === 'page', r);
  }
  check(true, 'every route renders and marks its nav item current');

  await page.click('.nav a[data-route="library"]');
  const sw = page.locator('.pkg[data-id="theme:spacetheme-for-steam"] .switch');
  // SpaceTheme (a Millennium theme, so a full one): switching it either way offers a Steam restart.
  const later = async () => {
    await page.waitForSelector('.modal .btn-primary', { timeout: 5000 });
    const fresh = await page.evaluate(() => ({ title: document.querySelector('#modal-title').textContent, primary: document.querySelector('.modal .btn-primary').textContent }));
    await page.getByRole('button', { name: 'Later' }).click();
    await page.waitForFunction(() => document.querySelector('#scrim').hidden);
    return fresh;
  };
  await sw.click();
  await page.waitForFunction(() => document.querySelector('.pkg[data-id="theme:spacetheme-for-steam"] .switch').getAttribute('aria-checked') === 'false');
  const off = await later();
  await sw.click();
  await page.waitForFunction(() => document.querySelector('.pkg[data-id="theme:spacetheme-for-steam"] .chip[data-state="active"]'));
  const on = await later();
  check(true, 'theme toggles off and on through the daemon');
  // With the keyboard: the switch keeps focus while the Library redraws.
  await page.locator('.pkg[data-id="plugin:session-clock"] .switch').focus();
  await page.keyboard.press('Space');
  await page.waitForFunction(() => document.querySelector('.pkg[data-id="plugin:session-clock"] .switch').getAttribute('aria-checked') === 'false');
  await page.waitForTimeout(800);
  check(await page.evaluate(() => document.activeElement === document.querySelector('.pkg[data-id="plugin:session-clock"] .switch')), 'keyboard: a switch keeps focus through the redraws that follow');
  await page.keyboard.press('Space');
  await page.waitForFunction(() => document.querySelector('.pkg[data-id="plugin:session-clock"] .switch').getAttribute('aria-checked') === 'true');
  check(off.title.startsWith('Restart Steam to finish removing') && on.title.startsWith('Restart Steam to finish switching') && on.primary === 'Restart Steam', `full theme: switching offers a restart (${on.title})`);
  check(await page.locator('.pkg[data-id="theme:spacetheme-for-steam"] .chip[data-full]').count() === 1, 'full theme: marked in the Library');

  // Library → Ready-made themes: Aika, fetched from its author's GitHub on request.
  await page.waitForSelector('.featured-card [data-featured="aika"]', { timeout: 5000 });
  const getAika = (await page.locator('.featured-card [data-featured="aika"]').innerText()).trim();
  const links = await page.locator('.featured a[href]').evaluateAll((as) => as.map((a) => a.href));
  check(getAika === 'Get Aika' && links.includes('https://github.com/hatewxb/Aika') && links.some((h) => h.endsWith('#/workshop')) && links.some((h) => h.endsWith('MILLENNIUM-THEMES.md')), `library: ready-made themes offer Aika, the Workshop and the guide (${getAika})`);

  // ── Workshop: Millennium's catalogue ──
  await page.click('.nav a[data-route="workshop"]');
  await page.waitForSelector('#ws-grid .ws-card', { timeout: 15000 });
  check((await page.textContent('#ws-count')) === '3 of 3 themes', `workshop: lists the catalogue (${await page.textContent('#ws-count')})`);
  const order = await page.locator('#ws-grid .ws-name').allInnerTexts();
  check(order.join(',') === 'SpaceTheme for Steam,Nebula Glass,Paper', `workshop: most installed first (${order})`);
  check((await page.textContent('#ws-badge')) === '1', 'workshop: the rail shows one theme update waiting');
  await page.click('.nav a[data-route="overview"]');
  const said = await page.waitForFunction(() => [...document.querySelectorAll('[data-view="overview"] .row')].some((r) => r.textContent.includes('1 theme has a new version in the Workshop')), null, { timeout: 5000 }).then(() => true, () => false);
  check(said, 'overview: theme updates are listed under Needs attention');
  await page.click('.nav a[data-route="workshop"]');
  await page.waitForSelector('#ws-grid .ws-card');
  const paperCard = page.locator('.ws-card[data-key="inkwell/Paper"]');
  check((await paperCard.locator('.ws-badge').innerText()).toLowerCase() === 'update' && await paperCard.getByRole('button', { name: 'Update' }).isVisible(), 'workshop: an installed theme with a newer version offers Update');
  check((await page.locator('.ws-card[data-key="SpaceTheme/Steam"] .ws-badge').innerText()).toLowerCase() === 'installed', 'workshop: a theme already in the library is marked installed');
  await page.fill('#ws-q', 'violet');
  await page.waitForFunction(() => document.querySelectorAll('#ws-grid .ws-card').length === 1);
  check(await page.evaluate(() => document.activeElement?.id === 'ws-q'), 'workshop: search narrows the grid and keeps the cursor in the box');
  await page.fill('#ws-q', 'zzz-nothing');
  await page.waitForSelector('.ws-empty');
  check((await page.locator('.ws-empty').innerText()).includes('No themes match'), 'workshop: says when nothing matches');
  await page.locator('.ws-empty').getByRole('button', { name: 'Clear search' }).click();
  await page.waitForFunction(() => document.querySelectorAll('#ws-grid .ws-card').length === 3);
  await page.getByRole('button', { name: /^Updates/ }).click();
  await page.waitForFunction(() => document.querySelectorAll('#ws-grid .ws-card').length === 1);
  check(true, 'workshop: the Updates filter shows only themes with updates');
  await page.getByRole('button', { name: 'All', exact: true }).click();
  await page.waitForFunction(() => document.querySelectorAll('#ws-grid .ws-card').length === 3);
  await page.mouse.move(720, 890);
  await page.screenshot({ path: join(out, 'workshop.png') });
  // Details: links to the source, and Install. Downloads are stubbed: the
  // check never reaches GitHub.
  await page.route('**/api/workshop/*/*/install', (r) => r.fulfill({ status: 200, contentType: 'application/json', body: '{"ok":true,"version":"2.4","folder":"Nebula-Glass"}' }));
  await page.locator('.ws-card[data-key="nova/Nebula-Glass"] .ws-open').click();
  await page.waitForSelector('.modal-wide #modal-title');
  const detail = await page.evaluate(() => ({
    title: document.querySelector('#modal-title').textContent,
    links: [...document.querySelectorAll('.modal .ws-links a')].map((a) => a.href),
    facts: document.querySelector('.modal .ws-facts').textContent,
    primary: document.querySelector('.modal [data-ws-action]')?.textContent,
  }));
  check(detail.title === 'Nebula Glass' && detail.links[0] === 'https://github.com/nova/Nebula-Glass' && detail.links.some((l) => l.startsWith('https://steambrew.app/theme/')), `workshop: details link to the source code (${detail.links})`);
  check(detail.facts.includes('34,100') && detail.facts.includes('v2.4') && detail.primary === 'Install to Stellar', `workshop: details show installs and version, with Install (${detail.facts})`);
  await page.screenshot({ path: join(out, 'workshop-detail.png') });
  await page.locator('.modal [data-ws-action="install"]').click();
  const installed = await page.locator('.toast', { hasText: 'Nebula Glass' }).last().innerText({ timeout: 5000 }).catch(() => '');
  check(installed.includes('is installed'), `workshop: Install downloads it and says so (${installed})`);
  await page.keyboard.press('Escape');
  await page.waitForFunction(() => document.querySelector('#scrim').hidden);
  await page.unroute('**/api/workshop/*/*/install');

  // ── The Workshop's plugins ──
  await page.locator('.modal').getByRole('button', { name: 'Close' }).click().catch(() => {});
  await page.waitForSelector('#scrim[hidden]', { state: 'attached' });
  const steamPage = steamCtx.pages().find((p) => p.url().endsWith('/Steam'));
  const pcard = (id) => page.locator(`.pl-card[data-key="plugin/${id}"]`);
  const lastToast = (text) => page.locator('.toast', { hasText: text }).last().innerText({ timeout: 6000 }).catch(() => '');
  await page.getByRole('button', { name: 'Plugins', exact: true }).click();
  await page.waitForSelector('#pl-grid .pl-card');
  check(await page.textContent('#pl-count') === '4 of 4 plugins', `plugins: lists the catalogue (${await page.textContent('#pl-count')})`);
  await page.fill('#pl-q', 'outside');
  check(await page.locator('.pl-card').count() === 1 && await page.evaluate(() => document.activeElement.id === 'pl-q'), 'plugins: search narrows the grid and keeps the cursor in the box');
  await page.fill('#pl-q', '');
  await page.mouse.move(720, 890);
  await page.screenshot({ path: join(out, 'workshop-plugins.png') });
  // Everyday permissions: installed straight away, switched off.
  await pcard('shelf-count').getByRole('button', { name: 'Install Shelf Count' }).click();
  check((await lastToast('Shelf Count v1.0.0 is installed')).includes('Switch it on'), 'plugins: Install downloads it and says so');
  check(!readFileSync(join(home, 'config.toml'), 'utf8').includes('plugin:shelf-count') && existsSync(join(home, 'plugins', 'shelf-count', 'main.js')), 'plugins: a new one arrives switched off');
  await pcard('shelf-count').getByRole('button', { name: 'Switch on Shelf Count' }).click();
  check(await steamPage.waitForFunction(() => document.documentElement.dataset.shelfcount === '1.0.0', null, { timeout: 8000 }).then(() => true, () => false), 'plugins: switched on, it runs in Steam');
  // Internet access: shown before the button that installs it.
  await pcard('weather').getByRole('button', { name: 'Install Weather' }).click();
  await page.waitForSelector('.modal .pl-perms');
  const asks = await page.locator('.modal .pl-perms').innerText();
  check(asks.includes('Send and receive data over the internet'), 'plugins: one that uses the internet says so before installing');
  await page.waitForTimeout(400);
  await page.screenshot({ path: join(out, 'plugin-detail.png') });
  await page.locator('.modal [data-pl-action="install"]').click();
  await page.waitForSelector('.modal [data-pl-action="switch-on"]');
  check(await page.evaluate(() => !!document.activeElement.closest('.modal')), 'plugins: the keyboard stays in the dialog as its button changes');
  await page.keyboard.press('Escape');
  await page.waitForSelector('#scrim[hidden]', { state: 'attached' });
  check(await page.evaluate(() => !!document.activeElement.closest('[data-key="plugin/weather"]')), 'plugins: closing it goes back to its card');
  // One for signed-in web pages waits in Trust once it's on.
  await pcard('wish-notes').getByRole('button', { name: 'Install Wishlist Notes' }).click();
  await page.locator('.modal [data-pl-action="install"]').click();
  await page.locator('.modal [data-pl-action="switch-on"]').click();
  await page.waitForFunction(() => location.hash === '#/trust');
  check(await page.locator('[data-view="trust"] .pending-row', { hasText: 'Wishlist Notes' }).waitFor({ timeout: 5000 }).then(() => true, () => false), 'plugins: one that needs approval goes to Trust, still blocked');
  await page.click('.nav a[data-route="library"]');
  await page.getByRole('switch', { name: 'Disable Wishlist Notes' }).click();
  await page.getByRole('switch', { name: 'Enable Wishlist Notes' }).waitFor();
  await page.click('.nav a[data-route="workshop"]');
  await page.waitForSelector('#pl-grid .pl-card');
  check(await pcard('future').getByRole('button', { name: 'Why Future' }).count() === 1, 'plugins: one for a later Stellar can’t be installed');
  // Someone else's repository: looked at first.
  await page.click('#pl-add');
  await page.getByLabel('GitHub address').fill('https://example.com/nova/clock');
  await page.keyboard.press('Enter');
  check((await page.locator('.modal [role="alert"]').innerText({ timeout: 5000 })).includes('isn\'t a GitHub repository'), 'plugins: another site’s address is refused, with the reason');
  check(await page.evaluate(() => document.activeElement.id === 'pl-from'), 'plugins: and the cursor goes back to it');
  await page.getByLabel('GitHub address').fill('https://github.com/someone/else');
  await page.keyboard.press('Enter');
  await page.waitForSelector('.modal [data-pl-action="add"]');
  const looked = await page.locator('.modal').innerText();
  check(looked.includes('Party <b>Mode</b>') && looked.includes('Nobody from Stellar has read') && /without the `?network|network/.test(looked), 'plugins: an unreviewed one says so, shows its name as plain text, and what its code uses');
  check(!existsSync(join(home, 'plugins', 'party-mode')), 'plugins: looking installs nothing');
  await page.waitForTimeout(400);
  await page.screenshot({ path: join(out, 'plugin-add.png') });
  await page.getByRole('button', { name: 'Install anyway' }).click();
  await page.waitForSelector('#pl-own .pl-own');
  check((await page.locator('#pl-own').innerText()).includes('github.com/someone/else') && existsSync(join(home, 'plugins', 'party-mode', 'main.js')), 'plugins: it’s listed as added from GitHub');
  // An id that's taken can't be taken over.
  await page.click('#pl-add');
  await page.getByLabel('GitHub address').fill('thief/clock');
  await page.keyboard.press('Enter');
  await page.waitForSelector('.modal .pl-perms, .modal .pl-none');
  check((await page.locator('.modal').innerText()).includes('already have a plugin with the id') && await page.locator('.modal [data-pl-action="add"]').count() === 0, 'plugins: one with an installed plugin’s id is refused');
  await page.keyboard.press('Escape');
  await page.waitForSelector('#scrim[hidden]', { state: 'attached' });
  // A reviewed update that asks for more: shown first, then switched off.
  writePlugins([pluginEntry('nova/shelf-count', sha(2), shelf2), pluginEntry('sky/weather', sha(3), weather), pluginEntry('sky/wish', sha(4), wish)]);
  await page.locator('#pl-refresh').click();
  await page.getByRole('button', { name: 'All', exact: true }).click();
  await pcard('shelf-count').getByRole('button', { name: 'Update Shelf Count' }).click();
  check((await page.locator('.modal .pl-perms').innerText()).includes('New in this version'), 'plugins: an update that asks for more shows what’s new');
  check(await page.textContent('#ws-badge') === '2', 'plugins: its update is counted on the rail');
  await page.locator('.modal [data-pl-action="update"]').click();
  check((await lastToast('now asks for network')).includes('off until you switch it on'), 'plugins: and is switched off until it’s switched on again');
  check(!readFileSync(join(home, 'config.toml'), 'utf8').includes('plugin:shelf-count'), 'plugins: off in config.toml too');
  await page.keyboard.press('Escape');
  await page.waitForSelector('#scrim[hidden]', { state: 'attached' });
  await page.getByRole('button', { name: 'Themes', exact: true }).first().click();
  await page.waitForSelector('#ws-grid .ws-card');

  // ── Quick CSS: typed here, in Steam a moment later ──
  const steamWindow = steamCtx.pages().find((p) => p.url().endsWith('/Steam'));
  const inSteam = (expr) => steamWindow.waitForFunction(expr, null, { timeout: 5000 }).then(() => true, () => false);
  await page.click('[data-route="css"]');
  const quick = page.getByRole('textbox', { name: 'Quick CSS for Steam' });
  await page.waitForFunction(() => document.querySelector('.qc-area')?.readOnly === false);
  await quick.click();
  await page.keyboard.type('html {\n--mine: 7;');
  check(await quick.inputValue() === 'html {\n  --mine: 7;', 'Quick CSS: Enter indents inside a rule');
  await page.keyboard.press('Enter');
  await page.keyboard.type('}\n');
  check(await quick.inputValue() === 'html {\n  --mine: 7;\n}\n', 'Quick CSS: a closing brace steps back out');
  check(await inSteam(() => getComputedStyle(document.documentElement).getPropertyValue('--mine').trim() === '7'), 'Quick CSS: in Steam as it\'s typed');
  await page.waitForFunction(() => /on in Steam/.test(document.querySelector('.qc-status').textContent));
  check(readFileSync(join(home, 'quick.css'), 'utf8') === 'html {\n  --mine: 7;\n}\n', 'Quick CSS: kept in quick.css as typed');
  await page.keyboard.type('body { colr: red }');
  check(/Line 4.*colr.*isn't a CSS property/.test(await page.locator('.qc-status').textContent()), 'Quick CSS: a typo is pointed out with its line');
  for (let i = 0; i < 18; i++) await page.keyboard.press('Backspace');
  await page.getByRole('button', { name: 'Round the covers' }).click();
  check((await quick.inputValue()).includes('.LibraryItemBox {'), 'Quick CSS: a starting point is added at the end');
  await page.keyboard.press('Control+z');
  check(!(await quick.inputValue()).includes('LibraryItemBox'), 'Quick CSS: and Ctrl+Z takes it back');
  await page.getByRole('button', { name: 'Round the covers' }).click();
  await page.waitForTimeout(400);
  await page.screenshot({ path: join(out, 'quick-css.png') });
  await page.keyboard.press('Escape');
  await page.keyboard.press('Tab');
  check(await page.evaluate(() => !document.activeElement.closest('.qc-editor')), 'Quick CSS: Esc then Tab leaves the editor');
  // The other file, and back: each keeps its own text.
  await page.getByRole('button', { name: 'Store & Community' }).click();
  check(await page.locator('.qc-area').inputValue() === '', 'Quick CSS: the Store has a file of its own');
  await page.getByRole('button', { name: 'Steam', exact: true }).click();
  check((await quick.inputValue()).startsWith('html {'), 'Quick CSS: and Steam\'s is still there');
  // Edited by hand, in another editor: shown here too.
  writeFileSync(join(home, 'quick.css'), 'html { --mine: 9; }\n');
  check(await page.waitForFunction(() => document.querySelector('.qc-area').value.includes('--mine: 9'), null, { timeout: 5000 }).then(() => true, () => false), 'Quick CSS: an edit to the file itself shows up here');
  check(await inSteam(() => getComputedStyle(document.documentElement).getPropertyValue('--mine').trim() === '9'), 'Quick CSS: and in Steam');
  await page.getByRole('switch', { name: 'Use Quick CSS' }).click();
  check(await inSteam(() => getComputedStyle(document.documentElement).getPropertyValue('--mine').trim() === ''), 'Quick CSS: off takes it out of Steam');
  await page.waitForFunction(() => /is off/.test(document.querySelector('.qc-status').textContent));
  await page.getByRole('switch', { name: 'Use Quick CSS' }).click();
  // A file saved in some other encoding is never written over, whatever is
  // clicked, and the other file still works.
  const ansi = Buffer.from([0x2f, 0x2a, 0xe9, 0x2a, 0x2f]);
  writeFileSync(join(home, 'quick.css'), ansi);
  check(await page.locator('.qc-status', { hasText: 'Couldn’t open quick.css' }).waitFor({ timeout: 5000 }).then(() => true, () => false), 'Quick CSS: a file that can’t be read says so');
  await page.evaluate(() => { for (const b of document.querySelectorAll('.qc-starters button')) { b.disabled = false; b.click(); } });
  await page.waitForTimeout(500);
  check(readFileSync(join(home, 'quick.css')).equals(ansi), 'Quick CSS: and is left as it is');
  writeFileSync(join(home, 'quick.css'), 'html { --mine: 11; }\n');
  check(await page.waitForFunction(() => document.querySelector('.qc-area').value.includes('--mine: 11') && !document.querySelector('.qc-area').readOnly, null, { timeout: 5000 }).then(() => true, () => false), 'Quick CSS: put right, it opens again');
  // Stellar's own button in Steam's title bar has a switch in System.
  check(await steamWindow.evaluate(() => new Promise((r) => {
    document.body.insertAdjacentHTML('afterbegin', '<div id="bar" style="display:flex"><i>Steam</i><div style="flex:1"></div><div><div class="title-bar-actions window-controls" style="width:90px;height:32px"></div></div></div>');
    setTimeout(() => r(!!document.querySelector('#bar > [data-stellar-menu=button]')), 2600);
  })), 'Stellar\'s button is in Steam\'s title bar');
  await page.click('[data-route="system"]');
  const steamButton = page.getByRole('switch', { name: "Show Stellar in Steam's title bar" });
  await steamButton.click();
  check(await inSteam(() => !document.querySelector('[data-stellar-menu]')), 'System: the button in Steam can be turned off');
  await steamButton.click();
  check(await inSteam(() => !!document.querySelector('[data-stellar-menu]')), 'System: and on again');
  await page.click('[data-route="library"]');

  // ── Library: Update and Settings on a Workshop theme ──
  await page.click('.nav a[data-route="library"]');
  const paper = page.locator('.pkg[data-id="theme:paper"]');
  await paper.waitFor();
  check(await paper.locator('[data-update]').isVisible(), 'library: a theme with a Workshop update shows Update');
  await paper.locator('[data-settings]').click();
  await page.waitForSelector('.modal .opt-row');
  const opts = await page.evaluate(() => ({
    title: document.querySelector('#modal-title').textContent,
    tabs: [...document.querySelectorAll('.modal .opt-tab-title')].map((t) => t.textContent),
    desc: document.querySelector('.modal .opt-text p').textContent,
    slider: document.querySelector('.modal input[type=range]')?.value,
  }));
  check(opts.title === 'Paper' && opts.tabs.join() === 'Colours,Layout' && opts.slider === '6', `settings: grouped by the theme's tabs, sliders at their default (${opts.tabs})`);
  check(opts.desc === 'The colour of links. Default: Blue', `settings: theme markup shows as plain text (${opts.desc})`);
  await page.locator('.modal .opt-seg button', { hasText: 'Red' }).click();
  let chosen = false;
  for (let i = 0; i < 40 && !chosen; i++) {
    chosen = /Accent = "Red"/.test(readFileSync(join(home, 'config.toml'), 'utf8'));
    if (!chosen) await page.waitForTimeout(100);
  }
  check(chosen, 'settings: a choice is saved to config.toml');
  await page.keyboard.press('ArrowRight');
  let arrowed = false;
  for (let i = 0; i < 40 && !arrowed; i++) {
    arrowed = /Accent = "Green"/.test(readFileSync(join(home, 'config.toml'), 'utf8'));
    if (!arrowed) await page.waitForTimeout(100);
  }
  check(arrowed && await page.evaluate(() => document.activeElement?.getAttribute('aria-checked') === 'true' && document.activeElement.textContent === 'Green'), 'settings: arrow keys move through a choice, as a radio group');
  await page.screenshot({ path: join(out, 'theme-settings.png') });
  await page.waitForFunction(() => /Reset 1/.test(document.querySelector('.modal .actions .btn-ghost').textContent), null, { timeout: 5000 }).catch(() => {});
  await page.locator('.modal .actions .btn-ghost').click();
  let reset = false;
  for (let i = 0; i < 40 && !reset; i++) {
    reset = !/Accent/.test(readFileSync(join(home, 'config.toml'), 'utf8'));
    if (!reset) await page.waitForTimeout(100);
  }
  check(reset, 'settings: Reset puts the theme back to its defaults');
  await page.getByRole('button', { name: 'Done' }).click();
  await page.waitForFunction(() => document.querySelector('#scrim').hidden);
  const backTo = await page.evaluate(() => (document.activeElement?.outerHTML || '').slice(0, 80) + ' inert=' + document.querySelector('.shell').inert);
  check(backTo.includes('data-settings="theme:paper"') && backTo.endsWith('inert=false'), `dialogs: closing one puts focus back on what opened it (${backTo})`);

  // ── Remove: the folder goes to backups/, never deleted ──
  await paper.locator('.expand').click();
  await page.waitForTimeout(500);
  await page.screenshot({ path: join(out, 'library-row.png') });
  await paper.locator('[data-remove]').click();
  await page.waitForSelector('#modal-title');
  const keepFocused = await page.waitForFunction(() => document.activeElement?.textContent === 'Keep it', null, { timeout: 2000 }).then(() => true, () => false);
  check((await page.locator('#modal-title').textContent()) === 'Remove Paper?' && keepFocused, 'remove: asks first, with "Keep it" focused');
  await page.waitForTimeout(400);
  await page.screenshot({ path: join(out, 'remove.png') });
  // Tab stays in the dialog: the page behind is inert.
  for (let i = 0; i < 5; i++) await page.keyboard.press('Tab');
  check(await page.evaluate(() => !document.querySelector('.shell').contains(document.activeElement) && document.querySelector('.shell').inert), 'dialogs: Tab stays in the dialog while it is open');
  await page.locator('.modal').getByRole('button', { name: 'Remove theme', exact: true }).click();
  const gone = await page.waitForFunction(() => !document.querySelector('.pkg[data-id="theme:paper"]'), null, { timeout: 8000 }).then(() => true, () => false);
  const kept = existsSync(join(home, 'backups', 'themes')) && readdirSync(join(home, 'backups', 'themes')).some((d) => d.startsWith('Paper-removed-'));
  check(gone && kept && !existsSync(join(home, 'themes', 'Paper')), 'remove: the theme leaves the library and its folder is kept in backups/');
  await page.click('.nav a[data-route="workshop"]');
  await page.waitForSelector('.ws-card[data-key="inkwell/Paper"]');
  check(await page.locator('.ws-card[data-key="inkwell/Paper"]').getByRole('button', { name: 'Install' }).isVisible() && (await page.textContent('#ws-badge')) === '', 'remove: the Workshop offers it again, and no update is counted');
  await page.click('.nav a[data-route="library"]');

  // Library → Open themes folder, then a theme dragged into it shows up on its own.
  await page.click('.nav a[data-route="library"]');
  await page.locator('#open-themes').click();
  const opened = await page.locator('.toast', { hasText: /themes folder/ }).last().innerText({ timeout: 5000 }).catch(() => '');
  // No file manager on a CI runner: then the toast says where the folder is.
  check(opened.includes('Your themes folder is open') || opened.includes(join(home, 'themes')), `library: "Open themes folder" opens it, or says where it is (${opened})`);
  mkdirSync(join(home, 'themes', 'Dropped-In-main'));
  writeFileSync(join(home, 'themes', 'Dropped-In-main', 'skin.json'), JSON.stringify({ name: 'Dropped In', Patches: [{ MatchRegexString: '^Steam$', TargetCss: 'a.css' }] }));
  writeFileSync(join(home, 'themes', 'Dropped-In-main', 'a.css'), 'html { --dropped: 1; }');
  const appeared = await page.waitForSelector('.pkg[data-id="theme:dropped-in"]', { timeout: 8000 }).then(() => true, () => false);
  check(appeared, 'library: a theme folder dropped into themes/ appears without a restart');
  await page.screenshot({ path: join(out, 'library-folder.png') });

  // A Millennium theme: on, its CSS runs; its scripts wait in Trust.
  await page.locator('.pkg[data-id="theme:moon-dust"] .switch').click();
  await later();
  await page.waitForFunction(() => document.querySelector('.pkg[data-id="theme:moon-dust"] .chip[data-risk="elevated"]')?.textContent === 'scripts off');
  check(true, 'millennium theme: on, with its scripts waiting ("scripts off")');
  await page.click('.nav a[data-route="trust"]');
  const listed = await page.waitForFunction(() => [...document.querySelectorAll('[data-view="trust"] .pending-row')].some((r) => r.textContent.includes('Moon Dust') && r.textContent.includes('main-world')), null, { timeout: 5000 }).then(() => true, () => false);
  check(listed, 'millennium theme: Trust lists its scripts as waiting');
  await page.locator('[data-view="trust"] .pending-row', { hasText: 'Moon Dust' }).getByRole('button').click();
  check((await page.locator('#modal-title').textContent()) === "Run Moon Dust's scripts?", 'millennium theme: the dialog says what it allows');
  await page.fill('#confirm', 'moon-dust');
  await page.getByRole('button', { name: 'Allow scripts' }).click();
  await later();
  await page.waitForFunction(() => ![...document.querySelectorAll('[data-view="trust"] .pending-row')].some((r) => r.textContent.includes('Moon Dust')));
  check(true, 'millennium theme: allowing its scripts clears it from Trust and offers a restart');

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

  // ── System → Background ──
  await page.click('.nav a[data-route="system"]');
  const bg = page.locator('#background');
  await bg.waitFor();
  check((await bg.innerText()).includes('keeps your themes and plugins on') && await bg.getByRole('button', { name: 'Quit Stellar' }).isVisible(), 'system: Background explains Stellar stays on, with a Quit button');
  await bg.getByRole('button', { name: 'Quit Stellar' }).click();
  await page.waitForSelector('#modal-title');
  const focused = await page.waitForFunction(() => document.activeElement?.textContent === 'Keep running', null, { timeout: 2000 }).then(() => true, () => false);
  check((await page.locator('#modal-title').textContent()) === 'Quit Stellar?' && focused, 'quit: asks first, with "Keep running" focused');
  await page.getByRole('button', { name: 'Keep running' }).click();
  await page.waitForTimeout(500);
  check(!daemon.exitCode && daemon.exitCode !== 0, 'quit: "Keep running" leaves Stellar running');

  // ── System → Updates ──
  const upd = page.locator('[data-view="system"] .section', { hasText: 'Updates' });
  await upd.waitFor();
  const text = await upd.innerText();
  check(/INSTALLED\s*v\d+\./i.test(text) && text.includes('v9.9.0 · new') && text.includes('Check for updates when Stellar starts'), 'system: Updates shows installed and latest versions');
  await upd.locator('.switch').click();
  await page.waitForFunction(() => document.querySelector('[data-view="system"] [aria-labelledby="auto-update-label"]').getAttribute('aria-checked') === 'false');
  // The switch flips at once; the save lands a moment later.
  let saved = false;
  for (let i = 0; i < 40 && !saved; i++) {
    saved = readFileSync(join(home, 'config.toml'), 'utf8').includes('check-updates = false');
    if (!saved) await page.waitForTimeout(100);
  }
  check(saved, 'system: turning checks off is saved to config.toml');
  await upd.locator('.switch').click();
  await page.waitForFunction(() => document.querySelector('[data-view="system"] [aria-labelledby="auto-update-label"]').getAttribute('aria-checked') === 'true');
  await upd.getByRole('button', { name: 'Check now' }).click();
  await page.waitForSelector('.toast');
  await page.screenshot({ path: join(out, 'system-updates.png'), fullPage: false });
  check(await upd.getByRole('button', { name: 'Update to v9.9.0' }).isVisible(), 'system: offers the update');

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
  // Closing saves what was typed a moment before, even with a { still open.
  await desk.locator('.nav a[data-route="css"]').click();
  await desk.waitForFunction(() => document.querySelector('.qc-area')?.readOnly === false);
  await desk.locator('.qc-area').click();
  await desk.keyboard.press('Control+End');
  await desk.keyboard.type('i { /* last words');
  await desk.locator('[data-win="close"]').click();
  await desk.waitForFunction(() => window.__sent.includes('win:close'));
  check(readFileSync(join(home, 'quick.css'), 'utf8').includes('last words'), 'desktop: closing the window saves the last of the Quick CSS first');
  await sent();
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
  const lonely = spawn(bin, ['--color', 'never', '--endpoint', '127.0.0.1:1', 'run', '--panel'], { env: { ...process.env, STELLAR_HOME: home2, STELLAR_NO_UPDATE_CHECK: '1' } });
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

    // Quit, from the desktop app: the engine stops and the window is told to close.
    const exited = new Promise((r) => lonely.once('exit', (code) => r(code)));
    const app2 = await browser.newPage({ viewport: { width: 1280, height: 800 } });
    app2.on('pageerror', (e) => errors.push('quit: ' + e.message));
    await app2.addInitScript(() => { window.__stellarShell = 'desktop'; window.__sent = []; window.ipc = { postMessage: (m) => window.__sent.push(m) }; });
    await app2.goto(url2);
    await app2.waitForSelector('#boot[hidden]', { state: 'attached', timeout: 15000 });
    await app2.click('.nav a[data-route="system"]');
    await app2.locator('#background').waitFor();
    check((await app2.locator('#background').innerText()).includes('Closing this window keeps Stellar running'), 'desktop: Background says closing the window keeps Stellar running');
    await app2.locator('#background').getByRole('button', { name: 'Quit Stellar' }).click();
    await app2.locator('.modal').getByRole('button', { name: 'Quit Stellar' }).click();
    const code = await Promise.race([exited, new Promise((r) => setTimeout(() => r('timeout'), 15000))]);
    check(code === 0, `quit: the engine cleans up and exits 0 (${code})`);
    await app2.waitForFunction(() => window.__sent.includes('win:close'), null, { timeout: 5000 }).catch(() => {});
    const sentQuit = await app2.evaluate(() => window.__sent);
    check(sentQuit.includes('win:close'), `quit: the desktop window is told to close (${sentQuit.join(', ')}; ${await app2.locator('.toast').allInnerTexts()})`);
  } finally {
    if (lonely.exitCode === null && lonely.signalCode === null) {
      lonely.kill('SIGTERM');
      await new Promise((r) => lonely.once('exit', r));
    }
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
