// Stellar control panel: state, routing, atmosphere and interactions.

import * as api from './api.js';
import * as motion from './motion.js';
import * as views from './views.js';
import { h, icon, mount, placeOf, findPlace } from './dom.js';
import { loadModel, GalaxyRenderer } from './galaxy.js';
import { Snow } from './snow.js';
import { quickCss } from './quick.js';
import { pluginShop } from './plugins.js';

const $ = (s) => document.querySelector(s);
const ROUTES = ['overview', 'library', 'workshop', 'css', 'trust', 'activity', 'system'];
const TITLES = { overview: 'Overview', library: 'Library', workshop: 'Workshop', css: 'Quick CSS', trust: 'Trust', activity: 'Activity', system: 'System' };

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
    // Workshop: Millennium's catalogue. `frame` redraws the whole page;
    // otherwise only the grid changes, so the search box keeps its focus.
    workshop: { status: 'idle', data: null, error: null, query: '', sort: 'popular', filter: 'all', tag: '' },
    wsTab: 'themes',
    wsPage(tab) { app.ui.wsTab = tab; app.wsFrame = true; if (app.route === 'workshop') render(false); else go('workshop'); },
    workshopBusy: new Set(),
    workshopImage: (o, r, w) => api.workshopImage(o, r, w),
    loadWorkshop(refresh) { loadWorkshop(refresh); },
    wsSet(patch, frame = false) {
      Object.assign(app.ui.workshop, patch);
      if (frame || 'tag' in patch) renderWorkshop(true); else renderWorkshop(false);
    },
    wsReset() { Object.assign(app.ui.workshop, { query: '', tag: '', filter: 'all' }); renderWorkshop(true); },
    pkgFor(t) {
      if (!t.installed || !app.state) return null;
      const pkgs = app.state.host.packages;
      // By folder first (themes/<folder>, or one level down), then by id.
      const inFolder = (p) => p.kind === 'theme' && p.dir.split(/[\\/]/).slice(-2).includes(t.installed.folder);
      return pkgs.find(inFolder) || pkgs.find((p) => p.id === `theme:${t.installed.id}`) || null;
    },
    isEnabled(t) { const p = app.ui.pkgFor(t); return !!(p && p.enabled); },
    installTheme(t) { installTheme(t); },
    switchOn(t) { switchOn(t); },
    openTheme(t) { openTheme(t); },
    themeUpdate(p) { return workshopFor(p); },
    openSettings(p) { openSettings(p); },
    remove(p) { confirmRemove(p); },
    setLogFilter(f) { app.ui.logFilter = f; render(false); },
    expand(id, row, btn) {
      const open = !app.ui.open.has(id);
      open ? app.ui.open.add(id) : app.ui.open.delete(id);
      row.toggleAttribute('data-open', open);
      btn.setAttribute('aria-expanded', String(open));
      motion.expand(row.querySelector('.pkg-body'), open);
    },
    async toggle(pkg, el) {
      // Busy, not disabled: a disabled button drops keyboard focus.
      if (el.getAttribute('aria-busy') === 'true') return;
      const on = !pkg.enabled;
      motion.press(el);
      el.setAttribute('aria-checked', String(on));
      motion.knob(el, on);
      el.setAttribute('aria-busy', 'true');
      try {
        await api.post(`/packages/${encodeURIComponent(pkg.id)}/${on ? 'enable' : 'disable'}`);
        toast(`${pkg.name} ${on ? 'enabled' : 'disabled'}`, 'ok');
        if (pkg.exclusive) confirmFreshStart(pkg, on);
      } catch (e) {
        el.setAttribute('aria-checked', String(!on));
        motion.knob(el, !on);
        toast(e.message, 'error');
      } finally {
        el.removeAttribute('aria-busy');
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
    async setSteamButton(el) {
      const on = el.getAttribute('aria-checked') !== 'true';
      motion.press(el);
      el.setAttribute('aria-checked', String(on));
      motion.knob(el, on);
      try {
        await api.post(`/settings/steam-button/${on ? 'on' : 'off'}`);
        toast(on ? 'The Stellar button is in Steam’s title bar' : 'The Stellar button is out of Steam', 'ok');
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

app.quick = quickCss({ toast: (text, tone) => toast(text, tone), getState: () => app.state });

app.ui.shop = pluginShop({
  toast: (text, tone) => toast(text, tone),
  getState: () => app.state,
  go: (r) => go(r),
  head: (page, lede) => views.workshopHead(app.ui, page, lede),
  remove: (pkg) => confirmRemove(pkg),
  // Its list changed: the badge, and whichever page shows it.
  changed(own = false) {
    applyWorkshopBadge();
    const showing = app.route === 'workshop' && app.ui.wsTab === 'plugins';
    if (own ? showing : ['library', 'overview'].includes(app.route)) render(false);
  },
});

// ── Rendering ──────────────────────────────────────────────────────────

function render(animate) {
  if (!app.state) return;
  const root = document.querySelector(`[data-view="${app.route}"]`);
  const r = app.route;
  // Keep keyboard focus on the same control through the redraw.
  const focused = document.activeElement;
  const at = !animate && focused && root.contains(focused) ? placeOf(focused) : null;
  try { renderView(root, r, animate); } finally {
    const now = document.activeElement;
    if (at && (!now || now === document.body || !now.isConnected)) {
      const el = findPlace(at);
      if (el) el.focus({ preventScroll: true });
    }
  }
}

function renderView(root, r, animate) {
  const scrollY = app.lenis ? app.lenis.scroll : $('#scroller').scrollTop;
  if (r === 'overview') views.overview(root, app.state, app.linkUp, go, app.ui, steamAction);
  else if (r === 'library') views.library(root, app.state, app.ui);
  else if (r === 'workshop' && app.ui.wsTab === 'plugins') {
    const fresh = animate || app.wsFrame;
    app.wsFrame = false;
    if (!app.ui.shop.render(root, fresh) && !animate) { renderLink(); return; }
  }
  else if (r === 'workshop') {
    // State events arrive often; they only change which cards say "On".
    if (!animate && root.querySelector('#ws-grid') && !app.wsFrame) { renderWorkshopGrid(); renderLink(); return; }
    app.wsFrame = false;
    views.workshop(root, app.state, app.ui);
    if (app.ui.workshop.status === 'idle') loadWorkshop(false);
  }
  else if (r === 'css') app.quick.render(root);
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
  // The Workshop is two pages behind one address.
  if (route === 'plugins') { app.ui.wsPage('plugins'); return; }
  if (location.hash !== '#/' + route) location.hash = '#/' + route;
  else show(route);
}

function show(route, { initial = false } = {}) {
  if (app.route === 'css' && route !== 'css') app.quick.leave();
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

// ── Workshop ───────────────────────────────────────────────────────────
// Millennium's theme catalogue (steambrew.app, or its list on GitHub), with
// installs and updates straight from each author's repository.

function renderWorkshop(frame) {
  if (app.route !== 'workshop' || app.ui.wsTab !== 'themes') return;
  if (frame) { app.wsFrame = true; render(false); return; }
  renderWorkshopGrid();
}

function renderWorkshopGrid() {
  const grid = document.getElementById('ws-grid');
  if (grid) views.workshopGrid(grid, app.ui);
}

/** Updates waiting, on the rail and in the Library. */
function applyWorkshopBadge() {
  const themes = (app.ui.workshop.data && app.ui.workshop.data.themes) || [];
  const n = themes.filter((t) => t.update).length + app.ui.shop.updates();
  const badge = $('#ws-badge');
  badge.hidden = !n;
  badge.textContent = n ? String(n) : '';
  const link = badge.closest('a');
  link.setAttribute('aria-label', n ? `Workshop, ${n} ${n === 1 ? 'update' : 'updates'}` : 'Workshop');
}

async function loadWorkshop(refresh) {
  const ws = app.ui.workshop;
  if (ws.status === 'loading') return;
  ws.status = 'loading';
  ws.error = null;
  renderWorkshop(true);
  try {
    ws.data = await api.getWorkshop(refresh);
    ws.status = 'ready';
    if (refresh) toast(`${ws.data.themes.length} Millennium themes, freshly checked`, 'ok');
  } catch (e) {
    ws.status = 'error';
    ws.error = e.message;
    if (ws.data) toast(`Couldn't refresh the Workshop: ${e.message}`, 'error');
  }
  applyWorkshopBadge();
  renderWorkshop(true);
  if (app.route === 'library' || app.route === 'overview') render(false);
}

/** The Workshop entry for an installed package, if it came from there. */
function workshopFor(p) {
  const themes = (app.ui.workshop.data && app.ui.workshop.data.themes) || [];
  const tail = p.dir.split(/[\\/]/).slice(-2);
  return themes.find((t) => t.installed && tail.includes(t.installed.folder))
    || themes.find((t) => t.installed && `theme:${t.installed.id}` === p.id) || null;
}

async function installTheme(t) {
  const key = `${t.owner}/${t.repo}`;
  if (app.ui.workshopBusy.has(key)) return;
  const updating = !!t.update;
  app.ui.workshopBusy.add(key);
  refreshThemeViews();
  try {
    const r = await api.post(`/workshop/${encodeURIComponent(t.owner)}/${encodeURIComponent(t.repo)}/install`);
    const v = r.version ? ` v${String(r.version).replace(/^v/i, '')}` : '';
    toast(updating ? `${t.name} is updated to${v}` : `${t.name}${v} is installed. Switch it on when you're ready`, 'ok');
    // The catalogue's view of what's installed changed; the library
    // picks the new folder up on its own.
    const fresh = await api.getWorkshop(false);
    app.ui.workshop.data = fresh;
    applyWorkshopBadge();
  } catch (e) {
    toast(`Couldn't install ${t.name}: ${e.message}`, 'error');
  }
  app.ui.workshopBusy.delete(key);
  refreshThemeViews(true);
}

function refreshThemeViews(frame = false) {
  if (app.route === 'workshop') renderWorkshop(frame);
  else if (app.route === 'library') render(false);
  if (app.themeModal) app.themeModal();
}

/** Switch on a theme the Workshop installed; the library may need a moment to see it. */
async function switchOn(t) {
  let pkg = app.ui.pkgFor(t);
  for (let i = 0; !pkg && i < 10; i++) { await new Promise((r) => setTimeout(r, 300)); pkg = app.ui.pkgFor(t); }
  if (!pkg) { toast(`${t.name} isn't in your library yet. Try again in a moment`, 'error'); return; }
  if (pkg.enabled) return;
  try {
    await api.post(`/packages/${encodeURIComponent(pkg.id)}/enable`);
    toast(`${pkg.name} is on`, 'ok');
    if (pkg.exclusive) confirmFreshStart(pkg, true);
  } catch (e) { toast(e.message, 'error'); }
  refreshThemeViews();
}

const ago = (iso) => {
  const t = Date.parse(iso);
  if (isNaN(t)) return null;
  const d = Math.max(0, (Date.now() - t) / 86400000);
  if (d < 1) return 'today';
  if (d < 2) return 'yesterday';
  if (d < 45) return `${Math.round(d)} days ago`;
  if (d < 365 * 1.5) return `${Math.round(d / 30)} months ago`;
  return `${Math.round(d / 365)} years ago`;
};

function openTheme(t0) {
  const scrim = $('#scrim'), modal = $('#modal');
  const key = `${t0.owner}/${t0.repo}`;
  const current = () => ((app.ui.workshop.data && app.ui.workshop.data.themes) || []).find((x) => `${x.owner}/${x.repo}` === key) || t0;
  const close = () => {
    app.themeModal = null;
    modal.classList.remove('modal-wide');
    motion.closeModal(scrim, modal);
    document.removeEventListener('keydown', onKey);
  };
  const onKey = (e) => { if (e.key === 'Escape') close(); };
  const draw = () => {
    const t = current();
    const pkg = app.ui.pkgFor(t);
    const facts = [
      t.downloads != null ? [t.downloads.toLocaleString(), 'installs'] : null,
      t.version ? [`v${t.version.replace(/^v/i, '')}`, 'version'] : null,
      t.updated && ago(t.updated) ? [ago(t.updated), 'last change'] : null,
      t.options ? [String(t.options), t.options === 1 ? 'setting' : 'settings'] : null,
    ].filter(Boolean);
    const actions = [];
    const busy = app.ui.workshopBusy.has(key);
    if (busy) actions.push(h('button', { class: 'btn btn-primary', disabled: true, 'aria-busy': 'true' }, t.installed ? 'Updating…' : 'Installing…'));
    else if (!t.installed) actions.push(h('button', { class: 'btn btn-primary', 'data-ws-action': 'install', onclick: () => installTheme(t) }, 'Install to Stellar'));
    else {
      if (t.update) actions.push(h('button', { class: 'btn btn-primary', 'data-ws-action': 'update', onclick: () => installTheme(t) }, `Update to v${(t.version || '').replace(/^v/i, '')}`));
      if (pkg && pkg.options && pkg.options.length) actions.push(h('button', { class: 'btn', onclick: () => { close(); setTimeout(() => openSettings(pkg), 260); } }, icon('i-sliders', 'btn-icon'), 'Settings'));
      if (pkg && !pkg.enabled) actions.push(h('button', { class: t.update ? 'btn' : 'btn btn-primary', 'data-ws-action': 'switch-on', onclick: () => switchOn(t) }, 'Switch on'));
      if (pkg && pkg.enabled) actions.push(h('span', { class: 'ws-state' }, '● On in Steam'));
      if (pkg) actions.unshift(h('button', { class: 'btn btn-ghost btn-remove', onclick: () => { close(); setTimeout(() => confirmRemove(pkg), 260); } }, 'Remove'));
    }
    const links = [
      h('a', { class: 'link-out', href: t.source, target: '_blank', rel: 'noopener' }, 'Source code ↗'),
      t.steambrewId ? h('a', { class: 'link-out', href: `https://steambrew.app/theme/${encodeURIComponent(t.steambrewId)}`, target: '_blank', rel: 'noopener' }, 'steambrew.app ↗') : null,
      t.discord && t.discord.startsWith('https://discord.gg/') ? h('a', { class: 'link-out', href: t.discord, target: '_blank', rel: 'noopener' }, 'Support Discord ↗') : null,
    ];
    mount(modal,
      h('div', { class: 'ws-detail-shot' }, views.wsPreview(t, app.ui, 'header')),
      h('div', { class: 'ws-detail' },
        h('p', { class: 'eyebrow' }, t.installed ? (t.update ? 'Update available' : 'Installed') : 'Millennium theme'),
        h('h2', { id: 'modal-title' }, t.name),
        h('p', { class: 'ws-detail-by' }, 'by ', h('b', {}, t.author)),
        t.description ? h('p', { class: 'ws-detail-desc' }, t.description) : null,
        facts.length ? h('dl', { class: 'ws-facts' }, facts.map(([v, k]) => h('div', {}, h('dt', {}, k), h('dd', {}, v)))) : null,
        t.tags.length ? h('div', { class: 'ws-tags' }, t.tags.map((g) => h('span', { class: 'ws-tag', 'aria-pressed': 'false' }, g))) : null,
        t.scripts ? h('p', { class: 'ws-note' }, 'This theme has scripts. Its CSS works straight away; its scripts stay off until you allow them in the Library.') : null,
        h('p', { class: 'ws-note' }, 'Downloads from ', h('span', { class: 'mono' }, `github.com/${t.owner}/${t.repo}`), '. Themes are made by their authors, not by Stellar or Millennium.'),
        h('div', { class: 'ws-detail-foot' },
          h('div', { class: 'ws-links' }, links),
          h('div', { class: 'actions' }, h('button', { class: 'btn btn-ghost', onclick: () => close() }, 'Close'), actions))));
  };
  app.themeModal = draw;
  modal.classList.add('modal-wide');
  draw();
  document.addEventListener('keydown', onKey);
  scrim.onclick = (e) => { if (e.target === scrim) close(); };
  motion.openModal(scrim, modal);
  setTimeout(() => (modal.querySelector('[data-ws-action]') || modal.querySelector('.btn-ghost')).focus(), 50);
}

// ── Theme settings ─────────────────────────────────────────────────────
// A Millennium theme's own options (its skin.json "Conditions"). Each change
// saves at once and Steam restyles live.

/** Theme authors write a little BBCode in descriptions; show it as plain text. */
const plain = (text) => String(text || '')
  .replace(/\[url=[^\]]*\]([\s\S]*?)\[\/url\]/gi, '$1')
  .replace(/\[\/?(?:b|i|u|s|code|color(?:=[^\]]*)?|size(?:=[^\]]*)?)\]/gi, '')
  .replace(/\s+/g, ' ').trim();

function openSettings(p0) {
  const scrim = $('#scrim'), modal = $('#modal');
  const id = p0.id;
  const pkg = () => (app.state && app.state.host.packages.find((x) => x.id === id)) || p0;
  const close = () => { motion.closeModal(scrim, modal); document.removeEventListener('keydown', onKey); };
  const onKey = (e) => { if (e.key === 'Escape') close(); };
  const timers = new Map();
  // What each option is set to, as this dialog last saved it.
  const cur = new Map((p0.options || []).map((o) => [o.name, o.current]));
  async function set(o, value, quiet) {
    try {
      await api.post(`/packages/${encodeURIComponent(id)}/options/set?name=${encodeURIComponent(o.name)}&value=${encodeURIComponent(value)}`);
      cur.set(o.name, String(value));
      marks();
      if (!quiet) toast(`${o.name}: ${value}`, 'ok');
    } catch (e) { toast(e.message, 'error'); }
  }
  async function resetAll() {
    try {
      await api.post(`/packages/${encodeURIComponent(id)}/options/reset`);
      for (const o of pkg().options || []) cur.set(o.name, o.default);
      toast(`${pkg().name} is back to its defaults`, 'ok');
      draw();
    } catch (e) { toast(e.message, 'error'); }
  }
  /** The changed-from-default dots and the Reset button, without redrawing the controls. */
  function marks() {
    const opts = pkg().options || p0.options || [];
    let changed = 0;
    for (const o of opts) {
      const on = String(cur.get(o.name)) !== String(o.default);
      if (on) changed++;
      const row = [...modal.querySelectorAll('.opt-row')].find((r) => r.dataset.opt === o.name);
      const dot = row && row.querySelector('.opt-dot');
      if (dot) dot.hidden = !on;
    }
    const reset = modal.querySelector('[data-reset]');
    if (reset) {
      reset.disabled = !changed;
      reset.textContent = changed ? `Reset ${changed} to defaults` : 'All on defaults';
    }
  }
  function control(o) {
    const label = `opt-${o.name.replace(/[^\w-]/g, '_')}`;
    if (o.kind === 'slider') {
      const num = (v) => Number.parseFloat(v);
      const out = h('output', { class: 'opt-value', for: label }, `${cur.get(o.name)}${o.unit || ''}`);
      const range = h('input', { type: 'range', id: label, min: o.min, max: o.max, step: o.step || 1, value: num(cur.get(o.name)),
        'aria-describedby': o.description ? `${label}-d` : null,
        oninput: (e) => {
          out.textContent = `${e.target.value}${o.unit || ''}`;
          clearTimeout(timers.get(o.name));
          timers.set(o.name, setTimeout(() => set(o, e.target.value, true), 180));
        } });
      return h('div', { class: 'opt-slider' }, range, out);
    }
    if (o.choices.length <= 3 && o.choices.every((c) => c.length <= 14)) {
      const seg = h('div', { class: 'segmented opt-seg', role: 'radiogroup', 'aria-labelledby': `${label}-l` }, h('span', { class: 'thumb', 'aria-hidden': 'true' }),
        o.choices.map((c) => {
          const on = c === cur.get(o.name);
          return h('button', { type: 'button', role: 'radio', 'aria-checked': String(on), tabindex: on ? '0' : '-1', 'data-on': on || null,
            onclick: (e) => pick(e.currentTarget, c) }, c);
        }));
      // One radio group: Tab reaches the chosen one, arrows move between them.
      const pick = (btn, c) => {
        for (const b of seg.querySelectorAll('button')) {
          const on = b === btn;
          b.setAttribute('aria-checked', String(on));
          b.tabIndex = on ? 0 : -1;
          b.toggleAttribute('data-on', on);
        }
        motion.thumb(seg.querySelector('.thumb'), btn);
        set(o, c);
      };
      seg.addEventListener('keydown', (e) => {
        const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
        if (!step) return;
        e.preventDefault();
        const btns = [...seg.querySelectorAll('button')];
        const i = (btns.indexOf(document.activeElement) + step + btns.length) % btns.length;
        btns[i].focus();
        pick(btns[i], o.choices[i]);
      });
      return seg;
    }
    return h('select', { id: label, class: 'opt-select', onchange: (e) => set(o, e.target.value) },
      o.choices.map((c) => h('option', { value: c, selected: c === cur.get(o.name) || null }, c)));
  }
  function draw() {
    const p = pkg();
    const opts = p.options || [];
    // Grouped like the theme groups them: by tab, then section.
    const tabs = new Map();
    for (const o of opts) {
      const t = o.tab || 'General';
      if (!tabs.has(t)) tabs.set(t, new Map());
      const sec = tabs.get(t);
      const s = o.section || '';
      if (!sec.has(s)) sec.set(s, []);
      sec.get(s).push(o);
    }
    mount(modal,
      h('p', { class: 'eyebrow' }, 'Theme settings'),
      h('h2', { id: 'modal-title' }, p.name),
      h('p', { class: 'opt-lede' }, `${opts.length} ${opts.length === 1 ? 'setting' : 'settings'} from the theme's author. Changes show in Steam as you make them.`),
      h('div', { class: 'opt-groups' }, [...tabs].map(([tab, secs]) => h('section', { class: 'opt-tab' },
        tabs.size > 1 ? h('h3', { class: 'opt-tab-title' }, tab) : null,
        [...secs].map(([sec, list]) => h('div', { class: 'opt-section' },
          sec ? h('h4', { class: 'opt-section-title' }, sec) : null,
          list.map((o) => {
            const label = `opt-${o.name.replace(/[^\w-]/g, '_')}`;
            return h('div', { class: 'opt-row', 'data-opt': o.name },
              h('div', { class: 'opt-text' },
                h('label', { id: `${label}-l`, for: o.kind === 'choice' && o.choices.length <= 3 ? null : label }, o.name,
                  h('span', { class: 'opt-dot', title: `Changed from ${o.default}`, hidden: true })),
                o.description ? h('p', { id: `${label}-d` }, plain(o.description)) : null),
              control(o));
          })))))),
      h('div', { class: 'actions' },
        h('button', { class: 'btn btn-ghost', 'data-reset': '', onclick: () => resetAll() }, 'All on defaults'),
        h('button', { class: 'btn btn-primary', onclick: () => close() }, 'Done')));
    marks();
    for (const seg of modal.querySelectorAll('.segmented')) {
      const on = seg.querySelector('[aria-checked="true"]');
      if (on) requestAnimationFrame(() => motion.thumb(seg.querySelector('.thumb'), on, { instant: true }));
    }
  }
  draw();
  document.addEventListener('keydown', onKey);
  scrim.onclick = (e) => { if (e.target === scrim) close(); };
  motion.openModal(scrim, modal);
  setTimeout(() => { const f = modal.querySelector('.opt-groups button, .opt-groups input, .opt-groups select'); if (f) f.focus(); }, 50);
}

// ── Remove ─────────────────────────────────────────────────────────────
// Nothing is deleted: the folder moves to backups/, and putting it back is
// moving it again.

function confirmRemove(pkg) {
  const scrim = $('#scrim'), modal = $('#modal');
  const close = () => { motion.closeModal(scrim, modal); document.removeEventListener('keydown', onKey); };
  const onKey = (e) => { if (e.key === 'Escape') close(); };
  const keep = h('button', { class: 'btn btn-ghost', onclick: () => close() }, 'Keep it');
  const go = h('button', { class: 'btn btn-danger', onclick: async () => {
    go.disabled = keep.disabled = true;
    try {
      const r = await api.post(`/packages/${encodeURIComponent(pkg.id)}/remove`);
      close();
      toast(`${pkg.name} is removed. A copy is kept in ${r.kept}`, 'ok');
      app.ui.open.delete(pkg.id);
      // The Workshop shows it as not installed again.
      if (app.ui.workshop.data) {
        try { app.ui.workshop.data = await api.getWorkshop(false); applyWorkshopBadge(); } catch (_) {}
      }
      app.ui.shop.reload();
      refreshThemeViews(true);
    } catch (e) {
      toast(e.message, 'error');
      go.disabled = keep.disabled = false;
    }
  } }, `Remove ${pkg.kind}`);
  mount(modal,
    h('p', { class: 'eyebrow' }, 'Remove'),
    h('h2', { id: 'modal-title' }, `Remove ${pkg.name}?`),
    h('p', {}, pkg.enabled ? `It comes off Steam straight away, ${pkg.kind === 'theme' ? 'and Steam goes back to how it looks without it' : 'with anything it added'}.` : `It's switched off already; this takes it out of your library.`),
    h('p', {}, 'Nothing is deleted: its folder moves to Stellar\'s ', h('code', {}, 'backups'), ' folder, and its settings and permissions are forgotten.'),
    h('div', { class: 'actions' }, keep, go));
  document.addEventListener('keydown', onKey);
  scrim.onclick = (e) => { if (e.target === scrim) close(); };
  motion.openModal(scrim, modal);
  setTimeout(() => keep.focus(), 50);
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
  // The app asks for this too when the window is closed some other way. What
  // was typed last is saved first, but the window never waits long for it.
  window.__stellarClose = async () => {
    await Promise.race([app.quick.finish(), new Promise((r) => setTimeout(r, 1200))]).catch(() => {});
    send('win:close');
  };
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
    btn.addEventListener('click', () => (btn.dataset.win === 'close' ? window.__stellarClose() : send('win:' + btn.dataset.win)));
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
  }, (view) => {
    if (ROUTES.includes(view)) go(view);
    if (window.ipc) window.ipc.postMessage('win:focus');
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
  // The catalogue is cached for hours, so this is cheap; it lights the update badge.
  setTimeout(() => { if (app.ui.workshop.status === 'idle') loadWorkshop(false); app.ui.shop.load(); }, 1500);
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
