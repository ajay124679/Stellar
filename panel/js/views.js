// View renderers. Each takes the latest state snapshot and fills its
// section. They're pure DOM construction through `h()`, so every untrusted
// string ends up as text.

import { h, icon, mount, fmtTime } from './dom.js';

const KIND_LABEL = {
  'shared-context': 'Shared context', 'main-window': 'Main window', 'friends-list': 'Friends',
  'big-picture': 'Big Picture', menu: 'Menu', notifications: 'Notifications', overlay: 'Overlay', web: 'Web page', other: 'Unrecognised',
};

/** Human summary of the connection phase. */
/** The Steam button to offer, if any: 'start', 'restart' or null. */
function steamAction(steam) {
  if (steam === 'not-running') return 'start';
  if (steam === 'needs-restart') return 'restart';
  return null;
}

export function phaseSummary(state, linkUp, steam) {
  if (!linkUp) return { tone: 'offline', label: 'Offline', title: ['Daemon ', h('span', { class: 'state' }, 'unreachable')], lede: 'The panel lost contact with `stellar run`. It reconnects on its own; if it stays like this, check the terminal where Stellar is running.', hint: null };
  const p = state.status.phase;
  switch (p.state) {
    case 'connected': {
      const shaped = state.status.pages.filter((pg) => pg.applied.length).length;
      // Web pages (store, community) only count when something targets them;
      // otherwise "2 of 16" would mostly be pages no theme is meant for.
      const windows = state.status.pages.filter((pg) => pg.kind !== 'web' || pg.attached).length;
      return { tone: 'connected', label: 'Connected', title: ['Linked to ', h('span', { class: 'state' }, 'Steam')],
        lede: shaped ? `Stellar is shaping ${shaped} of ${windows} Steam windows. Saved edits to your themes and plugins apply immediately.` : 'Connected and watching Steam. Enable a theme or plugin in the library and it appears without restarting Steam.', hint: null };
    }
    case 'waiting': {
      const hints = {
        'steam-not-running': ['Steam isn\'t running', 'stellar launch'],
        'debugging-disabled': ['Debugging is off', 'stellar launch'],
        'not-steam': ['Wrong program on the port', 'stellar doctor'],
        unreachable: ['Waiting for Steam', 'stellar doctor'],
        'connect-failed': ['Can\'t reach Steam', 'stellar doctor'],
        'connection-lost': ['Steam went away', null],
        'remote-redirect': ['Refused for safety', 'stellar doctor'],
      };
      const [t, cmd] = hints[p.code] || ['Waiting for Steam', 'stellar doctor'];
      const secs = Math.max(1, Math.round(p.retry_in_ms / 1000));
      const action = steamAction(steam);
      if (action === 'start') return { tone: 'waiting', label: 'Waiting', title: [h('span', { class: 'state' }, 'Steam isn\'t running')], lede: 'Start Steam with debugging on and Stellar connects to it on its own.', hint: null, action };
      if (action === 'restart') return { tone: 'waiting', label: 'Waiting', title: [h('span', { class: 'state' }, 'Debugging is off')], lede: 'Steam is open, but without debugging, so Stellar can\'t reach it. Restart it with debugging on to continue.', hint: null, action };
      return { tone: 'waiting', label: 'Waiting', title: [h('span', { class: 'state' }, t)], lede: `${p.reason}. Retrying in ${secs}s.`, hint: cmd };
    }
    case 'stopped': return { tone: 'offline', label: 'Stopped', title: ['Stellar has ', h('span', { class: 'state' }, 'stopped')], lede: 'Everything Stellar injected has been removed from Steam.', hint: 'stellar run --panel' };
    default: return { tone: 'waiting', label: 'Searching', title: ['Looking for ', h('span', { class: 'state' }, 'Steam')], lede: 'Scanning for the Steam client and its debug port.', hint: null };
  }
}

function hintLine(cmd) {
  return cmd ? h('p', { class: 'hint reveal' }, 'Next step', h('code', {}, cmd)) : null;
}

function steamButton(action, ui, onSteam) {
  if (!action) return null;
  const busy = ui.steamBusy;
  const label = busy ? (action === 'restart' ? 'Restarting Steam…' : 'Starting Steam…') : (action === 'restart' ? 'Restart Steam with debugging' : 'Start Steam');
  return h('div', { class: 'hero-actions reveal' },
    h('button', { class: 'btn btn-primary', disabled: busy, 'aria-busy': busy ? 'true' : null, onclick: () => onSteam(action) }, label),
    h('span', { class: 'note' }, action === 'restart' ? 'Steam closes normally, then reopens.' : 'Opens Steam with debugging on.'));
}

export function overview(root, state, linkUp, go, ui = {}, onSteam = () => {}) {
  const s = phaseSummary(state, linkUp, ui.steam);
  const pkgs = state.host.packages;
  const active = (k) => pkgs.filter((p) => p.kind === k && p.state === 'active').length;
  const pages = state.status.pages;
  const reconnects = Math.max(0, state.status.connections - 1);
  const attention = [
    ...pkgs.filter((p) => p.state === 'blocked').map((p) => ({ kind: 'Blocked', text: `${p.name} is waiting for permission: ${p.needs.join(', ')}`, route: 'trust' })),
    ...state.host.errors.map((e) => ({ kind: 'Load error', text: `${e.dir.split(/[\\/]/).pop()}: ${e.message.split('\n')[0]}`, route: 'system' })),
    ...(state.host.config_error ? [{ kind: 'Config', text: state.host.config_error, route: 'system' }] : []),
  ];

  mount(root, 
    h('div', { class: 'hero' },
      h('p', { class: 'eyebrow reveal' }, 'Steam client'),
      h('h1', { class: 'title reveal', id: 'h-overview' }, ...s.title),
      h('p', { class: 'lede reveal' }, s.lede),
      hintLine(s.hint),
      steamButton(s.action, ui, onSteam)),
    h('div', { class: 'metrics reveal', role: 'list' },
      metric(pages.length, 'Windows'), metric(active('theme'), 'Themes on'), metric(active('plugin'), 'Plugins on'), metric(reconnects, 'Reconnects')),
    attention.length ? h('div', { class: 'section reveal' },
      h('div', { class: 'section-head' }, h('h2', { class: 'section-title' }, 'Needs attention'), h('span', { class: 'count' }, String(attention.length))),
      h('ul', { class: 'rows' }, attention.map((a) => h('li', { class: 'row' },
        h('span', { class: 'kind', 'data-muted': a.kind !== 'Blocked' || null }, a.kind),
        h('span', { class: 'name' }, a.text),
        h('button', { class: 'btn btn-ghost', onclick: () => go(a.route) }, 'Review'))))) : null,
    h('div', { class: 'section reveal' },
      h('div', { class: 'section-head' }, h('h2', { class: 'section-title' }, 'Open Steam windows'), h('span', { class: 'count' }, String(pages.length))),
      pages.length
        ? h('ul', { class: 'rows' }, pages.map((p) => h('li', { class: 'row' },
            h('span', { class: 'kind', 'data-muted': (p.kind === 'other' || p.kind === 'web') || null }, KIND_LABEL[p.kind] || p.kind),
            h('span', { class: 'name', title: p.url }, p.title || p.url || 'Untitled'),
            h('span', { class: 'meta' }, p.applied.length ? `${p.applied.length} applied` : p.kind === 'overlay' ? 'never touched' : '—'))))
        : h('p', { class: 'empty' }, linkUp && state.status.phase.state === 'connected' ? 'Steam has no windows open right now.' : 'Windows appear here once Stellar is linked to Steam.')),
  );
}

function metric(value, label) {
  return h('div', { class: 'metric', role: 'listitem' }, h('div', { class: 'value' }, String(value).padStart(2, '0')), h('div', { class: 'label' }, label));
}

const GALLERY = 'https://steambrew.app/themes';
const GUIDE = 'https://github.com/ajay124679/Stellar/blob/main/docs/MILLENNIUM-THEMES.md';

/** Ready-made themes: the ones Stellar fetches from their authors, and where to find more. */
function featuredThemes(ui) {
  return h('div', { class: 'section featured reveal' },
    h('div', { class: 'section-head' }, h('h2', { class: 'section-title' }, 'Ready-made themes')),
    h('p', { class: 'add-hint' }, 'Stellar runs Millennium themes. SpaceTheme comes with it; Aika downloads from its author\'s GitHub with one click. Any other Millennium theme works too.'),
    h('ul', { class: 'featured-list' }, ui.featured.map((f) => {
      const busy = ui.getting === f.name;
      return h('li', { class: 'featured-card' },
        h('div', { class: 'featured-text' },
          h('div', { class: 'name' }, f.title, h('span', { class: 'meta' }, ` by ${f.author}`)),
          h('p', { class: 'featured-blurb' }, f.blurb),
          h('a', { class: 'link-out', href: `https://github.com/${f.repo}`, target: '_blank', rel: 'noopener' }, `github.com/${f.repo} ↗`)),
        h('button', { class: f.installed ? 'btn' : 'btn btn-primary', 'data-featured': f.name, disabled: busy || null, 'aria-busy': busy ? 'true' : null, onclick: () => ui.getFeatured(f) },
          busy ? 'Downloading…' : f.installed ? `Update ${f.title}` : `Get ${f.title}`),
        f.installed ? h('span', { class: 'meta mono' }, `v${f.installed} installed`) : null);
    })),
    h('div', { class: 'add-actions' },
      h('a', { class: 'btn', href: GALLERY, target: '_blank', rel: 'noopener' }, 'Browse Millennium themes ↗'),
      h('a', { class: 'btn btn-ghost', href: GUIDE, target: '_blank', rel: 'noopener' }, 'How to install them ↗')));
}

export function library(root, state, ui) {
  const filter = ui.libraryFilter;
  const pkgs = state.host.packages.filter((p) => filter === 'all' || p.kind === filter);
  const seg = h('div', { class: 'segmented', role: 'group', 'aria-label': 'Filter' }, h('span', { class: 'thumb', 'aria-hidden': 'true' }),
    ['all', 'theme', 'plugin'].map((f) => h('button', { type: 'button', 'aria-pressed': String(f === filter), 'data-filter': f, onclick: () => ui.setFilter(f) },
      { all: 'All', theme: 'Themes', plugin: 'Plugins' }[f])));

  mount(root, 
    h('p', { class: 'eyebrow reveal' }, 'Installed'),
    h('h1', { class: 'title reveal', id: 'h-library' }, 'Library'),
    h('p', { class: 'lede reveal' }, 'Themes restyle Steam with CSS. Plugins add behaviour, each sealed in its own JavaScript world. Changes apply live.'),
    h('div', { class: 'add-packages reveal' },
      h('div', { class: 'add-actions' },
        h('button', { class: 'btn btn-primary', id: 'open-themes', onclick: () => ui.openFolder('themes') }, icon('i-folder', 'btn-icon'), 'Open themes folder'),
        h('button', { class: 'btn', id: 'open-plugins', onclick: () => ui.openFolder('plugins') }, icon('i-folder', 'btn-icon'), 'Open plugins folder')),
      h('p', { class: 'add-hint' }, 'Drag a Millennium theme\'s folder in and it shows up here on its own. Then switch it on.')),
    filter !== 'plugin' ? featuredThemes(ui) : null,
    h('div', { class: 'section reveal' },
      h('div', { class: 'section-head' }, seg, h('span', { class: 'count' }, `${pkgs.length} ${pkgs.length === 1 ? 'package' : 'packages'}`)),
      pkgs.length ? h('div', {}, pkgs.map((p) => pkgRow(p, ui))) : h('p', { class: 'empty' },
        'Nothing here yet. Open the ', filter === 'plugin' ? 'plugins' : 'themes', ' folder above and drag one in, or create one with ',
        h('code', {}, filter === 'plugin' ? 'stellar new plugin <id>' : 'stellar new theme <id>'), '.')),
  );
}

function pkgRow(p, ui) {
  const open = ui.open.has(p.id);
  const sw = h('button', { class: 'switch', role: 'switch', 'aria-checked': String(p.enabled), 'aria-label': `${p.enabled ? 'Disable' : 'Enable'} ${p.name}`, onclick: (e) => ui.toggle(p, e.currentTarget) }, h('span', { class: 'knob' }));
  const chips = h('div', { class: 'chips' },
    p.exclusive ? h('span', { class: 'chip', 'data-full': '', title: 'Redesigns all of Steam. One full theme at a time.' }, 'full theme') : null,
    p.kind === 'theme' && p.needs.length ? h('span', { class: 'chip', 'data-risk': 'elevated', title: 'Its CSS runs; its scripts wait until you allow them.' }, 'scripts off') : null,
    p.state !== 'disabled' ? h('span', { class: 'chip', 'data-state': p.state }, p.state) : null,
    p.permissions.filter((x) => x.risk !== 'normal').map((x) => h('span', { class: 'chip', 'data-risk': x.risk }, x.name)));
  const body = h('div', { class: 'pkg-body' }, h('div', { class: 'pkg-body-inner' },
    h('dl', { class: 'kv' },
      kv('Id', h('span', { class: 'mono' }, p.id)),
      p.authors.length ? kv('Authors', p.authors.join(', ')) : null,
      kv('Targets', p.targets.join(', ')),
      kv('Permissions', p.permissions.length ? p.permissions.map((x) => `${x.name}${x.granted ? '' : ' (not granted)'}`).join(', ') : 'None'),
      kv('Location', h('span', { class: 'mono' }, p.dir))),
    p.exclusive ? h('p', { class: 'pkg-note' }, 'A full theme redesigns all of Steam, so only one is on at a time: turning it on turns the others off. Restart Steam after switching for the cleanest result.') : null,
    p.kind === 'theme' && p.needs.length ? h('div', { class: 'pkg-note' },
      'This Millennium theme has scripts. Its CSS is already on; its scripts run inside Steam\'s own JavaScript, so they wait for you. ',
      h('button', { class: 'btn btn-primary', onclick: () => ui.review(p) }, 'Allow scripts')) : null,
    p.warnings.length ? h('div', { class: 'notice' }, p.warnings.map((w) => h('div', {}, w))) : null,
    p.findings.length ? h('div', {}, h('p', { class: 'eyebrow' }, 'Code review'), h('ul', { class: 'findings' }, p.findings.map((f) =>
      h('li', {}, h('span', { class: 'sev', 'data-sev': f.severity }), h('span', { class: 'api' }, f.api), h('span', {}, `${f.note} · ${f.file}:${f.line}`))))) : null,
    p.state === 'blocked' ? h('div', {}, h('button', { class: 'btn btn-primary', onclick: () => ui.review(p) }, 'Review permissions')) : null));
  if (open) body.style.height = 'auto';
  const el = h('div', { class: 'pkg', 'data-open': open || null, 'data-id': p.id },
    h('div', { class: 'pkg-head' },
      h('button', { class: 'expand', 'aria-expanded': String(open), 'aria-label': `Details for ${p.name}`, onclick: (e) => ui.expand(p.id, el, e.currentTarget) }, icon('i-chevron')),
      h('div', { class: 'pkg-main' },
        h('div', { class: 'pkg-title' }, h('span', { class: 'n' }, p.name), h('span', { class: 'v' }, `${p.kind} · v${p.version}`)),
        p.description ? h('div', { class: 'pkg-desc' }, p.description) : null),
      chips, sw),
    body);
  return el;
}

function kv(k, v) {
  return [h('dt', {}, k), h('dd', {}, v)];
}

const PERMS = ['dom-read', 'dom-write', 'storage', 'library', 'network', 'cookies', 'main-world', 'web'];

export function trust(root, state, ui) {
  const plugins = state.host.packages.filter((p) => p.kind === 'plugin');
  // Blocked plugins, and enabled Millennium themes whose scripts wait.
  const blocked = state.host.packages.filter((p) => p.state === 'blocked' || (p.kind === 'theme' && p.enabled && p.needs.length));
  mount(root, 
    h('p', { class: 'eyebrow reveal' }, 'Permissions'),
    h('h1', { class: 'title reveal', id: 'h-trust' }, 'Trust'),
    h('p', { class: 'lede reveal' }, 'What each plugin declares it can touch. Anything that can reach cookies, Steam\'s internals or its signed-in web pages stays off until you approve it here or with ', h('code', {}, 'stellar grant'), '.'),
    blocked.length ? h('div', { class: 'section reveal' },
      h('div', { class: 'section-head' }, h('h2', { class: 'section-title' }, 'Waiting for you'), h('span', { class: 'count' }, String(blocked.length))),
      blocked.map((p) => h('div', { class: 'pending-row' },
        h('div', {}, h('div', {}, p.name), h('div', { class: 'meta mono' }, `needs ${p.needs.join(', ')}`)),
        h('button', { class: 'btn btn-primary', onclick: () => ui.review(p) }, 'Review')))) : null,
    h('div', { class: 'section reveal' },
      h('div', { class: 'section-head' }, h('h2', { class: 'section-title' }, 'Declared access'), h('span', { class: 'count' }, `${plugins.length} plugins`)),
      plugins.length ? h('table', { class: 'matrix' },
        h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, 'Plugin'), PERMS.map((x) => h('th', { scope: 'col' }, x)))),
        h('tbody', {}, plugins.map((p) => h('tr', {},
          h('td', {}, p.name),
          PERMS.map((name) => {
            const d = p.permissions.find((x) => x.name === name);
            const v = !d ? 'none' : !d.granted ? 'pending' : d.risk;
            return h('td', {}, h('span', { class: 'cell', 'data-v': v, title: d ? `${name}: ${d.description}` : `${name}: not requested` }));
          }))))) : h('p', { class: 'empty' }, 'No plugins installed.'),
      h('div', { class: 'legend' },
        h('span', {}, h('span', { class: 'cell', 'data-v': 'normal' }), 'normal'),
        h('span', {}, h('span', { class: 'cell', 'data-v': 'elevated' }), 'elevated'),
        h('span', {}, h('span', { class: 'cell', 'data-v': 'sensitive' }), 'sensitive, granted'),
        h('span', {}, h('span', { class: 'cell', 'data-v': 'pending' }), 'sensitive, not granted'))),
    h('div', { class: 'section reveal' }, h('div', { class: 'notice' },
      h('strong', {}, 'What isolation does and doesn\'t do. '),
      'Each plugin runs in its own JavaScript world: Steam\'s code and other plugins can\'t see it, and undeclared network, cookie and storage access throws. But plugins share the page\'s DOM, so this is a safeguard for honest plugins, not a sandbox for hostile ones. Install code you trust.')),
  );
}

export function activity(root, state, ui) {
  const level = ui.logFilter;
  const logs = state.host.logs.slice().reverse().filter((l) => level === 'all' || (level === 'warn' ? l.level !== 'info' : l.level === 'error'));
  const seg = h('div', { class: 'segmented', role: 'group', 'aria-label': 'Level' }, h('span', { class: 'thumb', 'aria-hidden': 'true' }),
    [['all', 'All'], ['warn', 'Warnings'], ['error', 'Errors']].map(([f, label]) => h('button', { type: 'button', 'aria-pressed': String(f === level), 'data-filter': f, onclick: () => ui.setLogFilter(f) }, label)));
  mount(root, 
    h('p', { class: 'eyebrow reveal' }, 'Log'),
    h('h1', { class: 'title reveal', id: 'h-activity' }, 'Activity'),
    h('p', { class: 'lede reveal' }, 'Messages from plugins and from Stellar itself, newest first.'),
    h('div', { class: 'section reveal' },
      h('div', { class: 'section-head' }, seg, h('span', { class: 'count' }, `${logs.length} entries`)),
      logs.length ? h('ul', { class: 'log' }, logs.map((l) => h('li', { 'data-level': l.level },
        h('time', { datetime: new Date(l.at_ms).toISOString() }, fmtTime(l.at_ms)), h('span', { class: 'src' }, l.source), h('span', { class: 'msg' }, l.message))))
        : h('p', { class: 'empty' }, 'Quiet so far. Plugins write here with stellar.log.info(…).')),
  );
}

function ago(secs) {
  const m = Math.max(0, Math.round((Date.now() / 1000 - secs) / 60));
  if (m < 1) return 'just now';
  if (m < 60) return `${m} min ago`;
  const hrs = Math.round(m / 60);
  return hrs < 48 ? `${hrs} h ago` : `${Math.round(hrs / 24)} days ago`;
}

function updates(state, ui) {
  const u = ui.update;
  if (!u) return null;
  const latest = u.latest
    ? h('span', { class: 'mono' }, `v${u.latest.version}`, u.available ? h('span', { class: 'new' }, ' · new') : h('span', { class: 'ok' }, ' · up to date'))
    : (u.checking ? 'checking…' : 'not checked yet');
  const sw = h('button', { class: 'switch', role: 'switch', 'aria-checked': String(u.enabled), 'aria-labelledby': 'auto-update-label', 'aria-describedby': 'auto-update-hint', onclick: (e) => ui.setAutoUpdate(e.currentTarget) }, h('span', { class: 'knob' }));
  return h('div', { class: 'section reveal' },
    h('div', { class: 'section-head' }, h('h2', { class: 'section-title' }, 'Updates')),
    h('dl', { class: 'kv' },
      kv('Installed', h('span', { class: 'mono' }, `v${u.current}`)),
      kv('Latest', latest),
      kv('Checked', u.checkedAt ? ago(u.checkedAt) : 'never'),
      u.error ? kv('Last check', h('span', { class: 'err' }, u.error)) : null),
    h('div', { class: 'setting' }, sw,
      h('div', {},
        h('div', { id: 'auto-update-label' }, 'Check for updates when Stellar starts'),
        h('div', { id: 'auto-update-hint', class: 'hint' }, 'Asks GitHub for the latest release, at most every six hours. Nothing else is sent.'))),
    h('div', { class: 'section-actions' },
      h('button', { class: 'btn', disabled: u.checking || null, onclick: () => ui.checkUpdate() }, u.checking ? 'Checking…' : 'Check now'),
      u.available ? h('button', { class: 'btn btn-primary', onclick: () => ui.openUpdate() }, `Update to v${u.latest.version}`) : null));
}

function setting(id, on, label, hint, onclick) {
  return h('div', { class: 'setting' },
    h('button', { class: 'switch', role: 'switch', 'aria-checked': String(!!on), 'aria-labelledby': `${id}-label`, 'aria-describedby': `${id}-hint`, onclick }, h('span', { class: 'knob' })),
    h('div', {},
      h('div', { id: `${id}-label` }, label),
      h('div', { id: `${id}-hint`, class: 'hint' }, hint)));
}

function background(ui) {
  const s = ui.system || {};
  const desktop = window.__stellarShell === 'desktop';
  return h('div', { class: 'section reveal', id: 'background' },
    h('div', { class: 'section-head' }, h('h2', { class: 'section-title' }, 'Background')),
    h('p', { class: 'lede' }, desktop
      ? 'Closing this window keeps Stellar running, so your themes and plugins stay on. Open Stellar from the Start menu to come back here.'
      : 'Stellar keeps your themes and plugins on for as long as it runs.'),
    s.startup == null ? null : setting('startup', s.startup, 'Start Stellar when I sign in to Windows',
      'Runs in the background with no window, so Steam is themed as soon as it opens. You\'ll find it in Task Manager\'s Startup apps.',
      (e) => ui.setBackground(e.currentTarget, 'startup')),
    s.steamReady == null ? null : setting('steam-ready', s.steamReady, 'Steam starts ready for Stellar',
      h('span', {}, 'Steam turns on debugging by itself however it\'s opened (its own autostart, a shortcut or a game), so it never needs restarting for Stellar. Adds an empty ', h('code', {}, '.cef-enable-remote-debugging'), ' file to Steam\'s folder; none of Steam\'s own files change, and turning this off deletes it. Debugging only listens on this PC.'),
      (e) => ui.setBackground(e.currentTarget, 'steam-ready')),
    h('div', { class: 'section-actions' },
      h('button', { class: 'btn btn-danger', id: 'quit', onclick: () => ui.quit() }, 'Quit Stellar')));
}

export function system(root, state, linkUp, ui = {}) {
  const st = state.status, ep = st.endpoint;
  mount(root, 
    h('p', { class: 'eyebrow reveal' }, 'Diagnostics'),
    h('h1', { class: 'title reveal', id: 'h-system' }, 'System'),
    h('p', { class: 'lede reveal' }, 'How Stellar sees your Steam client. For a full check run ', h('code', {}, 'stellar doctor'), '.'),
    h('div', { class: 'section reveal' },
      h('div', { class: 'section-head' }, h('h2', { class: 'section-title' }, 'Connection')),
      h('dl', { class: 'kv' },
        kv('Stellar', h('span', { class: 'mono' }, `v${state.version}`)),
        kv('Panel link', linkUp ? 'live' : 'reconnecting'),
        kv('Phase', h('span', { class: 'mono' }, st.phase.state + (st.phase.code ? ` · ${st.phase.code}` : ''))),
        kv('Endpoint', ep ? h('span', { class: 'mono' }, `${ep.addr} · via ${ep.source}`) : '—'),
        kv('Browser', ep ? h('span', { class: 'mono' }, ep.browser) : '—'),
        kv('User agent', ep ? h('span', { class: 'mono' }, ep.user_agent) : '—'),
        kv('Connections', h('span', { class: 'mono' }, String(st.connections))),
        state.home ? kv('Home', h('span', { class: 'mono' }, state.home)) : null,
        state.profile ? kv('Steam profile', h('span', { class: 'mono' }, state.profile)) : null)),
    background(ui),
    updates(state, ui),
    h('div', { class: 'section reveal' },
      h('div', { class: 'section-head' }, h('h2', { class: 'section-title' }, 'Page classification'), h('span', { class: 'count' }, String(st.pages.length))),
      st.pages.length ? h('ul', { class: 'rows' }, st.pages.map((p) => h('li', { class: 'row' },
        h('span', { class: 'kind', 'data-muted': (p.kind === 'other' || p.kind === 'web') || null }, p.kind),
        h('span', { class: 'name', title: p.url }, `${p.title || 'Untitled'} — ${p.url}`),
        h('span', { class: 'meta' }, p.last_error ? 'error' : p.attached ? 'attached' : 'idle')))) : h('p', { class: 'empty' }, 'No pages.'),
      h('p', { class: 'lede' }, 'Steam\'s window titles and URLs aren\'t a stable API. If a window shows as ', h('code', {}, 'other'), ' after a Steam update, add a rule to ', h('code', {}, 'steam-profile.toml'), ' in your Stellar home; no update needed.')),
    state.host.errors.length || state.host.config_error ? h('div', { class: 'section reveal' },
      h('div', { class: 'section-head' }, h('h2', { class: 'section-title' }, 'Problems')),
      h('ul', { class: 'rows' },
        state.host.config_error ? h('li', { class: 'row' }, h('span', { class: 'kind' }, 'config'), h('span', { class: 'name' }, state.host.config_error), h('span')) : null,
        state.host.errors.map((e) => h('li', { class: 'row' }, h('span', { class: 'kind' }, e.kind), h('span', { class: 'name', title: e.message }, `${e.dir} — ${e.message.split('\n').slice(0, 2).join(' ')}`), h('span'))))) : null,
  );
}
