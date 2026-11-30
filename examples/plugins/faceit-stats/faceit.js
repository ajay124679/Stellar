// FACEIT Stats: a Stellar example plugin.
//
// On a Steam Community profile, a card linking straight to the player's
// csstats.gg and Leetify pages: no key, nothing to set up. Those sites sit
// behind Cloudflare's bot check, so no program can read them directly; the
// links open them in Steam's own browser, where they work as usual.
//
// Optionally, with your own free FACEIT API key, the card also shows the
// player's FACEIT level, Elo and lifetime stats, from FACEIT's official Data
// API (open.faceit.com) through `stellar.net.get`, which Stellar makes for
// the plugin: no Steam cookies are ever sent, and FACEIT never sees which
// page you're on.
//
// The profile's SteamID is read from the page you're already looking at
// (the URL, or the profile data Steam puts in it). The plugin makes no
// requests to Steam or Valve, and doesn't touch achievements.
//
// Steam Community's class names (`profile_rightcol`, …) are a decade old and
// readable, but still Steam's. If they change, the card floats in the
// corner instead of sitting in the right-hand column.

const API = 'https://open.faceit.com/data/v4/';
const CACHE_MINUTES = 10;
const CACHE_ENTRIES = 30;
const KEY_SHAPE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

// ── Which profile is this? ────────────────────────────────────────────────
function profileSteamId() {
  const path = location.pathname.replace(/\/+$/, '');
  // Only the profile's main page, not its games, inventory or friends lists.
  if (!/\/(profiles\/\d{17}|id\/[^/]+)$/.test(path)) return null;
  const direct = /\/profiles\/(\d{17})$/.exec(path);
  if (direct) return direct[1];
  for (const s of document.querySelectorAll('script:not([src])')) {
    const m = /"steamid"\s*:\s*"(\d{17})"/.exec(s.textContent || '');
    if (m) return m[1];
  }
  const abuse = document.querySelector('input[name="abuseID"]');
  return abuse && /^\d{17}$/.test(abuse.value) ? abuse.value : null;
}

// Say what happened in Stellar's Activity tab, so "nothing shows" is never
// a mystery: either this line is missing (Stellar didn't reach the page) or
// it explains why there's no card.
const isProfile = /\/(profiles\/\d{17}|id\/[^/]+)\/?$/.test(location.pathname);
const steamId = profileSteamId();
if (steamId) {
  stellar.log.info(`FACEIT Stats: profile ${steamId} on ${location.host}`);
  start(steamId);
} else if (isProfile) {
  stellar.log.warn(`FACEIT Stats: no SteamID found on ${location.pathname}; Steam may have changed its profile page`);
} else {
  stellar.log.info(`FACEIT Stats: ${location.pathname} isn't a profile's main page; no card here`);
}

function start(steamId) {
  // ── Card ────────────────────────────────────────────────────────────────
  const host = document.createElement('div');
  host.setAttribute('data-stellar-plugin', 'faceit-stats');
  const root = host.attachShadow({ mode: 'open' });
  root.innerHTML = `
    <style>
      :host { all: initial; display: block; margin: 0 0 14px; }
      :host(.floating) { position: fixed; right: 16px; bottom: 16px; width: 280px; z-index: 2147483644; margin: 0; }
      .card { font: 13px/1.35 "Motiva Sans", Arial, Helvetica, sans-serif; color: #c6d4df;
        background: linear-gradient(135deg, rgb(255 85 0 / 0.14), rgb(0 0 0 / 0.38) 60%);
        border-left: 3px solid #ff5500; border-radius: 3px; padding: 10px 12px 11px;
        box-shadow: 0 6px 18px rgb(0 0 0 / 0.25); }
      header { display: flex; align-items: center; gap: 8px; margin-bottom: 8px; }
      .brand { font-weight: 800; letter-spacing: 0.06em; color: #ff5500; font-size: 12px; }
      .gear { all: unset; margin-left: auto; cursor: pointer; color: #8f98a0; padding: 2px 4px; border-radius: 3px; font-size: 13px; }
      .gear:hover, .gear:focus-visible { color: #fff; background: rgb(255 255 255 / 0.08); }
      .who { display: flex; align-items: center; gap: 10px; margin-bottom: 10px; }
      .level { flex: none; width: 34px; height: 34px; border-radius: 50%; display: grid; place-items: center;
        font: 800 15px/1 Arial, sans-serif; color: #111; background: var(--lvl, #eee);
        box-shadow: 0 0 0 2px rgb(0 0 0 / 0.5), 0 0 12px var(--lvl, #eee); }
      .elo { font-size: 18px; font-weight: 700; color: #fff; font-variant-numeric: tabular-nums; }
      .elo small { font-size: 11px; font-weight: 600; color: #8f98a0; margin-left: 3px; }
      .nick { display: block; color: #66c0f4; text-decoration: none; font-size: 12px; max-width: 180px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .nick:hover, .nick:focus-visible { color: #fff; }
      .cc { font-size: 10px; color: #8f98a0; border: 1px solid rgb(255 255 255 / 0.18); border-radius: 2px; padding: 0 3px; margin-left: 4px; }
      dl { display: grid; grid-template-columns: 1fr 1fr; gap: 6px 10px; margin: 0 0 10px; }
      dl div { background: rgb(0 0 0 / 0.22); padding: 5px 7px; border-radius: 2px; }
      dt { font-size: 10px; text-transform: uppercase; letter-spacing: 0.06em; color: #8f98a0; }
      dd { margin: 1px 0 0; font-size: 15px; color: #fff; font-variant-numeric: tabular-nums; }
      .recent { display: flex; align-items: center; gap: 4px; font-size: 11px; color: #8f98a0; }
      .recent b { width: 18px; height: 18px; display: grid; place-items: center; border-radius: 2px; font-size: 10px; color: #fff; }
      .w { background: #3a8f2e; } .l { background: #9b2c2c; }
      .note { margin: 0; color: #acb2b8; }
      .muted { color: #8f98a0; font-size: 11px; margin-top: 8px; }
      form { display: grid; gap: 6px; }
      input { font: 12px/1 Consolas, monospace; padding: 7px 8px; border-radius: 3px; border: 1px solid #4c6b82;
        background: #0e1a24; color: #fff; min-width: 0; }
      input:focus-visible { outline: 2px solid #66c0f4; outline-offset: 1px; }
      .row { display: flex; gap: 6px; }
      .row input { flex: 1; }
      button.save { all: unset; cursor: pointer; padding: 6px 12px; border-radius: 3px; font-weight: 600; color: #fff; background: #ff5500; }
      button.save:hover, button.save:focus-visible { background: #ff7a33; }
      button.save:focus-visible { outline: 2px solid #fff; outline-offset: 1px; }
      a.help { color: #66c0f4; }
      .err { color: #ff8f8f; }
      .links { display: flex; flex-wrap: wrap; gap: 6px; margin: 2px 0 8px; }
      a.out { color: #fff; text-decoration: none; font-size: 12px; font-weight: 600; padding: 5px 10px; border-radius: 3px; background: rgb(255 255 255 / 0.08); border: 1px solid rgb(255 255 255 / 0.12); }
      a.out:hover, a.out:focus-visible { background: rgb(255 85 0 / 0.25); border-color: rgb(255 85 0 / 0.6); }
      button.linkish { all: unset; cursor: pointer; color: #66c0f4; font-size: 11px; }
      button.linkish:hover, button.linkish:focus-visible { color: #fff; text-decoration: underline; }
    </style>
    <section class="card" aria-label="FACEIT statistics">
      <header><span class="brand">CS2 STATS</span><button type="button" class="gear" title="FACEIT API key" aria-label="Change FACEIT API key">⚙</button></header>
      <div class="body" aria-live="polite"></div>
    </section>`;
  const body = root.querySelector('.body');
  root.querySelector('.gear').addEventListener('click', () => showKeyForm());

  const column = document.querySelector('.profile_rightcol');
  if (column) column.prepend(host);
  else {
    // Private profiles and Steam layout changes have no right-hand column.
    stellar.log.info('FACEIT Stats: no right-hand column on this profile; showing the card in the corner');
    host.classList.add('floating');
    document.body.append(host);
  }
  stellar.onUnload(() => host.remove());

  const el = (tag, props = {}, ...kids) => {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(props)) {
      if (k === 'class') e.className = v;
      else if (k === 'style') e.style.cssText = v;
      else e.setAttribute(k, v);
    }
    e.append(...kids.filter((k) => k != null));
    return e;
  };
  const show = (...nodes) => body.replaceChildren(...nodes);
  const note = (text, cls = 'note') => el('p', { class: cls }, text);

  // ── API key ─────────────────────────────────────────────────────────────
  function showKeyForm(message) {
    const input = el('input', { type: 'password', placeholder: 'xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx', 'aria-label': 'FACEIT API key', autocomplete: 'off', spellcheck: 'false' });
    const save = el('button', { type: 'submit', class: 'save' }, 'Save');
    const status = el('p', { class: 'note' }, message || '');
    const form = el('form', {},
      note('Optional: a FACEIT API key shows the player\'s FACEIT level, Elo and stats right here. It\'s free: sign in at '),
      el('p', { class: 'note' }, el('a', { class: 'help', href: 'https://developers.faceit.com/', target: '_blank', rel: 'noopener' }, 'developers.faceit.com'), ', create an app, then copy its Server-side API key.'),
      el('div', { class: 'row' }, input, save),
      status);
    form.addEventListener('submit', async (e) => {
      e.preventDefault();
      const key = input.value.trim();
      if (!KEY_SHAPE.test(key)) {
        status.className = 'note err';
        status.textContent = 'That doesn\'t look like a FACEIT key (it has the form xxxxxxxx-xxxx-…).';
        return;
      }
      await stellar.storage.set('apiKey', key);
      await stellar.storage.remove('cache');
      load(true);
    });
    show(form);
    input.focus();
  }

  // ── Data ────────────────────────────────────────────────────────────────
  class ApiError extends Error {
    constructor(status, message) { super(message); this.status = status; }
  }

  async function api(path, key) {
    const res = await stellar.net.get(API + path, {
      headers: { Authorization: `Bearer ${key}`, Accept: 'application/json' },
    });
    if (res.status === 404) return null;
    if (res.status === 401 || res.status === 403) throw new ApiError(res.status, 'FACEIT rejected the API key.');
    if (res.status === 429) throw new ApiError(429, 'FACEIT is rate-limiting requests. Try again in a minute.');
    if (res.status < 200 || res.status > 299) throw new ApiError(res.status, `FACEIT answered ${res.status}.`);
    return JSON.parse(res.body);
  }

  async function fetchStats(key) {
    const player = await api(`players?game=cs2&game_player_id=${steamId}`, key);
    if (!player || !player.player_id) return { player: null };
    const stats = await api(`players/${encodeURIComponent(player.player_id)}/stats/cs2`, key);
    // Keep only what the card shows: FACEIT's full answers (per-map segments)
    // would fill the plugin's storage after a few profiles.
    const cs2 = (player.games && player.games.cs2) || {};
    const life = (stats && stats.lifetime) || {};
    const pick = ['Matches', 'Win Rate %', 'Average K/D Ratio', 'Average Headshots %', 'Recent Results'];
    return {
      player: {
        nickname: player.nickname,
        country: player.country,
        faceit_url: player.faceit_url,
        games: { cs2: { skill_level: cs2.skill_level, faceit_elo: cs2.faceit_elo } },
      },
      stats: { lifetime: Object.fromEntries(pick.filter((k) => k in life).map((k) => [k, life[k]])) },
    };
  }

  // Where this player's stats live, one click away, no key needed. They
  // open in Steam's own browser, where those sites work as usual.
  function links() {
    const link = (label, href) => el('a', { class: 'out', href, target: '_blank', rel: 'noopener' }, label + ' ↗');
    return el('div', { class: 'links' },
      link('csstats.gg', `https://csstats.gg/player/${steamId}`),
      link('Leetify', `https://leetify.com/app/profile/${steamId}`));
  }

  async function load(fresh = false) {
    // The links need nothing but the profile, so they show at once; FACEIT's
    // numbers (with a key) follow.
    if (!fresh) show(links(), note('Loading…', 'muted'));
    const key = await stellar.storage.get('apiKey');
    if (!key) {
      // No key: the stats sites, and the key as an option, not a gate.
      const more = el('button', { type: 'button', class: 'linkish' }, 'Show FACEIT level and Elo here');
      more.addEventListener('click', () => showKeyForm());
      return show(links(), el('div', { class: 'muted' }, more));
    }
    const cache = (await stellar.storage.get('cache')) || {};
    const hit = cache[steamId];
    if (!fresh && hit && Date.now() - hit.at < CACHE_MINUTES * 60_000) return render(hit.data, hit.at);
    show(links(), note('Loading FACEIT…', 'muted'));
    try {
      const data = await fetchStats(key);
      const at = Date.now();
      cache[steamId] = { at, data };
      const keep = Object.entries(cache).sort((a, b) => b[1].at - a[1].at).slice(0, CACHE_ENTRIES);
      await stellar.storage.set('cache', Object.fromEntries(keep));
      render(data, at);
    } catch (e) {
      stellar.log.warn(`FACEIT: ${e.message}`);
      if (e.status === 401 || e.status === 403) return showKeyForm(e.message + ' Check it and save it again.');
      const retry = el('button', { type: 'button', class: 'save' }, 'Try again');
      retry.addEventListener('click', () => load(true));
      show(note(e instanceof ApiError ? e.message : 'Couldn\'t reach FACEIT.', 'note err'), el('div', { class: 'muted' }, retry), links());
    }
  }

  // ── Render ──────────────────────────────────────────────────────────────
  const LEVEL_COLOURS = { 1: '#eeeeee', 2: '#1ce400', 3: '#1ce400', 4: '#ffc800', 5: '#ffc800', 6: '#ffc800', 7: '#ffc800', 8: '#ff6309', 9: '#ff6309', 10: '#fe1f00' };
  const num = (v) => (v == null || v === '' ? '–' : Number(v).toLocaleString());

  function render({ player, stats }, at) {
    if (!player) return show(note('No FACEIT CS2 account is linked to this Steam profile.'), links());
    const cs2 = (player.games && player.games.cs2) || {};
    const level = Number(cs2.skill_level) || 0;
    const life = (stats && stats.lifetime) || {};

    const badge = el('span', { class: 'level', style: `--lvl:${LEVEL_COLOURS[level] || '#888'}`, title: `Level ${level || '?'}` }, level ? String(level) : '?');
    const elo = el('div', { class: 'elo' }, num(cs2.faceit_elo), el('small', {}, 'ELO'));
    const url = String(player.faceit_url || '').replace('{lang}', 'en');
    const nickText = String(player.nickname || 'FACEIT profile');
    const nick = url.startsWith('https://www.faceit.com/')
      ? el('a', { class: 'nick', href: url, target: '_blank', rel: 'noopener' }, nickText + ' ↗')
      : el('span', { class: 'nick' }, nickText);
    const cc = /^[a-z]{2}$/i.test(player.country || '') ? el('span', { class: 'cc' }, player.country.toUpperCase()) : null;
    const who = el('div', { class: 'who' }, badge, el('div', {}, elo, el('div', { style: 'display:flex;align-items:center' }, nick, cc)));

    const stat = (label, value) => el('div', {}, el('dt', {}, label), el('dd', {}, value));
    const pct = (v) => (v == null || v === '' ? '–' : `${v}%`);
    const grid = el('dl', {},
      stat('Matches', num(life.Matches)),
      stat('Win rate', pct(life['Win Rate %'])),
      stat('K/D', life['Average K/D Ratio'] ?? '–'),
      stat('Headshots', pct(life['Average Headshots %'])));

    const results = Array.isArray(life['Recent Results']) ? life['Recent Results'].slice(-5) : [];
    const recent = results.length
      ? el('div', { class: 'recent', 'aria-label': `Recent results: ${results.map((r) => (r === '1' ? 'win' : 'loss')).join(', ')}` },
        'Recent', ...results.map((r) => el('b', { class: r === '1' ? 'w' : 'l', 'aria-hidden': 'true' }, r === '1' ? 'W' : 'L')))
      : null;

    const mins = Math.max(0, Math.round((Date.now() - at) / 60_000));
    const when = el('div', { class: 'muted' }, `Data from FACEIT · ${mins < 1 ? 'just now' : `${mins} min ago`}`);
    show(who, grid, recent, links(), when);
  }

  load();
}
