// Stellar control panel: state, routing, atmosphere and interactions.

import * as api from './api.js';
import * as motion from './motion.js';
import * as views from './views.js';
import { h, mount } from './dom.js';
import { loadModel, GalaxyRenderer } from './galaxy.js';
import { Snow } from './snow.js';

const $ = (s) => document.querySelector(s);
const ROUTES = ['overview', 'library', 'trust', 'activity', 'system'];
const TITLES = { overview: 'Overview', library: 'Library', trust: 'Trust', activity: 'Activity', system: 'System' };

const app = {
  state: null,
  linkUp: false,
  route: 'overview',
  galaxy: null,
  snow: null,
  lenis: null,
  ui: {
    steam: null,       // 'not-running' | 'debugging' | 'needs-restart', while waiting for Steam
    steamBusy: false,
    open: new Set(),
    libraryFilter: 'all',
    logFilter: 'all',
    featured: [],        // themes Stellar can download for you
    getting: null,       // the one being downloaded
    async getFeatured(f) {
      app.ui.getting = f.name;
      render(false);
      try {
        const r = await api.post(`/featured/${f.name}/get`);
        toast(`${f.title} v${r.version} is installed. Switch it on below`, 'ok');
      } catch (e) {
        toast(`Couldn't get ${f.title}: ${e.message}`, 'error');
      }
      app.ui.getting = null;
      await refreshFeatured();
    },
    setFilter(f) { app.ui.libraryFilter = f; render(false); },
    setLogFilter(f) { app.ui.logFilter = f; render(false); },
    expand(id, row, btn) {
      const open = !app.ui.open.has(id);
      open ? app.ui.open.add(id) : app.ui.open.delete(id);
      row.toggleAttribute('data-open', open);
      btn.setAttribute('aria-expanded', String(open));
      motion.expand(row.querySelector('.pkg-body'), open);
    },
    async toggle(pkg, el) {
      const on = !pkg.enabled;
      motion.press(el);
      el.setAttribute('aria-checked', String(on));
      motion.knob(el, on);
      el.disabled = true;
      try {
        await api.post(`/packages/${encodeURIComponent(pkg.id)}/${on ? 'enable' : 'disable'}`);
        toast(`${pkg.name} ${on ? 'enabled' : 'disabled'}`, 'ok');
        if (pkg.exclusive) confirmFreshStart(pkg, on);
      } catch (e) {
        el.setAttribute('aria-checked', String(!on));
        motion.knob(el, !on);
        toast(e.message, 'error');
      } finally {
        el.disabled = false;
      }
    },
    review(pkg) { openGrant(pkg); },
    update: null,      // what the daemon knows about newer releases
    updateCardClosed: false,
    openUpdate() { openUpdate(); },
    async checkUpdate() {
      if (app.update) { app.update = { ...app.update, checking: true }; applyUpdate(); }
      try {
        app.update = await api.post('/update/check');
        if (app.update.error) toast(`Couldn't check for updates: ${app.update.error}`, 'error');
        else if (!app.update.available) toast(`You're up to date (v${app.update.current})`, 'ok');
      } catch (e) { toast(e.message, 'error'); }
      applyUpdate();
    },
    async setBackground(el, what) {
      const on = el.getAttribute('aria-checked') !== 'true';
      motion.press(el);
      el.setAttribute('aria-checked', String(on));
      motion.knob(el, on);
      try {
        const r = await api.post(`/system/${what}/${on ? 'on' : 'off'}`);
        if (what === 'startup') {
          app.ui.system = { ...app.ui.system, startup: r.startup };
          toast(on ? 'Stellar starts in the background when you sign in' : 'Stellar no longer starts when you sign in', 'ok');
        } else {
          app.ui.system = { ...app.ui.system, steamReady: r.ready };
          if (r.restart_needed) {
            askRestart('Steam starts ready', 'Restart Steam once to finish?',
              'From now on Steam turns on debugging by itself, however it\'s opened. The Steam that\'s open now started before that, so it needs one restart.');
          } else {
            toast(on ? 'Steam now starts ready for Stellar' : 'Steam starts as usual again', 'ok');
          }
        }
      } catch (e) {
        el.setAttribute('aria-checked', String(!on));
        motion.knob(el, !on);
        toast(e.message, 'error');
      }
    },
    quit() { confirmQuit(); },
    async openFolder(which) {
      try {
        const r = await api.post(`/open/${which}`);
        if (r.opened) toast(`Your ${which} folder is open. Drag ${which === 'themes' ? 'a theme' : 'a plugin'} in and it appears here`, 'ok');
        else toast(`Couldn't open a file manager. Your ${which} folder is ${r.dir}`, 'error');
      } catch (e) { toast(e.message, 'error'); }
    },
    async setAutoUpdate(el) {
      const on = el.getAttribute('aria-checked') !== 'true';
      motion.press(el);
      el.setAttribute('aria-checked', String(on));
      motion.knob(el, on);
      try {
        app.update = await api.post(`/update/auto/${on ? 'on' : 'off'}`);
        toast(on ? 'Stellar will check for updates when it starts' : 'Automatic update checks are off', 'ok');
      } catch (e) {
        el.setAttribute('aria-checked', String(!on));
        motion.knob(el, !on);
        toast(e.message, 'error');
      }
      applyUpdate();
    },
  },
};

// ── Rendering ──────────────────────────────────────────────────────────

function render(animate) {
  if (!app.state) return;
  const root = document.querySelector(`[data-view="${app.route}"]`);
  const r = app.route;
  const scrollY = app.lenis ? app.lenis.scroll : $('#scroller').scrollTop;
  if (r === 'overview') views.overview(root, app.state, app.linkUp, go, app.ui, steamAction);
  else if (r === 'library') views.library(root, app.state, app.ui);
  else if (r === 'trust') views.trust(root, app.state, app.ui);
  else if (r === 'activity') views.activity(root, app.state, app.ui);
  else views.system(root, app.state, app.linkUp, app.ui);
  // Restore the segmented thumbs without animating (they re-render).
  for (const seg of root.querySelectorAll('.segmented')) {
    const pressed = seg.querySelector('[aria-pressed="true"]');
    if (pressed) motion.thumb(seg.querySelector('.thumb'), pressed, { instant: true });
  }
  for (const sw of root.querySelectorAll('.switch')) motion.knob(sw, sw.getAttribute('aria-checked') === 'true');
  if (animate) motion.enter(root.querySelectorAll('.reveal'));
  else if (app.lenis) app.lenis.scrollTo(scrollY, { immediate: true });
  renderLink();
}

function renderLink() {
  const s = views.phaseSummary(app.state, app.linkUp, app.ui.steam);
  const pill = $('#link');
  pill.dataset.state = s.tone;
  pill.querySelector('.label').textContent = s.label;
  const ep = app.state.status.endpoint;
  pill.querySelector('.detail').textContent = app.linkUp && ep ? `${ep.browser.split('/')[0]} · ${ep.addr}` : '';
  const beacon = $('.beacon');
  if (beacon.dataset.state !== s.tone) motion.beacon(beacon, s.tone);
  beacon.title = s.label;
}

// ── Routing ────────────────────────────────────────────────────────────

function routeFromHash() {
  const r = (location.hash.match(/^#\/(\w+)/) || [])[1];
  return ROUTES.includes(r) ? r : 'overview';
}

function go(route) {
  if (location.hash !== '#/' + route) location.hash = '#/' + route;
  else show(route);
}

function show(route, { initial = false } = {}) {
  app.route = route;
  for (const v of document.querySelectorAll('.view')) v.hidden = v.dataset.view !== route;
  for (const a of document.querySelectorAll('.nav a')) {
    if (a.dataset.route === route) a.setAttribute('aria-current', 'page'); else a.removeAttribute('aria-current');
  }
  $('#crumb').textContent = TITLES[route];
  document.title = route === 'overview' ? 'Stellar' : `${TITLES[route]} · Stellar`;
  motion.indicate($('.orbit-indicator'), document.querySelector(`.nav a[data-route="${route}"]`), { instant: initial });
  if (app.lenis) app.lenis.scrollTo(0, { immediate: true }); else $('#scroller').scrollTop = 0;
  motion.stage(app.galaxy, $('#galaxy'), route);
  if (!initial) render(true);
}

// ── Grant modal ────────────────────────────────────────────────────────

function openGrant(pkg) {
  const scrim = $('#scrim'), modal = $('#modal');
  const sensitive = pkg.permissions.filter((p) => pkg.needs.includes(p.name));
  const input = h('input', { id: 'confirm', autocomplete: 'off', spellcheck: 'false', 'aria-describedby': 'confirm-help' });
  const grant = h('button', { class: 'btn btn-primary', disabled: true, onclick: async () => {
    grant.disabled = true;
    try {
      for (const p of pkg.needs) await api.post(`/packages/${encodeURIComponent(pkg.id)}/grant/${p}`);
      toast(theme ? `${pkg.name}'s scripts are on` : `${pkg.name} can now run`, 'ok');
      close();
      // Theme scripts start cleanest on a fresh Steam window.
      if (theme && pkg.exclusive) confirmFreshStart(pkg, true);
    } catch (e) { toast(e.message, 'error'); grant.disabled = false; }
  } }, pkg.kind === 'theme' ? 'Allow scripts' : 'Grant and enable');
  const cancel = h('button', { class: 'btn btn-ghost', onclick: () => close() }, 'Cancel');
  input.addEventListener('input', () => { grant.disabled = input.value.trim() !== pkg.short_id; });
  const close = () => { motion.closeModal(scrim, modal); document.removeEventListener('keydown', onKey); };
  const onKey = (e) => { if (e.key === 'Escape') close(); if (e.key === 'Enter' && !grant.disabled) grant.click(); };
  const theme = pkg.kind === 'theme';
  mount(modal, 
    h('p', { class: 'eyebrow' }, theme ? 'Theme scripts' : 'Sensitive permission'),
    h('h2', { id: 'modal-title' }, theme ? `Run ${pkg.name}'s scripts?` : `Allow ${pkg.name}?`),
    theme
      ? h('p', {}, 'This Millennium theme comes with scripts for its animations and extras. They run inside Steam\'s own JavaScript, with access to its internal client APIs and your account data, the same as a plugin with ', h('code', {}, 'main-world'), '.')
      : sensitive.map((p) => h('p', {}, h('code', {}, p.name), ` lets it ${p.description}.`)),
    h('p', {}, 'Only grant this to code you have read or whose author you trust. You can revoke it any time with ', h('code', {}, `stellar revoke ${pkg.short_id} ${pkg.needs[0]}`), '.'),
    h('div', { class: 'field' }, h('label', { for: 'confirm' }, `Type ${pkg.short_id} to confirm`), input, h('span', { id: 'confirm-help', class: 'sr-only' }, 'The grant button enables once the id matches.')),
    h('div', { class: 'actions' }, cancel, grant));
  document.addEventListener('keydown', onKey);
  scrim.onclick = (e) => { if (e.target === scrim) close(); };
  motion.openModal(scrim, modal);
  setTimeout(() => input.focus(), 50);
}

// ── Steam ──────────────────────────────────────────────────────────────

// While Stellar waits for Steam, ask the daemon what Steam is actually doing,
// so the overview offers the right button (start, or restart with debugging).
let steamCheckedAt = 0;
async function refreshSteam() {
  const waiting = app.linkUp && app.state && app.state.status.phase.state === 'waiting';
  if (!waiting) {
    if (app.ui.steam !== null) { app.ui.steam = null; render(false); }
    return;
  }
  if (Date.now() - steamCheckedAt < 3000) return;
  steamCheckedAt = Date.now();
  try {
    const { state } = await api.getSteam();
    if (state !== app.ui.steam) { app.ui.steam = state; render(false); }
  } catch (_) { /* older daemon or transient error: keep the plain hint */ }
}

function steamAction(action) {
  if (action === 'restart') confirmRestart(); else startSteam();
}

async function startSteam() {
  app.ui.steamBusy = true;
  render(false);
  try {
    const r = await api.post('/steam/start');
    toast(r.outcome === 'already-debugging' ? 'Steam is already ready' : 'Steam is starting. Stellar connects on its own', 'ok');
  } catch (e) {
    toast(e.message, 'error');
  } finally {
    app.ui.steamBusy = false;
    steamCheckedAt = 0;
    render(false);
  }
}

function confirmRestart() {
  const scrim = $('#scrim'), modal = $('#modal');
  const restart = h('button', { class: 'btn btn-primary', onclick: () => { close(); startSteam(); } }, 'Restart Steam');
  const cancel = h('button', { class: 'btn btn-ghost', onclick: () => close() }, 'Cancel');
  const close = () => { motion.closeModal(scrim, modal); document.removeEventListener('keydown', onKey); };
  const onKey = (e) => { if (e.key === 'Escape') close(); };
  mount(modal,
    h('p', { class: 'eyebrow' }, 'Steam'),
    h('h2', { id: 'modal-title' }, 'Restart Steam with debugging?'),
    h('p', {}, 'Stellar closes Steam the normal way, then opens it again with debugging on so Stellar can connect. Downloads pick up where they left off.'),
    h('p', {}, h('strong', {}, 'Save and quit any game you\'re playing first.')),
    h('div', { class: 'actions' }, cancel, restart));
  document.addEventListener('keydown', onKey);
  scrim.onclick = (e) => { if (e.target === scrim) close(); };
  motion.openModal(scrim, modal);
  setTimeout(() => restart.focus(), 50);
}

// ── Updates ────────────────────────────────────────────────────────────
// The daemon asks GitHub when it starts (unless turned off). The panel shows
// a pill in the top bar while a newer version is out, a card once per
// version, and the details in a dialog.

async function refreshUpdate() {
  try { app.update = await api.getUpdate(); } catch (_) { return; /* older daemon */ }
  applyUpdate();
  if (app.update.checking) setTimeout(refreshUpdate, 1500);
}

function applyUpdate() {
  const u = app.update;
  app.ui.update = u;
  const available = !!(u && u.available && u.latest);
  const pill = $('#update-pill');
  pill.hidden = !available;
  if (available) {
    $('#update-pill-version').textContent = u.latest.version;
    const label = `Stellar ${u.latest.version} is available`;
    pill.setAttribute('aria-label', label);
    pill.title = label;
  }
  const wantCard = available && !u.dismissed && !app.ui.updateCardClosed;
  if (wantCard && !app.updateCard) showUpdateCard(u);
  else if (!wantCard && app.updateCard) { motion.toastOut(app.updateCard); app.updateCard = null; }
  if (app.route === 'system') render(false);
}

function showUpdateCard(u) {
  const r = u.latest;
  const later = h('button', { class: 'btn btn-ghost', onclick: async () => {
    app.ui.updateCardClosed = true;
    try { app.update = await api.post('/update/dismiss'); } catch (_) {}
    applyUpdate();
  } }, 'Later');
  const view = h('button', { class: 'btn btn-primary', onclick: () => openUpdate() }, 'See update');
  const card = h('aside', { class: 'update-card', 'aria-labelledby': 'update-card-title' },
    h('p', { class: 'eyebrow' }, 'Update available'),
    h('h2', { id: 'update-card-title' }, `Stellar ${r.version} is ready`),
    h('p', {}, r.notes[0] || 'A new version of Stellar is out.'),
    h('div', { class: 'actions' }, later, view));
  $('#toasts').prepend(card);
  motion.toastIn(card);
  app.updateCard = card;
}

const INSTALL_STEPS = { downloading: 'Downloading…', verifying: 'Checking download…', starting: 'Opening installer…' };

function openUpdate() {
  const u = app.update;
  if (!u || !u.latest) return;
  const r = u.latest;
  const scrim = $('#scrim'), modal = $('#modal');
  const close = () => { motion.closeModal(scrim, modal); document.removeEventListener('keydown', onKey); };
  const onKey = (e) => { if (e.key === 'Escape' && !busy) close(); };
  let busy = false;
  // The card has done its job once the details are open.
  if (app.updateCard) { app.ui.updateCardClosed = true; applyUpdate(); }
  const notes = h('a', { class: 'link-out', href: r.url, target: '_blank', rel: 'noopener' }, 'Release notes ↗');
  const later = h('button', { class: 'btn btn-ghost', onclick: () => close() }, 'Not now');
  const primary = u.installable
    ? h('button', { class: 'btn btn-primary', onclick: () => install() }, 'Install update')
    : h('a', { class: 'btn btn-primary', href: r.setup || r.url, target: '_blank', rel: 'noopener', onclick: () => close() },
      r.setup ? 'Download installer' : 'Open release page');
  const published = r.published ? new Date(r.published) : null;

  async function install() {
    busy = true;
    primary.disabled = later.disabled = true;
    primary.textContent = INSTALL_STEPS.downloading;
    const poll = setInterval(async () => {
      try {
        const v = await api.getUpdate();
        if (INSTALL_STEPS[v.installing]) primary.textContent = INSTALL_STEPS[v.installing];
      } catch (_) {}
    }, 600);
    try {
      await api.post('/update/install');
      clearInterval(poll);
      const ok = h('button', { class: 'btn btn-primary', onclick: () => close() }, 'OK');
      mount(modal,
        h('p', { class: 'eyebrow' }, 'Update'),
        h('h2', { id: 'modal-title' }, 'The installer is open'),
        h('p', {}, 'Follow it to finish. It closes Stellar when it starts updating; Steam keeps running, and everything Stellar added comes back when you open Stellar again.'),
        h('div', { class: 'actions' }, ok));
      busy = false;
      setTimeout(() => ok.focus(), 50);
    } catch (e) {
      clearInterval(poll);
      busy = false;
      toast(e.message, 'error');
      primary.disabled = later.disabled = false;
      primary.textContent = 'Try again';
    }
  }

  mount(modal,
    h('p', { class: 'eyebrow' }, 'Update available'),
    h('h2', { id: 'modal-title' }, `Stellar ${r.version} is ready`),
    h('p', { class: 'versions' },
      h('span', {}, `v${u.current}`), h('span', { class: 'arrow', 'aria-hidden': 'true' }, '→'),
      h('b', {}, `v${r.version}`),
      published && !isNaN(published) ? h('span', { class: 'when' }, `released ${published.toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' })}`) : null),
    r.notes.length ? h('ul', { class: 'notes' }, r.notes.map((n) => h('li', {}, n))) : null,
    h('p', { class: 'fineprint' }, u.installable
      ? 'Stellar downloads the installer from GitHub, checks it against the release\'s checksum, then opens it. The installer closes Stellar while it updates. Steam keeps running, and your themes, plugins and settings stay as they are.'
      : r.setup
        ? 'Run the installer once it has downloaded. It closes Stellar while it updates, and your themes, plugins and settings stay as they are.'
        : 'Download the installer from the release page and run it. Your themes, plugins and settings stay as they are.'),
    h('div', { class: 'actions' }, notes, later, primary));
  document.addEventListener('keydown', onKey);
  scrim.onclick = (e) => { if (e.target === scrim && !busy) close(); };
  motion.openModal(scrim, modal);
  setTimeout(() => primary.focus(), 50);
}

// ── Full themes ────────────────────────────────────────────────────────
// They rebuild Steam's layout, which only looks right on a fresh Steam
// window, so switching one offers a restart.

function confirmFreshStart(pkg, on) {
  if (app.state?.status.phase.state !== 'connected') return; // Steam isn't open: it'll start fresh anyway
  askRestart('Full theme',
    on ? `Restart Steam to finish switching to ${pkg.name}?` : `Restart Steam to finish removing ${pkg.name}?`,
    'Full themes rebuild Steam\'s layout, and Steam only lays itself out again on a fresh start. Stellar closes Steam the normal way and opens it again; downloads pick up where they left off.');
}

/** Offer to close Steam cleanly and open it again. */
function askRestart(eyebrow, title, text) {
  const scrim = $('#scrim'), modal = $('#modal');
  const go = h('button', { class: 'btn btn-primary', onclick: async () => {
    close();
    app.ui.steamBusy = true;
    try {
      await api.post('/steam/start?fresh=1');
      toast('Steam is restarting. Stellar reconnects on its own', 'ok');
    } catch (e) { toast(e.message, 'error'); }
    finally { app.ui.steamBusy = false; render(false); }
  } }, 'Restart Steam');
  const later = h('button', { class: 'btn btn-ghost', onclick: () => close() }, 'Later');
  const close = () => { motion.closeModal(scrim, modal); document.removeEventListener('keydown', onKey); };
  const onKey = (e) => { if (e.key === 'Escape') close(); };
  mount(modal,
    h('p', { class: 'eyebrow' }, eyebrow),
    h('h2', { id: 'modal-title' }, title),
    h('p', {}, text),
    h('p', {}, h('strong', {}, 'Save and quit any game you\'re playing first.')),
    h('div', { class: 'actions' }, later, go));
  document.addEventListener('keydown', onKey);
  scrim.onclick = (e) => { if (e.target === scrim) close(); };
  motion.openModal(scrim, modal);
  setTimeout(() => go.focus(), 50);
}

// ── Background ─────────────────────────────────────────────────────────
// Stellar keeps running after its window closes, so themes stay on. Quitting
// is a deliberate act, here and in `stellar stop`.

async function refreshFeatured() {
  try { app.ui.featured = await api.getFeatured(); } catch (_) { app.ui.featured = []; }
  if (app.route === 'library') render(false);
}

async function refreshSystem() {
  try { app.ui.system = await api.getSystem(); } catch (_) { return; /* older daemon */ }
  if (app.route === 'system') render(false);
}

function confirmQuit() {
  const scrim = $('#scrim'), modal = $('#modal');
  const close = () => { motion.closeModal(scrim, modal); document.removeEventListener('keydown', onKey); };
  const onKey = (e) => { if (e.key === 'Escape') close(); };
  const stay = h('button', { class: 'btn btn-ghost', onclick: () => close() }, 'Keep running');
  const quit = h('button', { class: 'btn btn-danger', onclick: async () => {
    quit.disabled = stay.disabled = true;
    try {
      await api.post('/quit');
    } catch (e) {
      toast(e.message, 'error');
      quit.disabled = stay.disabled = false;
      return;
    }
    close();
    app.quitting = true;
    // The app window goes with it; a browser tab says what happened.
    if (window.__stellarShell === 'desktop' && window.ipc) window.ipc.postMessage('win:close');
    else document.body.replaceChildren(h('main', { class: 'stopped' },
      h('h1', {}, 'Stellar has stopped'),
      h('p', {}, 'Steam is back to how it was. Open Stellar again to turn your themes and plugins back on.')));
  } }, 'Quit Stellar');
  mount(modal,
    h('p', { class: 'eyebrow' }, 'Quit'),
    h('h2', { id: 'modal-title' }, 'Quit Stellar?'),
    h('p', {}, 'Your themes and plugins come off Steam until you open Stellar again. Closing the window instead keeps them on.'),
    h('div', { class: 'actions' }, stay, quit));
  document.addEventListener('keydown', onKey);
  scrim.onclick = (e) => { if (e.target === scrim) close(); };
  motion.openModal(scrim, modal);
  setTimeout(() => stay.focus(), 50);
}

// ── Toasts ─────────────────────────────────────────────────────────────

function toast(text, tone = 'ok') {
  const el = h('div', { class: 'toast', 'data-tone': tone, role: tone === 'error' ? 'alert' : 'status' }, text);
  $('#toasts').append(el);
  motion.toastIn(el);
  setTimeout(() => motion.toastOut(el), tone === 'error' ? 6000 : 3200);
}

// ── Boot ───────────────────────────────────────────────────────────────

async function startAtmosphere() {
  try {
    const model = await loadModel('data/galaxy.sgal');
    app.galaxy = new GalaxyRenderer($('#galaxy'), model, {
      cell: window.innerWidth < 680 ? 11 : 13,
      fps: 30,
      centerX: window.innerWidth <= 900 ? 0.55 : 0.735,
      centerY: window.innerWidth <= 680 ? 0.78 : window.innerWidth <= 900 ? 0.62 : 0.48,
      scale: 0.84,
      still: motion.reduced(),
      glowCanvas: $('#galaxy-glow'),
    });
    app.galaxy.start();
  } catch (e) {
    console.warn('galaxy unavailable:', e);
  }
  if (!motion.reduced()) {
    app.snow = new Snow($('#snow'));
    app.snow.start();
  }
  window.matchMedia('(prefers-reduced-motion: reduce)').addEventListener('change', (e) => {
    if (e.matches) { app.snow && app.snow.stop(); app.galaxy && app.galaxy.stop(); }
    else { app.snow ? app.snow.start() : null; app.galaxy && (app.galaxy.opts.still = false, app.galaxy.start()); }
  });
}

function startScroll() {
  // Lenis smooths wheel scrolling inside the panel's own content column only.
  if (motion.reduced() || !window.Lenis) return;
  app.lenis = new window.Lenis({ wrapper: $('#scroller'), content: $('#content'), lerp: 0.12, smoothWheel: true, wheelMultiplier: 0.9 });
  window.gsap.ticker.add((t) => app.lenis.raf(t * 1000));
  window.gsap.ticker.lagSmoothing(0);
}

// ── Desktop app window ─────────────────────────────────────────────────

// Inside the Stellar app (WebView2), the window has no system frame: the top
// bar is the title bar. The app marks itself with window.__stellarShell and
// takes window commands over its message channel. In a browser, nothing here
// runs.
function initShell() {
  if (window.__stellarShell !== 'desktop' || !window.ipc) return;
  const root = document.documentElement;
  const send = (msg) => window.ipc.postMessage(msg);
  root.dataset.shell = 'desktop';
  const maxBtn = document.querySelector('[data-win="maximize"]');
  // The app pushes window state here when it changes.
  window.__stellarShellState = ({ maximized, focused }) => {
    root.dataset.windowMaximized = String(!!maximized);
    root.dataset.windowFocused = String(focused !== false);
    const label = maximized ? 'Restore' : 'Maximize';
    maxBtn.setAttribute('aria-label', label);
    maxBtn.title = label;
    maxBtn.querySelector('use').setAttribute('href', maximized ? '#i-win-restore' : '#i-win-max');
  };
  for (const btn of document.querySelectorAll('[data-win]')) {
    btn.addEventListener('click', () => send('win:' + btn.dataset.win));
  }
  // Drag from any empty part of the title bar or rail; double-click maximizes.
  const interactive = 'a, button, input, select, textarea, label, [role="button"], [contenteditable]';
  for (const area of document.querySelectorAll('.topbar, .rail')) {
    area.addEventListener('mousedown', (e) => {
      if (e.button !== 0 || e.target.closest(interactive)) return;
      e.preventDefault();
      send(e.detail === 2 ? 'win:maximize' : 'win:drag');
    });
  }
  for (const edge of document.querySelectorAll('[data-resize]')) {
    edge.addEventListener('mousedown', (e) => {
      if (e.button === 0) { e.preventDefault(); send('win:resize:' + edge.dataset.resize); }
    });
  }
  send('win:hello');
}

async function main() {
  initShell();
  if (!api.hasToken()) {
    $('#boot-line').textContent = 'Open the link printed by `stellar run --panel`';
    return;
  }
  startScroll();
  await startAtmosphere();
  app.route = routeFromHash();
  show(app.route, { initial: true });

  let ready = false;
  let firstResolve;
  const firstState = new Promise((resolve) => { firstResolve = resolve; });
  api.subscribe((state) => {
    app.state = state;
    if (ready) render(false);
    firstResolve();
    refreshSteam();
  }, (up) => {
    if (app.linkUp === up) return;
    app.linkUp = up;
    $('#banner').hidden = up || !ready;
    if (ready) render(false);
  });
  // A plain fetch races the stream so a slow EventSource never delays boot.
  api.getState().then((s) => { if (!app.state) app.state = s; firstResolve(); }).catch(() => {});
  await firstState;
  app.linkUp = true;
  ready = true;
  // State events can be far apart while Stellar backs off; keep the Steam button current.
  setInterval(refreshSteam, 4000);
  // The daemon's own check may still be running at boot; look again shortly.
  $('#update-pill').addEventListener('click', () => openUpdate());
  refreshUpdate();
  refreshSystem();
  refreshFeatured();
  setTimeout(refreshUpdate, 6000);
  setInterval(refreshUpdate, 30 * 60 * 1000);
  render(false);
  const phase = app.state.status.phase.state;
  motion.boot({
    bootEl: $('#boot'), line: $('#boot-line'), galaxy: $('#galaxy'), snow: $('#snow'),
    rail: document.querySelectorAll('.rail .mark, .nav li a, .rail-foot'),
    view: document.querySelectorAll(`[data-view="${app.route}"] .reveal`),
    steps: ['Reading library', phase === 'connected' ? 'Steam linked' : 'Waiting for Steam'],
    route: app.route,
  });
  window.addEventListener('hashchange', () => show(routeFromHash()));
  window.addEventListener('resize', () => motion.indicate($('.orbit-indicator'), document.querySelector('.nav a[aria-current="page"]'), { instant: true }));
}

// Exposed read-only for diagnostics and automated UI tests.
Object.defineProperty(window, '__stellarPanel', { value: app });

main();
