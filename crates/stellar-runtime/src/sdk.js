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
  emit('navigate', { url, previous: prev });
  const r = route(url);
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
// (Steam's own art URLs, not its class names). Reported as steam://library/…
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
    visit(id ? 'steam://library/app/' + id : 'steam://library/home');
  };
  const soon = () => { if (!timer && alive) timer = setTimeout(look, 120); };
  lookSoon = soon;
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', soon, { once: true });
  else soon();
  cleanups.push(() => { watch.disconnect(); clearTimeout(timer); });
}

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
    /** Opens the game's folder; only in response to a click or key press. */
    openInstallFolder: (appId) => (navigator.userActivation && !navigator.userActivation.isActive)
      ? Promise.reject(new Error(tag + ' openInstallFolder needs a click or key press'))
      : send('steam.openInstallFolder', { appId: Number(appId) }),
  }),
  /** HTTPS GET through Stellar (needs "network"): public hosts only, no cookies. */
  net: Object.freeze({
    get: (url, options = {}) => send('net.get', { url: String(url), headers: options.headers || {} }),
  }),
  log: Object.freeze({
    info: (...a) => notify('log', { level: 'info', message: a.map(String).join(' ') }),
    warn: (...a) => notify('log', { level: 'warn', message: a.map(String).join(' ') }),
    error: (...a) => notify('log', { level: 'error', message: a.map(String).join(' ') }),
  }),
});

// ── Run the plugin block ────────────────────────────────────────────────
__STELLAR_PLUGIN_FILES__
