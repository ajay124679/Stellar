// Stellar plugin SDK — injected ahead of each plugin block, inside the
// plugin's own isolated world ("stellar:plugin:<id>"). Same DOM as Steam,
// separate JS globals. `CFG` is supplied by the host.
//
// This file is wrapped by the host; it must not declare globals except via
// `globalThis.__stellar*` names.

const CFG = __STELLAR_CONFIG__;
const W = globalThis;
const reg = (W.__stellarPlugin ||= { instances: new Map(), pending: new Map(), seq: 0, guarded: false });
// A Steam Store or Community page (signed in), not one of Steam's windows:
// in-page requests and cookies stay blocked here whatever is granted.
const onWeb = /^https?:$/.test(location.protocol)
  && !['steamloopback.host', '127.0.0.1', 'localhost'].includes(location.hostname);
const has = (p) => CFG.permissions.includes(p) && !(onWeb && (p === 'network' || p === 'cookies'));
const tag = '[stellar:' + CFG.id + ']';

// ── One instance per block; an updated block replaces its predecessor ──
const previous = reg.instances.get(CFG.block);
if (previous) previous.unload('update');

// ── Guards (once per world): defence in depth, not a sandbox ────────────
if (!reg.guarded) {
  reg.guarded = true;
  const deny = (what, perm) => function () {
    throw new Error(tag + ' ' + what + (perm ? ' requires the "' + perm + '" permission' : ' is not available to plugins; use stellar.storage'));
  };
  const lock = (obj, name, desc) => {
    try { Object.defineProperty(obj, name, Object.assign({ configurable: false }, desc)); } catch (_) { /* best effort */ }
  };
  if (!has('network')) {
    for (const name of ['fetch', 'XMLHttpRequest', 'WebSocket', 'EventSource']) lock(W, name, { value: deny(name, 'network'), writable: false });
    if (W.Navigator && Navigator.prototype.sendBeacon) lock(Navigator.prototype, 'sendBeacon', { value: deny('sendBeacon', 'network'), writable: false });
  }
  if (!has('cookies')) {
    const d = deny('document.cookie', 'cookies');
    lock(Document.prototype, 'cookie', { get: d, set: d });
  }
  // Steam's own origin storage is never exposed to plugins.
  for (const name of ['localStorage', 'sessionStorage', 'indexedDB']) lock(W, name, { get: deny(name, null) });
  if (!has('dom-write')) {
    const methods = {
      Node: ['appendChild', 'insertBefore', 'removeChild', 'replaceChild'],
      Element: ['remove', 'append', 'prepend', 'after', 'before', 'replaceWith', 'replaceChildren', 'setAttribute',
        'removeAttribute', 'toggleAttribute', 'insertAdjacentHTML', 'insertAdjacentElement', 'insertAdjacentText'],
    };
    for (const [iface, names] of Object.entries(methods)) {
      for (const n of names) lock(W[iface].prototype, n, { value: deny(iface + '.' + n, 'dom-write'), writable: false });
    }
    for (const [iface, prop] of [['Element', 'innerHTML'], ['Element', 'outerHTML'], ['Node', 'textContent'], ['HTMLElement', 'innerText']]) {
      const desc = Object.getOwnPropertyDescriptor(W[iface].prototype, prop);
      if (desc && desc.get) lock(W[iface].prototype, prop, { get: desc.get, set: deny(iface + '.' + prop + ' =', 'dom-write') });
    }
  }
}

// ── Host channel ────────────────────────────────────────────────────────
// The binding name is unique per plugin and only exists in this world.
const binding = W[CFG.binding];
const send = (op, args) => new Promise((resolve, reject) => {
  if (typeof binding !== 'function') return reject(new Error(tag + ' host channel unavailable'));
  const id = ++reg.seq;
  const timer = setTimeout(() => { if (reg.pending.delete(id)) reject(new Error(tag + ' host did not answer ' + op)); }, 10000);
  reg.pending.set(id, { resolve, reject, timer });
  binding(JSON.stringify({ id, op, args }));
});
const notify = (op, args) => { if (typeof binding === 'function') binding(JSON.stringify({ id: 0, op, args })); };
W.__stellarResolve = (id, ok, value) => {
  const p = reg.pending.get(id);
  if (!p) return false;
  reg.pending.delete(id);
  clearTimeout(p.timer);
  ok ? p.resolve(value) : p.reject(new Error(tag + ' ' + value));
  return true;
};

// ── Lifecycle ───────────────────────────────────────────────────────────
const listeners = { library: [], game: [], navigate: [], unload: [] };
const cleanups = [];
const page = { kind: CFG.page.kind, title: document.title, url: location.href };
let lastUrl = null;
let alive = true;

const emit = (kind, payload) => {
  for (const cb of listeners[kind].slice()) {
    try { cb(payload); } catch (e) { console.error(tag, kind, 'handler failed:', e); }
  }
};
const route = (url) => {
  // Addresses Stellar makes up for pages it recognised on screen (below).
  const seen = /^steam:\/\/library\/app\/(\d+)/.exec(url);
  if (seen) return { type: 'game', appId: Number(seen[1]) };
  if (url.startsWith('steam://library')) return { type: 'library' };
  const game = CFG.routes.game ? new RegExp(CFG.routes.game).exec(url) : null;
  if (game) return { type: 'game', appId: Number(game[1]) };
  if (CFG.routes.library && url.includes(CFG.routes.library)) return { type: 'library' };
  return { type: 'other' };
};
const visit = (url) => {
  if (!alive || url === lastUrl) return;
  const prev = lastUrl;
  lastUrl = url;
  page.url = url;
  const r = route(url);
  turnPage(r);
  emit('navigate', { url, previous: prev });
  if (r.type === 'library') emit('library', { url });
  else if (r.type === 'game') emit('game', { appId: r.appId, url });
};

// Set below: checks the screen for the page (main window only).
let lookSoon = () => {};

const instance = {
  dispatch(event, data) {
    if (event === 'navigate' || event === 'page') {
      if (data && data.kind) { page.kind = data.kind; lookSoon(); }
      if (data && data.title) page.title = data.title;
      if (data && data.url) visit(data.url);
    } else if (event === 'unload') instance.unload(data && data.reason || 'unload');
  },
  unload(reason) {
    if (!alive) return;
    emit('unload', { reason });
    alive = false;
    for (const f of cleanups.splice(0)) { try { f(); } catch (_) {} }
    for (const k of Object.keys(listeners)) listeners[k].length = 0;
    reg.instances.delete(CFG.block);
  },
};
reg.instances.set(CFG.block, instance);

W.__stellarDispatch = (event, data) => { for (const i of [...reg.instances.values()]) i.dispatch(event, data); return true; };
W.__stellarUnload = (reason) => { for (const i of [...reg.instances.values()]) i.unload(reason); return true; };

if (W.navigation && typeof W.navigation.addEventListener === 'function') {
  const onEntry = () => visit(location.href);
  W.navigation.addEventListener('currententrychange', onEntry);
  cleanups.push(() => W.navigation.removeEventListener('currententrychange', onEntry));
}
const start = () => visit(location.href);
if (document.readyState === 'loading') {
  document.addEventListener('DOMContentLoaded', start, { once: true });
  cleanups.push(() => document.removeEventListener('DOMContentLoaded', start));
} else {
  queueMicrotask(start); // after the plugin has registered its handlers
}

// Steam's main window keeps one address (about:blank?createflags=…) whatever
// it shows, so where the address doesn't say, the page is read from what's on
// screen: a game's page shows its banner, an image at …/apps/<id>/…library_hero…
// (Steam's own art URLs, not its class names), and the rest of the library
// its list of games down the left (react-virtualized's class name, which is
// plain text). Reported as steam://library/…; the Store, Community and
// anything else as steam://other.
{
  const HERO = /\/(?:apps|assets)\/(\d+)\/(?:[^/?#"')]+\/)*library_hero/;
  let timer = 0, watching = false;
  const watch = new MutationObserver(() => soon());
  const look = () => {
    timer = 0;
    if (!alive || !document.documentElement) return;
    // Other windows: nothing to watch (their kind arrives just after start).
    if (page.kind && page.kind !== 'main-window') { if (watching) { watch.disconnect(); watching = false; } return; }
    if (!watching) {
      watch.observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ['src'] });
      watching = true;
    }
    if (page.kind !== 'main-window' || route(location.href).type !== 'other') return;
    let id = null;
    for (const el of document.querySelectorAll('img[src*="library_hero"], [style*="library_hero"]')) {
      const m = HERO.exec(el.getAttribute('src') || el.getAttribute('style') || '');
      if (m) { id = m[1]; break; }
    }
    visit(id ? 'steam://library/app/' + id : gameList() ? 'steam://library/home' : 'steam://other');
  };
  const gameList = () => [...document.querySelectorAll('.ReactVirtualized__List')].some((el) => {
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 60 && r.left < innerWidth / 4;
  });
  const soon = () => { if (!timer && alive) timer = setTimeout(look, 120); };
  lookSoon = soon;
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', soon, { once: true });
  else soon();
  cleanups.push(() => { watch.disconnect(); clearTimeout(timer); });
}

// ── Pills: small labels on a game's banner (stellar.ui.pill) ────────────
// Every plugin's pills share one row in the page, so they line up whoever
// drew them. The row is plain DOM; each plugin runs this same code, and any
// of them may place it.
const UI_CSS = `
  :host { all: initial; color-scheme: dark;
    --accent: var(--stellar-accent, var(--aika-accent-bright, rgb(var(--st-accent-1, 159, 216, 255))));
    --surface: var(--stellar-surface, var(--aika-bg-elevated, rgb(var(--st-color-1, 8, 12, 22))));
    --text: var(--stellar-text, var(--aika-fg, #eef3fb));
    --muted: color-mix(in srgb, var(--text) 64%, transparent);
    --line: color-mix(in srgb, var(--text) 13%, transparent);
    --fill: color-mix(in srgb, var(--text) 8%, transparent);
    --font: var(--stellar-font, var(--aika-font-ui, "Inter", "Geist", "Segoe UI", system-ui, sans-serif)); }
  :host([hidden]) { display: none !important; }
  * { box-sizing: border-box; }
  .wrap { font: 500 12px/1.35 var(--font); color: var(--text); }
  .pill, .btn { all: unset; box-sizing: border-box; cursor: pointer; }
  .pill { display: flex; gap: 7px; align-items: center; height: 27px; padding: 0 10px 0 8px; border-radius: 999px;
    white-space: nowrap; background: color-mix(in srgb, var(--surface) 74%, transparent); border: 1px solid var(--line);
    backdrop-filter: blur(14px) saturate(1.2); box-shadow: 0 4px 16px rgb(0 0 0 / 0.28);
    transition: background 140ms ease, border-color 140ms ease; }
  .pill:hover, .wrap.open .pill { background: color-mix(in srgb, var(--surface) 90%, transparent);
    border-color: color-mix(in srgb, var(--text) 26%, transparent); }
  .pill svg { width: 13px; height: 13px; flex: none; color: var(--accent); }
  .main { font-weight: 600; font-variant-numeric: tabular-nums; }
  .sub { color: var(--muted); }
  .sub:empty { display: none; }
  .card { position: fixed; left: 0; top: 0; min-width: 210px; max-width: calc(100vw - 16px); padding: 12px 14px;
    overflow: auto; border-radius: 12px; background: color-mix(in srgb, var(--surface) 95%, transparent);
    border: 1px solid var(--line); box-shadow: 0 12px 32px rgb(0 0 0 / 0.45); backdrop-filter: blur(14px);
    scrollbar-width: thin; scrollbar-color: var(--line) transparent;
    visibility: hidden; opacity: 0; transition: opacity 120ms ease, visibility 0s 120ms; }
  .wrap.near .card, .wrap.open .card { visibility: visible; opacity: 1; transition: opacity 120ms ease; }
  h2 { margin: 0 0 8px; font-size: 12px; font-weight: 600; }
  p { margin: 0; color: var(--muted); font-weight: 400; }
  dl { display: grid; grid-template-columns: 1fr auto; gap: 5px 16px; margin: 0; }
  dt { color: var(--muted); }
  dd { margin: 0; text-align: right; font-variant-numeric: tabular-nums; }
  .btn { display: inline-flex; align-items: center; justify-content: center; gap: 6px; min-height: 28px; padding: 0 12px;
    border-radius: 8px; background: var(--fill); border: 1px solid var(--line); text-align: center;
    transition: background 140ms ease, border-color 140ms ease; }
  .btn:hover { background: color-mix(in srgb, var(--text) 15%, transparent); }
  .btn[aria-pressed="true"], .btn.primary { background: color-mix(in srgb, var(--accent) 24%, transparent);
    border-color: color-mix(in srgb, var(--accent) 55%, transparent); }
  .btn.primary:hover { background: color-mix(in srgb, var(--accent) 36%, transparent); }
  .btn[disabled] { opacity: 0.45; pointer-events: none; }
  .link { margin-top: 10px; width: 100%; }
  :focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  @media (prefers-reduced-motion: reduce) { * { transition: none !important; animation: none !important; } }
`;
const GAP = 16;
const TOP_BAR = 72; // Steam's own header, which the row stays clear of
const pills = new Set();
let pageNow = { type: 'other' };
const important = (el, styles) => { for (const [k, v] of Object.entries(styles)) el.style.setProperty(k, v, 'important'); };
const heroOf = (appId) => {
  for (const el of document.querySelectorAll('img[src*="library_hero"]')) {
    if (el.getAttribute('src').includes('/' + appId + '/') && el.getBoundingClientRect().width > 0) return el;
  }
  return null;
};
let heroSeen = null;
let heroSize = null;
const placeRow = () => {
  const row = document.querySelector('[data-stellar-pills]');
  if (!row) return;
  const hero = pageNow.type === 'game' ? heroOf(pageNow.appId) : null;
  if (hero !== heroSeen) {
    heroSeen = hero;
    if (heroSize) heroSize.disconnect();
    heroSize = hero && new ResizeObserver(() => placeSoon());
    if (hero) heroSize.observe(hero);
  }
  const r = hero && hero.getBoundingClientRect();
  if (r && r.width > 0 && r.height > 0) {
    // The banner's bottom-right corner, or the window's while it is taller.
    const right = Math.min(r.right, innerWidth);
    const bottom = Math.min(r.bottom, innerHeight) - GAP;
    important(row, { right: Math.round(innerWidth - right + GAP) + 'px', bottom: Math.round(innerHeight - bottom) + 'px', top: 'auto',
      'max-width': Math.max(120, Math.round(right - Math.max(r.left, 0) - 2 * GAP)) + 'px',
      // Scrolled away with its banner.
      visibility: bottom - 27 < TOP_BAR ? 'hidden' : 'visible' });
  } else if (pageNow.type === 'game') {
    important(row, { right: '24px', top: '96px', bottom: 'auto', 'max-width': 'calc(100vw - 48px)', visibility: 'visible' });
  } else {
    important(row, { right: '24px', top: 'auto', bottom: '64px', 'max-width': 'calc(100vw - 48px)', visibility: 'visible' });
  }
  for (const p of pills) p.fit();
};
let placing = 0;
const placeSoon = () => { if (!placing) placing = requestAnimationFrame(() => { placing = 0; if (alive) placeRow(); }); };
const pillsOn = () => {
  if (pills.size) return;
  addEventListener('resize', placeSoon, { passive: true });
  document.addEventListener('scroll', placeSoon, { capture: true, passive: true });
};
cleanups.push(() => {
  removeEventListener('resize', placeSoon);
  document.removeEventListener('scroll', placeSoon, { capture: true });
  cancelAnimationFrame(placing);
  if (heroSize) heroSize.disconnect();
});
// A new page: pills made for the last one go, before its handlers run.
const turnPage = (r) => {
  if (pageNow.type === r.type && pageNow.appId === r.appId) return;
  pageNow = r;
  for (const p of pills) p.hide();
  placeSoon();
};

/**
 * A pill with a card that opens on hover, or stays open on a click.
 * `order` places it in the row (low is rightmost), `css` styles the card.
 */
const pill = ({ icon = '', order = 50, css = '', label = CFG.id } = {}) => {
  const host = document.createElement('div');
  host.setAttribute('data-stellar-plugin', CFG.id);
  host.hidden = true;
  important(host, { position: 'static', margin: '0', transform: 'none', 'pointer-events': 'auto', order: String(-order) });
  const root = host.attachShadow({ mode: 'open' });
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(UI_CSS + css);
  root.adoptedStyleSheets = [sheet];
  root.innerHTML = '<div class="wrap"><button type="button" class="pill" aria-expanded="false" aria-controls="card">' + icon
    + '<span class="main"></span><span class="sub"></span></button><div class="card" id="card" role="group"></div></div>';
  const q = (sel) => root.querySelector(sel);
  const wrap = q('.wrap'), button = q('.pill'), card = q('.card');
  card.setAttribute('aria-label', label);

  const attach = () => {
    let row = document.querySelector('[data-stellar-pills]');
    if (!row) {
      row = document.createElement('div');
      row.setAttribute('data-stellar-pills', '');
      important(row, { position: 'fixed', left: 'auto', display: 'flex', 'flex-wrap': 'wrap-reverse', 'justify-content': 'flex-end', gap: '8px',
        margin: '0', padding: '0', width: 'auto', height: 'auto', transform: 'none', 'pointer-events': 'none', 'z-index': '2147483644' });
      document.body.appendChild(row);
    }
    if (host.parentNode !== row) row.appendChild(host);
  };
  const showing = () => wrap.classList.contains('open') || wrap.classList.contains('near');
  // Above the pill, or below it when there's more room; always on screen.
  const fit = () => {
    if (host.hidden || !showing()) return;
    const b = button.getBoundingClientRect();
    const above = b.top - 16, below = innerHeight - b.bottom - 16;
    card.style.maxHeight = 'none';
    const up = card.offsetHeight <= above || above >= below;
    card.style.maxHeight = Math.max(80, up ? above : below) + 'px';
    const w = card.offsetWidth, h = card.offsetHeight;
    card.style.left = Math.round(Math.min(Math.max(b.right - w, 8), innerWidth - w - 8)) + 'px';
    card.style.top = Math.round(up ? b.top - 8 - h : b.bottom + 8) + 'px';
  };
  const pin = (on) => {
    wrap.classList.toggle('open', on);
    if (!on) wrap.classList.remove('near');
    button.setAttribute('aria-expanded', String(on));
    fit();
  };
  let leaving = 0;
  const near = (on) => {
    clearTimeout(leaving);
    if (on) { wrap.classList.add('near'); fit(); if (self.onOpen) self.onOpen(); }
    else leaving = setTimeout(() => wrap.classList.remove('near'), 160); // long enough to cross to the card
  };
  wrap.addEventListener('pointerenter', () => near(true));
  wrap.addEventListener('pointerleave', () => near(false));
  button.addEventListener('click', (e) => {
    e.stopPropagation();
    const on = !wrap.classList.contains('open');
    pin(on);
    if (on && self.onOpen) self.onOpen();
  });
  // Steam's window-wide shortcuts don't hear keys meant for the card.
  for (const type of ['keydown', 'keyup', 'keypress']) {
    host.addEventListener(type, (e) => {
      if (type === 'keydown' && e.key === 'Escape' && showing()) { pin(false); button.focus(); }
      if (!e.ctrlKey && !e.altKey && !e.metaKey) e.stopPropagation();
    });
  }
  const outside = (e) => { if (!e.composedPath().includes(host)) pin(false); };
  document.addEventListener('pointerdown', outside, true);

  const self = {
    host, button, card, fit,
    /** Called when the card opens, by hover or click. */
    onOpen: null,
    /** What the pill says: a value, and an aside in a quieter tone. */
    text(main, sub = '') {
      q('.main').textContent = main;
      q('.sub').textContent = sub;
      button.setAttribute('aria-label', [label, main, sub].filter(Boolean).join(', '));
    },
    show() {
      attach(); // again, should the page have dropped it
      host.hidden = false;
      placeRow();
      fit();
    },
    hide() { host.hidden = true; pin(false); },
    close() { pin(false); },
  };
  attach();
  pillsOn();
  pills.add(self);
  cleanups.push(() => {
    clearTimeout(leaving);
    document.removeEventListener('pointerdown', outside, true);
    const row = host.parentNode;
    host.remove();
    if (row && !row.childElementCount) row.remove();
    pills.delete(self);
  });
  return self;
};

// Steam opens its own steam:// links by sending the window to them.
const steamLink = (what, url) => {
  if (navigator.userActivation && !navigator.userActivation.isActive) throw new Error(tag + ' ' + what + ' needs a click or key press');
  location.href = url;
};

const subscribe = (kind) => (cb) => {
  if (typeof cb !== 'function') throw new TypeError(tag + ' expected a function');
  listeners[kind].push(cb);
  // Late subscribers still hear about the page they are on.
  if (lastUrl !== null && kind !== 'unload') {
    const r = route(lastUrl);
    if (kind === 'navigate') queueMicrotask(() => alive && cb({ url: lastUrl, previous: null }));
    if (kind === 'library' && r.type === 'library') queueMicrotask(() => alive && cb({ url: lastUrl }));
    if (kind === 'game' && r.type === 'game') queueMicrotask(() => alive && cb({ appId: r.appId, url: lastUrl }));
  }
  return () => { const i = listeners[kind].indexOf(cb); if (i >= 0) listeners[kind].splice(i, 1); };
};

const sdk = Object.freeze({
  id: CFG.id,
  version: CFG.version,
  permissions: Object.freeze(CFG.permissions.slice()),
  page,
  onLibraryLoad: subscribe('library'),
  onGamePageLoad: subscribe('game'),
  onNavigate: subscribe('navigate'),
  onUnload: subscribe('unload'),
  /** Register a cleanup that runs on unload (listeners, observers, timers). */
  addCleanup(fn) { if (typeof fn === 'function') cleanups.push(fn); },
  storage: Object.freeze({
    get: (key) => send('storage.get', { key: String(key) }),
    set: (key, value) => send('storage.set', { key: String(key), value: value === undefined ? null : value }),
    remove: (key) => send('storage.remove', { key: String(key) }),
    keys: () => send('storage.keys', {}),
  }),
  /** Read-only facts from Steam's library files (needs "library"). */
  steam: Object.freeze({
    appSize: (appId) => send('steam.appSize', { appId: Number(appId) }),
    /** Installed and played games, with names and playtime. */
    games: () => send('steam.games', {}),
    /** One game's achievements, or null when Steam has none stored. */
    achievements: (appId) => send('steam.achievements', { appId: Number(appId) }),
    /** Unlocked and total for every game Steam has counted. */
    achievementProgress: () => send('steam.achievementProgress', {}),
    /** When a game was bought and how long it's been played, or null. */
    purchase: (appId) => send('steam.purchase', { appId: Number(appId) }),
    /** The same for every game bought or released in the last 30 days. */
    recentPurchases: () => send('steam.recentPurchases', {}),
    /** Goes to a game's library page; only from a click or key press. */
    showGame: (appId) => {
      if (!has('library')) throw new Error(tag + ' showGame requires the "library" permission');
      if (!(Number(appId) > 0)) throw new Error(tag + ' showGame needs a numeric appId');
      steamLink('showGame', 'steam://nav/games/details/' + Number(appId));
    },
    /** Opens Steam Support's page about a game, in Steam; only from a click or key press. */
    showSupport: (appId) => {
      if (!has('library')) throw new Error(tag + ' showSupport requires the "library" permission');
      if (!(Number(appId) > 0)) throw new Error(tag + ' showSupport needs a numeric appId');
      steamLink('showSupport', 'steam://url/HelpAppPage/' + Number(appId));
    },
    /** Opens the game's folder; only in response to a click or key press. */
    openInstallFolder: (appId) => (navigator.userActivation && !navigator.userActivation.isActive)
      ? Promise.reject(new Error(tag + ' openInstallFolder needs a click or key press'))
      : send('steam.openInstallFolder', { appId: Number(appId) }),
  }),
  /** HTTPS GET through Stellar (needs "network"): public hosts only, no cookies. */
  net: Object.freeze({
    get: (url, options = {}) => send('net.get', { url: String(url), headers: options.headers || {} }),
  }),
  /** UI that matches the theme and other plugins (needs "dom-write"). */
  ui: Object.freeze({
    pill,
    /** Opens an https page in the user's own browser; only from a click or key press. */
    openLink: (url) => {
      const u = new URL(String(url));
      if (u.protocol !== 'https:') throw new Error(tag + ' openLink takes an https address');
      steamLink('openLink', 'steam://openurl_external/' + u.href);
    },
  }),
  log: Object.freeze({
    info: (...a) => notify('log', { level: 'info', message: a.map(String).join(' ') }),
    warn: (...a) => notify('log', { level: 'warn', message: a.map(String).join(' ') }),
    error: (...a) => notify('log', { level: 'error', message: a.map(String).join(' ') }),
  }),
});

// ── Run the plugin block ────────────────────────────────────────────────
__STELLAR_PLUGIN_FILES__
