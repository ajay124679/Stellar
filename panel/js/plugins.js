// The Workshop's Plugins page: plugins someone has reviewed, and any other
// from its GitHub address. Everything a plugin says about itself is shown as
// plain text, and what it asks for comes before the button that installs it.

import * as api from './api.js';
import * as motion from './motion.js';
import { h, icon, mount } from './dom.js';

const GUIDE = 'https://github.com/ajay124679/Stellar/blob/main/docs/MAKE-AND-SHARE.md';
const FILTERS = [['all', 'All'], ['installed', 'Installed'], ['updates', 'Updates']];
const v = (x) => `v${String(x || '').replace(/^v/i, '')}`;

export function pluginShop({ toast, getState, go, head, changed, remove }) {
  let status = 'idle', data = null, error = null;
  let query = '', filter = 'all';
  const busy = new Set();
  let cards = new Map();
  let redrawDialog = null;
  let root = null;

  const list = () => (data && data.plugins) || [];
  const extra = () => (data && data.added) || [];
  const pkgOf = (id) => {
    const s = getState();
    return (s && s.host.packages.find((p) => p.id === `plugin:${id}`)) || null;
  };

  async function load(refresh = false) {
    if (status === 'loading') return;
    status = 'loading';
    frame();
    try {
      data = await api.getPlugins(refresh);
      status = 'ready';
      error = null;
      if (data.problem && refresh) toast(`Couldn’t refresh the plugins: ${data.problem}`, 'error');
      else if (refresh) toast(`${list().length} plugins, freshly checked`, 'ok');
    } catch (e) {
      status = 'error';
      error = e.message;
    }
    frame();
    changed();
  }

  /** Ask again what's installed, quietly. */
  async function reload() {
    try { data = await api.getPlugins(false); status = 'ready'; } catch (_) { return; }
    frame();
    if (redrawDialog) redrawDialog();
    changed();
  }

  function said(got) {
    if (got.updated && got.added.length) {
      toast(`${got.name} is updated to ${v(got.version)}. It now asks for ${got.added.join(' and ')}, so it’s off until you switch it on`, 'ok');
    } else {
      toast(got.updated ? `${got.name} is updated to ${v(got.version)}` : `${got.name} ${v(got.version)} is installed. Switch it on when you’re ready`, 'ok');
    }
  }

  async function install(p) {
    if (busy.has(p.id)) return;
    busy.add(p.id);
    refresh();
    try {
      said((await api.post(`/plugins/install?id=${encodeURIComponent(p.id)}`)).plugin);
    } catch (e) {
      toast(`Couldn’t install ${p.name}: ${e.message}`, 'error');
    }
    busy.delete(p.id);
    await reload();
    refresh();
  }

  async function switchOn(id, name) {
    // The library notices the new folder on its own; give it a moment.
    let pkg = pkgOf(id);
    for (let i = 0; !pkg && i < 10; i++) { await new Promise((r) => setTimeout(r, 300)); pkg = pkgOf(id); }
    if (!pkg) { toast(`${name} isn’t in your library yet. Try again in a moment`, 'error'); return; }
    try {
      await api.post(`/packages/${encodeURIComponent(pkg.id)}/enable`);
      if (pkg.permissions.some((x) => x.risk === 'sensitive' && !x.granted)) {
        toast(`${name} needs your permission before it can run`, 'ok');
        if (redrawDialog) closeDialog();
        go('trust');
      } else toast(`${name} is on`, 'ok');
    } catch (e) { toast(e.message, 'error'); }
    refresh();
  }

  // ── Dialogs ──
  let closeDialog = () => {};
  function dialog(draw, focus) {
    const scrim = document.getElementById('scrim'), modal = document.getElementById('modal');
    const onKey = (e) => { if (e.key === 'Escape') closeDialog(); };
    closeDialog = () => {
      redrawDialog = null;
      closeDialog = () => {};
      motion.closeModal(scrim, modal);
      document.removeEventListener('keydown', onKey);
    };
    redrawDialog = () => {
      // Keep the keyboard where it was when a button changes under it.
      const had = modal.contains(document.activeElement);
      draw(modal);
      if (had && !modal.contains(document.activeElement)) (modal.querySelector('[data-pl-action]') || modal.querySelector('.actions button')).focus();
    };
    draw(modal);
    document.addEventListener('keydown', onKey);
    scrim.onclick = (e) => { if (e.target === scrim) closeDialog(); };
    motion.openModal(scrim, modal);
    setTimeout(() => { const el = modal.querySelector(focus) || modal.querySelector('.actions button'); if (el) el.focus(); }, 50);
  }

  /** What it asks for, in words, with what's new since the installed version. */
  function permissions(perms, added = []) {
    if (!perms.length) return h('p', { class: 'pl-none' }, 'It asks for no permissions.');
    return h('ul', { class: 'pl-perms' }, perms.map((p) => h('li', { 'data-risk': p.risk },
      h('span', { class: 'chip', 'data-risk': p.risk }, p.name),
      h('span', {}, p.describe[0].toUpperCase() + p.describe.slice(1),
        added.includes(p.name) ? h('b', { class: 'pl-new' }, ' New in this version') : null,
        p.risk === 'sensitive' ? h('span', { class: 'pl-hold' }, ' Stays blocked until you allow it.') : null))));
  }

  function open(p0) {
    dialog((modal) => {
      const p = list().find((x) => x.id === p0.id) || p0;
      const pkg = p.installed ? pkgOf(p.id) : null;
      const actions = [];
      if (busy.has(p.id)) actions.push(h('button', { class: 'btn btn-primary', 'data-pl-action': '', 'aria-busy': 'true' }, p.installed ? 'Updating…' : 'Installing…'));
      else if (!p.installed) {
        if (!p.clash && p.supported) actions.push(h('button', { class: 'btn btn-primary', 'data-pl-action': 'install', onclick: () => install(p) }, 'Install'));
      } else {
        if (pkg) actions.push(h('button', { class: 'btn btn-ghost btn-remove', onclick: () => { closeDialog(); setTimeout(() => remove(pkg), 260); } }, 'Remove'));
        if (p.update && p.supported) actions.push(h('button', { class: 'btn btn-primary', 'data-pl-action': 'update', onclick: () => install(p) }, `Update to ${v(p.version)}`));
        if (pkg && pkg.enabled) actions.push(h('span', { class: 'ws-state' }, pkg.state === 'blocked' ? 'Waiting for permission' : '● On in Steam'));
        else actions.push(h('button', { class: p.update ? 'btn' : 'btn btn-primary', 'data-pl-action': 'switch-on', onclick: () => switchOn(p.id, p.name) }, 'Switch on'));
      }
      mount(modal,
        h('p', { class: 'eyebrow' }, p.installed ? (p.update ? 'Update available' : 'Installed') : 'Plugin'),
        h('h2', { id: 'modal-title' }, p.name),
        h('p', { class: 'ws-detail-by' }, 'by ', h('b', {}, p.author), ` · ${v(p.version)}`, p.installed && p.update ? ` (you have ${v(p.installed.version)})` : ''),
        h('p', { class: 'pl-about' }, p.description),
        h('h3', { class: 'pl-sub' }, 'What it can do'),
        permissions(p.permissions, p.added),
        p.unreviewed ? h('div', { class: 'notice' }, 'You added this one from GitHub, and that version hasn’t been reviewed. ',
          h('button', { class: 'btn btn-sm', onclick: () => install(p) }, `Use the reviewed ${v(p.version)}`)) : null,
        trouble(p),
        h('div', { class: 'ws-detail-foot' },
          h('a', { class: 'link-out', href: p.source, target: '_blank', rel: 'noopener' }, 'Source code ↗'),
          h('div', { class: 'actions' }, h('button', { class: 'btn btn-ghost', onclick: () => closeDialog() }, 'Close'), actions)));
    }, '[data-pl-action]');
  }

  const trouble = (p) => (p.clash ? h('p', { class: 'notice' }, `${p.clash[0].toUpperCase()}${p.clash.slice(1)}.`)
    : !p.supported ? h('p', { class: 'notice' }, `This needs a different version of Stellar (${p.needs}). Update Stellar first.`) : null);

  /** Add a plugin from its GitHub address: look first, then decide. */
  function addFrom(address = '') {
    let value = address, found = null, problem = null, working = '';
    const lookUp = async () => {
      if (working || !value.trim()) { if (!value.trim()) { problem = 'Paste the plugin’s address first'; redrawDialog(); } return; }
      working = 'look';
      problem = null;
      redrawDialog();
      const draw = redrawDialog;
      try { found = await api.lookPlugin(value.trim()); } catch (e) { problem = e.message; }
      working = '';
      if (redrawDialog === draw) { redrawDialog(); focusOn(found ? '[data-pl-heading]' : '#pl-from'); }
    };
    const add = async () => {
      if (working) return;
      working = 'add';
      redrawDialog();
      const draw = redrawDialog;
      try {
        said((await api.post(`/plugins/add?from=${encodeURIComponent(found.address)}&commit=${found.commit}`)).plugin);
        if (redrawDialog === draw) closeDialog();
        filter = 'installed';
        query = '';
        await reload();
      } catch (e) {
        problem = e.message;
        working = '';
        if (redrawDialog === draw) redrawDialog();
      }
    };
    const focusOn = (sel) => { const el = document.querySelector(`#modal ${sel}`); if (el) el.focus(); };
    const alertLine = () => (problem ? h('p', { class: 'pl-error', id: 'pl-problem', role: 'alert' }, `${problem[0].toUpperCase()}${problem.slice(1)}.`) : null);

    const ask = (modal) => {
      mount(modal,
        h('p', { class: 'eyebrow' }, 'Plugins'),
        h('h2', { id: 'modal-title' }, 'Add a plugin from GitHub'),
        h('p', {}, 'Paste the address of its page. Stellar shows you what it is and what it asks for before anything is installed.'),
        h('form', { onsubmit: (e) => { e.preventDefault(); lookUp(); } },
          h('div', { class: 'field' },
            h('label', { for: 'pl-from' }, 'GitHub address'),
            h('input', { id: 'pl-from', type: 'text', value, placeholder: 'github.com/owner/plugin', autocomplete: 'off', spellcheck: 'false', autocapitalize: 'off', 'aria-describedby': problem ? 'pl-problem' : null, 'aria-invalid': problem ? 'true' : null, oninput: (e) => { value = e.target.value; } }),
            alertLine()),
          h('div', { class: 'actions' },
            h('button', { class: 'btn btn-ghost', type: 'button', onclick: () => closeDialog() }, 'Cancel'),
            h('button', { class: 'btn btn-primary', type: 'submit', 'aria-busy': working ? 'true' : null }, working ? 'Looking…' : 'Look at it'))));
    };

    const show = (modal) => {
      const f = found;
      const same = f.installed && f.installed.version === f.version && f.installed.commit === f.commit;
      const can = !f.clash && f.supported && !same;
      const label = f.installed ? `Update to ${v(f.version)}` : f.reviewed ? 'Install' : 'Install anyway';
      mount(modal,
        h('p', { class: 'eyebrow' }, f.installed ? 'Installed' : 'Before you install'),
        h('h2', { id: 'modal-title', tabindex: '-1', 'data-pl-heading': '' }, f.name),
        h('p', { class: 'ws-detail-by' }, f.authors.length ? ['by ', h('b', {}, f.authors.join(', ')), ' · '] : null, v(f.version), f.installed && !same ? ` (you have ${v(f.installed.version)})` : ''),
        f.description ? h('p', { class: 'pl-about' }, f.description) : null,
        f.reviewed ? null : f.listed
          ? h('div', { class: 'notice' }, 'The Workshop has a reviewed version of this plugin. This one has changed since. ',
            h('button', { class: 'btn btn-sm', onclick: () => { const p = list().find((x) => x.id === f.listed); closeDialog(); if (p) setTimeout(() => open(p), 260); } }, 'See the reviewed one'))
          : h('div', { class: 'notice' }, h('strong', {}, 'Nobody from Stellar has read this plugin’s code. '),
            'While it’s on it can see and change what Steam’s windows show. Only install it if you trust its author.'),
        h('h3', { class: 'pl-sub' }, 'What it asks for'),
        permissions(f.permissions, f.added),
        f.findings.length ? [h('h3', { class: 'pl-sub' }, 'Worth knowing about its code'),
          h('ul', { class: 'findings pl-findings', tabindex: '0', 'aria-label': 'Findings' }, f.findings.map((x) => h('li', {}, h('span', { class: 'sev', 'data-sev': x.severity }), h('span', { class: 'api' }, x.api), h('span', {}, `${x.note} · ${x.file}:${x.line}`))))] : null,
        trouble(f),
        same ? h('p', { class: 'pl-none' }, 'You have the newest version.') : null,
        alertLine(),
        h('div', { class: 'ws-detail-foot' },
          h('a', { class: 'link-out', href: f.source, target: '_blank', rel: 'noopener' }, 'Read its code ↗'),
          h('div', { class: 'actions' },
            h('button', { class: 'btn btn-ghost', onclick: () => closeDialog() }, can ? 'Cancel' : 'Close'),
            can ? h('button', { class: f.reviewed || f.installed ? 'btn btn-primary' : 'btn', 'data-pl-action': 'add', 'aria-busy': working ? 'true' : null, onclick: add }, working ? 'Installing…' : label) : null)));
    };
    dialog((modal) => (found ? show(modal) : ask(modal)), '#pl-from');
    if (address) lookUp();
  }

  // ── The page ──
  function matches(p) {
    if (filter === 'installed' && !p.installed) return false;
    if (filter === 'updates' && !p.update) return false;
    const hay = `${p.name} ${p.id} ${p.author} ${p.description} ${p.tags.join(' ')}`.toLowerCase();
    return query.toLowerCase().split(/\s+/).every((w) => hay.includes(w));
  }

  function action(p) {
    if (busy.has(p.id)) return h('button', { class: 'btn btn-primary btn-sm', 'aria-busy': 'true' }, p.installed ? 'Updating…' : 'Installing…');
    if (p.update && p.supported) return h('button', { class: 'btn btn-primary btn-sm', 'aria-label': `Update ${p.name}`, onclick: () => (p.added.length ? open(p) : install(p)) }, 'Update');
    if (p.installed) {
      const pkg = pkgOf(p.id);
      if (pkg && pkg.state === 'blocked') return h('button', { class: 'btn btn-sm', 'aria-label': `Allow ${p.name}`, onclick: () => go('trust') }, 'Needs permission');
      return pkg && pkg.enabled ? h('span', { class: 'ws-state' }, '● On')
        : h('button', { class: 'btn btn-sm', 'aria-label': `Switch on ${p.name}`, onclick: () => switchOn(p.id, p.name) }, 'Switch on');
    }
    if (p.clash || !p.supported) return h('button', { class: 'btn btn-sm', 'aria-label': `Why ${p.name} can’t be installed`, onclick: () => open(p) }, 'Can’t install');
    // Anything beyond the everyday permissions is shown before installing.
    const careful = p.permissions.some((x) => x.risk !== 'normal');
    return h('button', { class: 'btn btn-primary btn-sm', 'aria-label': `Install ${p.name}`, onclick: () => (careful ? open(p) : install(p)) }, careful ? 'Install…' : 'Install');
  }

  function card(p) {
    const state = p.update ? ['update', 'Update'] : p.unreviewed ? ['unreviewed', 'Not reviewed'] : p.installed ? ['installed', 'Installed'] : null;
    return h('article', { class: 'ws-card pl-card', 'data-key': `plugin/${p.id}` },
      h('div', { class: 'ws-body' },
        h('div', { class: 'ws-head' },
          h('h3', { class: 'ws-name' }, h('button', { class: 'pl-open', onclick: () => open(p) }, p.name)),
          h('span', { class: 'ws-by' }, `by ${p.author}`),
          state ? h('span', { class: 'ws-badge', 'data-kind': state[0] }, state[1]) : null),
        h('p', { class: 'ws-desc' }, p.description),
        h('div', { class: 'ws-foot' },
          h('span', { class: 'ws-meta' }, h('span', {}, v(p.version)),
            p.permissions.filter((x) => x.risk !== 'normal').map((x) => h('span', { class: 'chip', 'data-risk': x.risk, title: x.describe }, x.name))),
          action(p))));
  }

  function ownCard(p) {
    const pkg = pkgOf(p.id);
    return h('li', { class: 'row pl-own', 'data-key': `own/${p.id}` },
      h('span', { class: 'kind', 'data-muted': true }, v(p.version)),
      h('span', { class: 'name' }, p.name, h('span', { class: 'meta' }, ` from github.com/${p.repo}`)),
      h('span', { class: 'pl-own-tools' },
        pkg && pkg.enabled ? h('span', { class: 'ws-state' }, '● On') : h('button', { class: 'btn btn-sm', 'aria-label': `Switch on ${p.name}`, onclick: () => switchOn(p.id, p.name) }, 'Switch on'),
        h('button', { class: 'btn btn-ghost btn-sm', 'aria-label': `Check ${p.name} for updates`, onclick: () => addFrom(p.address) }, 'Check for updates')));
  }

  function grid() {
    if (!root || !root.isConnected) return;
    const el = root.querySelector('#pl-grid');
    if (!el) return;
    const hits = list().filter(matches);
    root.querySelector('#pl-count').textContent = `${hits.length} of ${list().length} plugins`;
    if (!hits.length) {
      cards = new Map();
      mount(el, h('div', { class: 'ws-empty' },
        h('p', {}, query ? `No plugins match “${query}”.` : filter === 'updates' ? 'Every installed plugin is up to date.' : 'No plugins from the Workshop installed yet.'),
        query ? h('button', { class: 'btn btn-ghost', onclick: () => { query = ''; filter = 'all'; frame(); } }, 'Clear search') : null));
    } else {
      // Unchanged cards stay as they are, so focus and hover survive the
      // redraws that follow every change in Steam.
      const keep = new Map();
      const els = hits.map((p) => {
        const pkg = pkgOf(p.id);
        const sig = [p.version, p.update, p.installed && p.installed.version, p.clash, p.unreviewed, busy.has(p.id), pkg && pkg.state].join('|');
        const old = cards.get(p.id);
        const c = old && old.sig === sig ? old.el : card(p);
        keep.set(p.id, { sig, el: c });
        return c;
      });
      cards = keep;
      if (els.length !== el.children.length || els.some((c, i) => el.children[i] !== c)) mount(el, els);
    }
    const own = root.querySelector('#pl-own');
    const sig = JSON.stringify(extra().map((p) => [p, (pkgOf(p.id) || {}).state]));
    if (own.dataset.sig !== sig) {
      own.dataset.sig = sig;
      own.hidden = !extra().length;
      mount(own, h('div', { class: 'section-head' }, h('h2', { class: 'section-title' }, 'Added from GitHub'), h('span', { class: 'count' }, 'not reviewed')),
        h('ul', { class: 'rows' }, extra().map(ownCard)));
    }
  }

  let drawn = false;
  function render(el) {
    root = el;
    const updates = list().filter((p) => p.update).length;
    const checked = data && data.fetchedAt ? Math.round((Date.now() / 1000 - data.fetchedAt) / 60) : null;
    const seg = h('div', { class: 'segmented', role: 'group', 'aria-label': 'Show' }, h('span', { class: 'thumb', 'aria-hidden': 'true' }),
      FILTERS.map(([k, l]) => h('button', { type: 'button', 'data-filter': `pl-${k}`, 'aria-pressed': String(k === filter), onclick: () => { filter = k; frame(); } },
        l, k === 'updates' && updates ? h('span', { class: 'ws-count-pill' }, String(updates)) : null)));
    cards = new Map();
    mount(el, head('plugins', 'Small additions to Steam. Every plugin here is reviewed before it’s listed, and says what it can do before you install it.'),
      h('div', { class: 'ws-toolbar reveal' },
        h('label', { class: 'ws-search' }, h('span', { class: 'sr-only' }, 'Search plugins'), icon('i-search'),
          h('input', { type: 'search', id: 'pl-q', placeholder: 'Search plugins', value: query, autocomplete: 'off', spellcheck: 'false', oninput: (e) => { query = e.target.value; grid(); } })),
        seg,
        h('button', { class: 'btn', id: 'pl-add', onclick: () => addFrom() }, 'Add from GitHub…')),
      status === 'error' && !data ? h('div', { class: 'notice pl-gap' }, `Couldn’t load the plugins: ${error}. `, h('button', { class: 'btn btn-sm', onclick: () => load(true) }, 'Try again')) : [
        h('div', { class: 'section-head ws-status reveal' },
          h('span', { class: 'count', id: 'pl-count', role: 'status' }),
          h('span', { class: 'meta' },
            data ? h('span', {}, data.from === 'stellar' ? 'The list that came with Stellar ' : checked == null ? '' : `Checked ${checked < 1 ? 'just now' : checked < 60 ? `${checked} min ago` : `${Math.round(checked / 60)} h ago`} `) : null,
            h('button', { class: 'btn btn-ghost btn-sm', id: 'pl-refresh', 'aria-busy': status === 'loading' ? 'true' : null, onclick: () => load(true) }, status === 'loading' ? 'Refreshing…' : 'Refresh'))),
        h('div', { class: 'ws-grid pl-grid', id: 'pl-grid' }),
        h('div', { class: 'section', id: 'pl-own', hidden: true })],
      h('p', { class: 'pl-share' }, 'Made a plugin? ', h('a', { class: 'link-out', href: GUIDE, target: '_blank', rel: 'noopener' }, 'Get it listed here ↗')));
    drawn = true;
    if (data) grid();
  }

  let needsFrame = true;
  /** Redraw the page, if it's the one showing. */
  function frame() { needsFrame = true; changed(true); }
  function refresh() { grid(); if (redrawDialog) redrawDialog(); }

  return {
    render(el, fresh) {
      if (status === 'idle') load();
      if (fresh || needsFrame || !drawn || !el.querySelector('#pl-q')) { needsFrame = false; render(el); return true; }
      grid();
      return false;
    },
    load() { if (status === 'idle') load(); },
    reload,
    updates: () => list().filter((p) => p.update).length,
    updateFor: (pkg) => list().find((p) => p.update && p.supported && `plugin:${p.id}` === pkg.id) || null,
    busy: (id) => busy.has(id),
    update: (p) => (p.added.length ? open(p) : install(p)),
  };
}
