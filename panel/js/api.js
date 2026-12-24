// Talks to the `stellar run --panel` daemon on this origin.
//
// The token arrives in the URL fragment (never sent over HTTP), is moved to
// sessionStorage, and the fragment is scrubbed from the address bar. GET and
// SSE pass it as a query parameter; state changes use a custom header, which a
// cross-site page cannot send without a CORS preflight the server never grants.

const KEY = 'stellar.token';

function readToken() {
  const m = /(?:^|[#&])token=([0-9a-f]+)/.exec(location.hash);
  if (m) {
    try { sessionStorage.setItem(KEY, m[1]); } catch (_) {}
    // The button in Steam opens the panel at a page of its own choosing.
    const view = /&view=([a-z]+)/.exec(location.hash);
    history.replaceState(null, '', location.pathname + location.search + '#/' + (view ? view[1] : 'overview'));
    return m[1];
  }
  try { return sessionStorage.getItem(KEY) || ''; } catch (_) { return ''; }
}

const token = readToken();

export const hasToken = () => token.length > 0;

export async function getState() {
  const r = await fetch('/api/state?token=' + token, { cache: 'no-store' });
  if (!r.ok) throw new Error('state ' + r.status);
  return r.json();
}

/** What Steam is doing: { state: 'not-running' | 'debugging' | 'needs-restart' }. */
export async function getSteam() {
  const r = await fetch('/api/steam?token=' + token, { cache: 'no-store' });
  if (!r.ok) throw new Error('steam ' + r.status);
  return r.json();
}

/** Whether a newer Stellar is out: see `crates/stellar-cli/src/update.rs`. */
export async function getUpdate() {
  const r = await fetch('/api/update?token=' + token, { cache: 'no-store' });
  if (!r.ok) throw new Error('update ' + r.status);
  return r.json();
}

/** Background settings: { startup: bool|null, steamReady: bool|null } (null: not available here). */
export async function getSystem() {
  const r = await fetch('/api/system?token=' + token, { cache: 'no-store' });
  if (!r.ok) throw new Error('system ' + r.status);
  return r.json();
}

/** Themes Stellar can download from their authors' GitHub. */
export async function getFeatured() {
  const r = await fetch('/api/featured?token=' + token, { cache: 'no-store' });
  if (!r.ok) throw new Error('featured ' + r.status);
  return r.json();
}

/** Millennium's theme catalogue, with what's installed here. */
export async function getWorkshop(refresh = false) {
  const r = await fetch('/api/workshop?token=' + token + (refresh ? '&refresh=1' : ''), { cache: 'no-store' });
  const body = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(body.error || ('workshop ' + r.status));
  return body;
}

/** The plugin Workshop, with what's installed here. */
export async function getPlugins(refresh = false) {
  const r = await fetch('/api/plugins?token=' + token + (refresh ? '&refresh=1' : ''), { cache: 'no-store' });
  const body = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(body.error || ('plugins ' + r.status));
  return body;
}

/** What the plugin at a GitHub address is and asks for. Installs nothing. */
export async function lookPlugin(from) {
  const r = await fetch(`/api/plugins/look?token=${token}&from=${encodeURIComponent(from)}`, { cache: 'no-store' });
  const body = await r.json().catch(() => ({}));
  if (!r.ok || body.error) throw new Error(body.error || ('look ' + r.status));
  return body;
}

/** A catalogue theme's preview, through Stellar (which caches it). */
export function workshopImage(owner, repo, which) {
  return `/api/workshop/image/${encodeURIComponent(owner)}/${encodeURIComponent(repo)}/${which}?token=${token}`;
}

export async function post(path) {
  const r = await fetch('/api' + path, { method: 'POST', headers: { 'X-Stellar-Token': token } });
  const body = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(body.error || ('request failed (' + r.status + ')'));
  return body;
}

/** The user's own CSS: 'steam' or 'web'. Returns { css, rev }. */
export async function getQuick(area) {
  const r = await fetch(`/api/quick/${area}?token=${token}`, { cache: 'no-store' });
  const body = await r.json().catch(() => ({}));
  if (!r.ok || body.error) throw new Error(body.error || ('quick css ' + r.status));
  return body;
}

export async function putQuick(area, css, keepalive = false) {
  const r = await fetch(`/api/quick/${area}`, { method: 'POST', keepalive, headers: { 'X-Stellar-Token': token, 'Content-Type': 'text/css' }, body: css });
  const body = await r.json().catch(() => ({}));
  if (!r.ok) throw new Error(body.error || ('request failed (' + r.status + ')'));
  return body;
}

/** Live state stream with automatic reconnect. Returns a stop function. */
export function subscribe(onState, onLink, onOpen) {
  let es = null, stopped = false, retry = 0, timer = null;
  const open = () => {
    if (stopped) return;
    es = new EventSource('/api/events?token=' + token + (window.__stellarShell === 'desktop' ? '&shell=desktop' : ''));
    // The button in Steam asked this window to show something.
    es.addEventListener('show', (e) => { try { onOpen(JSON.parse(e.data).view); } catch (_) {} });
    es.addEventListener('state', (e) => {
      retry = 0;
      onLink(true);
      try { onState(JSON.parse(e.data)); } catch (_) {}
    });
    es.onerror = () => {
      es.close();
      onLink(false);
      timer = setTimeout(open, Math.min(8000, 500 * 2 ** retry++));
    };
  };
  open();
  return () => { stopped = true; clearTimeout(timer); es && es.close(); };
}
