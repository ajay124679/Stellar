// FACEIT Stats: a Stellar example plugin.
//
// On a Steam Community profile, a card with what you want to know about a
// CS2 player before a match: how old the account is, whether it has VAC,
// trade or limited-account restrictions, when they started CS2, their hours,
// and their FACEIT nickname, level, Elo and stats. No API key needed.
//
// Where the numbers come from, all through `stellar.net.get` (made by
// Stellar, never with your Steam cookies):
//
// * Steam's public profile XML: the same profile, games list and CS2
//   achievements anyone signed out can see. "CS2 since" is the player's
//   first CS2 achievement. Private profiles show "Private".
// * FACEIT nickname, level, Elo and lifetime stats: FACEIT's official Data
//   API, with the key Stellar's releases carry (so nobody has to make one),
//   or your own if you save one under ⚙. If neither works, Leetify's public
//   API still has the level of players who use Leetify.
// * The level icons are FACEIT's own (0-10, vector), as FACEIT Enhancer
//   copied them from FACEIT's site; the arrow is FACEIT's mark.
//
// If any of it can't be read, that row says so and the rest still shows.
// The SteamID comes from the page you're on. Nothing is sent to FACEIT or
// Leetify but that SteamID.
//
// Steam Community's class names (`profile_rightcol`, `profile_ban_status`)
// are a decade old and readable, but still Steam's. If they change, the
// card floats in the corner instead of sitting in the right-hand column.

const FACEIT_API = 'https://open.faceit.com/data/v4/';
const LEETIFY_API = 'https://api-public.cs-prod.leetify.com/v3/profile?steam64_id=';
const CACHE_MINUTES = 10;
const CACHE_ENTRIES = 30;
const KEY_SHAPE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
// Stellar's own FACEIT key. Empty here: the release build writes it in from
// the repository's FACEIT_API_KEY secret, so it never sits in the source.
// Without it (a build from source), FACEIT levels come from Leetify.
const SHIPPED_KEY = '';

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
      :host { all: initial; display: block; margin: 0 0 15px; --ok: #90ee90; --bad: #ff6b81; --warn: #ffc857;
        --text: #e1e5e9; --dim: #8f98a0; --orange: #ff5500; }
      :host(.floating) { position: fixed; right: 16px; bottom: 16px; width: 268px; z-index: 2147483644; margin: 0; }
      * { box-sizing: border-box; }
      .card { font: 14px/1.35 "Motiva Sans", Arial, Helvetica, sans-serif; color: var(--text);
        background: rgb(0 0 0 / 0.5); border-radius: 12px; overflow: hidden;
        box-shadow: 0 8px 24px rgb(0 0 0 / 0.3); }
      a { color: inherit; text-decoration: none; }
      button { font: inherit; color: inherit; }
      :focus-visible { outline: 2px solid #66c0f4; outline-offset: 2px; border-radius: 3px; }

      /* Steam account facts */
      .steam { position: relative; background: rgb(255 255 255 / 0.05); padding: 8px 12px 10px; }
      ul { list-style: none; margin: 0; padding: 0; }
      li { display: flex; align-items: baseline; gap: 4px; padding-top: 5px; font-weight: 300; white-space: nowrap; }
      li::before { content: ""; flex: none; width: 6px; height: 6px; margin: 0 6px 0 1px; border-radius: 50%;
        background: var(--dot, var(--ok)); transform: translateY(-2px); box-shadow: 0 0 6px var(--dot, var(--ok)); }
      li:first-child { padding-right: 22px; }
      li.warn { --dot: var(--warn); } li.bad { --dot: var(--bad); } li.unknown { --dot: #5b6670; }
      li b { font-weight: 700; overflow: hidden; text-overflow: ellipsis; }
      li a:hover b, li a:focus-visible b { text-decoration: underline; }
      .flag-ok { color: var(--ok); } .flag-bad { color: var(--bad); }
      .restr b + b { margin-left: 4px; }
      .sites { display: flex; gap: 10px; justify-content: flex-end; margin-top: 7px; font-size: 11px; }
      .sites a { color: var(--dim); }
      .sites a:hover, .sites a:focus-visible { color: #fff; }
      .gear { all: unset; position: absolute; top: 4px; right: 5px; cursor: pointer; color: var(--dim); font-size: 15px;
        width: 28px; height: 28px; display: grid; place-items: center; border-radius: 50%; }
      .gear:hover, .gear:focus-visible { color: #fff; background: rgb(255 255 255 / 0.1); }

      /* FACEIT */
      .faceit { position: relative; border-top: 2px solid #222; isolation: isolate; }
      .cover { position: absolute; inset: 0 0 auto; height: 150px; z-index: -1; opacity: 0.4;
        background: center / cover no-repeat; box-shadow: inset 0 0 30px 10px #000; }
      .cover::after { content: ""; position: absolute; inset: 0; background: linear-gradient(transparent 40%, rgb(0 0 0 / 0.6)); }
      .arrow { position: absolute; top: 5px; right: 5px; width: 22px; height: 22px; display: grid; place-items: center; border-radius: 3px; }
      .arrow:hover, .arrow:focus-visible { background: rgb(255 85 0 / 0.18); }
      .arrow img { width: 16px; height: 16px; display: block; }
      .title { display: flex; justify-content: center; align-items: center; gap: 7px; padding: 8px 30px 0; font-size: 17px;
        min-width: 0; }
      .title a, .title span.name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; display: flex; align-items: center; gap: 7px; }
      .title a:hover .name, .title a:focus-visible .name { text-decoration: underline; }
      .flag { flex: none; width: 24px; height: 18px; border-radius: 2px; object-fit: cover; box-shadow: 0 0 0 1px rgb(0 0 0 / 0.4); }
      .cc { flex: none; font: 700 10px/16px Arial, sans-serif; padding: 0 4px; border-radius: 2px; color: #ddd;
        background: rgb(255 255 255 / 0.12); letter-spacing: 0.05em; }
      .brand { font-weight: 800; font-size: 13px; letter-spacing: 0.08em; color: var(--orange); }
      .lvl { color: var(--dim); font-size: 15px; }
      .level { display: flex; justify-content: center; margin-top: 8px; }
      .level a { border-radius: 50%; }
      .level svg { width: 48px; height: 48px; display: block; filter: drop-shadow(0 2px 6px rgb(0 0 0 / 0.6)); }
      .pager { all: unset; display: block; width: calc(100% - 16px); margin: 8px 8px 0; cursor: pointer; padding: 7px 0 6px; border-radius: 8px;
        background: rgb(255 255 255 / 0.04); }
      .pager:hover { background: rgb(255 255 255 / 0.08); }
      .stats { display: grid; grid-template-columns: repeat(3, 1fr); text-align: center; font-variant-numeric: tabular-nums; }
      .stats div + div { box-shadow: -1px 0 rgb(255 255 255 / 0.08); }
      .stats strong { display: block; color: #fff; font-size: 17px; font-weight: 700; line-height: 1.2; }
      .stats span { display: block; color: var(--dim); font-size: 10px; letter-spacing: 0.08em; text-transform: uppercase; margin-top: 1px; }
      .dots { display: flex; justify-content: center; align-items: center; gap: 4px; margin-top: 6px; color: var(--dim);
        font-size: 10px; letter-spacing: 0.08em; text-transform: uppercase; }
      .dots i { width: 4px; height: 4px; border-radius: 50%; background: rgb(255 255 255 / 0.25); }
      .dots i.on { background: var(--orange); }
      .dots em { font-style: normal; margin-left: 4px; }
      .pager:hover .dots em, .pager:focus-visible .dots em { color: #fff; }
      .msg { display: flex; align-items: center; gap: 11px; padding: 12px 14px 10px; }
      .msg svg { flex: none; width: 34px; height: 34px; }
      .msg strong { display: block; font-size: 14px; color: #fff; }
      .msg small { display: block; color: var(--dim); font-size: 12px; margin-top: 1px; }
      .more { display: block; text-align: center; font-size: 14px; line-height: 28px; height: 30px; margin-top: 10px; color: #fff;
        background: rgb(241 99 0 / 0.05); border-top: 2px dashed rgb(255 103 0 / 0.5); }
      .more:hover, .more:focus-visible { background: rgb(241 99 0 / 0.16); outline-offset: -2px; }
      button.more { all: unset; display: block; width: 100%; text-align: center; font-size: 14px; line-height: 28px; height: 30px;
        margin-top: 10px; color: #fff; cursor: pointer; background: rgb(241 99 0 / 0.05); border-top: 2px dashed rgb(255 103 0 / 0.5); }
      .msg + .more { margin-top: 2px; }
      .pager:focus-visible, .gear:focus-visible, button.more:focus-visible, .btn:focus-visible { outline: 2px solid #66c0f4; outline-offset: -2px; }

      /* Loading */
      .sk { display: block; height: 12px; margin: 9px 0 0 13px; border-radius: 3px; width: var(--w, 70%);
        background: linear-gradient(90deg, rgb(255 255 255 / 0.06), rgb(255 255 255 / 0.14), rgb(255 255 255 / 0.06)) 0 0 / 200% 100%;
        animation: sk 1.2s linear infinite; }
      .sk.ring { width: 48px; height: 48px; border-radius: 50%; margin: 10px auto 0; }
      @keyframes sk { to { background-position: -200% 0; } }
      @media (prefers-reduced-motion: reduce) { .sk { animation: none; } }

      /* Key form */
      form { display: grid; gap: 7px; padding: 12px; font-size: 12px; color: #acb2b8; }
      form p { margin: 0; }
      .row { display: flex; gap: 6px; }
      input { flex: 1; min-width: 0; font: 12px/1 Consolas, monospace; padding: 7px 8px; border-radius: 3px; border: 1px solid #4c6b82;
        background: #0e1a24; color: #fff; }
      .btn { all: unset; cursor: pointer; padding: 6px 12px; border-radius: 3px; font-weight: 600; color: #fff; background: var(--orange); text-align: center; }
      .btn:hover, .btn:focus-visible { background: #ff7a33; }
      .btn.quiet { background: rgb(255 255 255 / 0.1); }
      .btn.quiet:hover, .btn.quiet:focus-visible { background: rgb(255 255 255 / 0.18); }
      .help { color: #66c0f4; text-decoration: underline; }
      .err { color: #ff8f8f; }
    </style>
    <section class="card" aria-label="CS2 and FACEIT summary">
      <div class="steam" aria-live="polite"></div>
      <div class="faceit" aria-live="polite"></div>
    </section>`;
  const steamBox = root.querySelector('.steam');
  const faceitBox = root.querySelector('.faceit');

  const column = document.querySelector('.profile_rightcol');
  if (column) column.prepend(host);
  else {
    // Private profiles and Steam layout changes have no right-hand column.
    stellar.log.info('FACEIT Stats: no right-hand column on this profile; showing the card in the corner');
    host.classList.add('floating');
    document.body.append(host);
  }
  stellar.onUnload(() => host.remove());

  // ── Helpers ─────────────────────────────────────────────────────────────
  const el = (tag, props = {}, ...kids) => {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(props)) {
      if (v == null) continue;
      if (k === 'class') e.className = v;
      else if (k === 'style') e.style.cssText = v;
      else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
      else e.setAttribute(k, v);
    }
    e.append(...kids.flat().filter((k) => k != null && k !== false));
    return e;
  };
  const out = (href, props, ...kids) => el('a', { href, target: '_blank', rel: 'noopener noreferrer', ...props }, ...kids);
  const svg = (markup) => {
    const t = document.createElement('template');
    t.innerHTML = markup;
    return t.content.firstElementChild;
  };
  const num = (v, digits) => {
    const n = typeof v === 'string' ? Number(v.replace(/,/g, '')) : Number(v);
    if (v == null || v === '' || !Number.isFinite(n)) return null;
    return n.toLocaleString('en-US', digits == null ? undefined : { maximumFractionDigits: digits, minimumFractionDigits: 0 });
  };
  const dateText = (d) => d.toLocaleDateString('en-US', { year: 'numeric', month: 'long', day: 'numeric' });
  const years = (d) => (Date.now() - d.getTime()) / (365.25 * 86_400_000);

  async function get(url, headers) {
    const res = await stellar.net.get(url, { headers });
    return res;
  }

  // ── Steam: public profile XML ───────────────────────────────────────────
  const base = `https://steamcommunity.com/profiles/${steamId}`;

  async function xml(url) {
    const res = await get(url, { Accept: 'text/xml' });
    if (res.status !== 200) throw new Error(`Steam answered ${res.status}`);
    const doc = new DOMParser().parseFromString(res.body, 'text/xml');
    if (doc.querySelector('parsererror')) throw new Error('Steam sent something other than XML');
    return doc;
  }
  const text = (doc, sel) => {
    const t = doc && doc.querySelector(sel);
    return t ? t.textContent.trim() : null;
  };

  async function fetchSteam() {
    const [profile, games, stats] = await Promise.allSettled([
      xml(`${base}/?xml=1`),
      xml(`${base}/games/?tab=all&xml=1`),
      xml(`${base}/stats/CSGO/?xml=1`),
    ]);
    for (const [what, r] of [['profile', profile], ['games', games], ['CS2 stats', stats]]) {
      if (r.status === 'rejected') stellar.log.info(`FACEIT Stats: Steam ${what} for ${steamId}: ${r.reason && r.reason.message}`);
    }
    const p = profile.status === 'fulfilled' ? profile.value : null;
    const g = games.status === 'fulfilled' ? games.value : null;
    const s = stats.status === 'fulfilled' ? stats.value : null;

    const info = { privacy: text(p, 'privacyState') };
    info.created = text(p, 'memberSince');
    if (p && text(p, 'vacBanned') != null) {
      info.vac = text(p, 'vacBanned') !== '0';
      info.trade = (text(p, 'tradeBanState') || 'None') !== 'None';
      info.limited = text(p, 'isLimitedAccount') === '1';
    }

    // Hours: the full games list, else the profile's recently played.
    const cs = g && [...g.querySelectorAll('game')].find((x) => text(x, 'appID') === '730');
    if (cs) {
      info.hours = text(cs, 'hoursOnRecord') || '0';
      info.recent = text(cs, 'hoursLast2Weeks') || '0';
    } else if (g && g.querySelector('games')) {
      info.hours = '0';
      info.recent = '0';
    } else if (p) {
      const mp = [...p.querySelectorAll('mostPlayedGame')].find((x) => /\/app\/730\b/.test(text(x, 'gameLink') || ''));
      if (mp) {
        info.hours = text(mp, 'hoursOnRecord');
        info.recent = text(mp, 'hoursPlayed');
      }
    }

    // CS2 since: the earliest achievement unlocked.
    if (s) {
      const times = [...s.querySelectorAll('unlockTimestamp')].map((t) => Number(t.textContent)).filter((n) => n > 0);
      if (times.length) info.since = Math.min(...times) * 1000;
      else if (s.querySelector('achievements')) info.since = 0;
    }
    return info;
  }

  // What the page itself shows, for when the XML can't be read.
  function fromPage(info) {
    // Steam shows a ban line on the profile only when there is a ban.
    if (info.vac == null && document.querySelector('.profile_rightcol')) {
      const ban = document.querySelector('.profile_ban_status');
      const t = (ban && ban.textContent) || '';
      info.vac = /VAC ban/i.test(t);
      info.trade = /trade ban/i.test(t);
      info.limited = null;
    }
    if (info.hours == null) {
      for (const g of document.querySelectorAll('.recent_game')) {
        if (!g.querySelector('a[href*="/app/730"]')) continue;
        const m = /([\d,.]+)\s*hrs? on record/i.exec(g.textContent || '');
        if (m) info.hours = m[1];
      }
    }
    return info;
  }

  function renderSteam(info) {
    const priv = info.privacy && info.privacy !== 'public';
    const row = (cls, label, value, title, href) => {
      const v = value == null ? el('b', {}, priv ? 'Private' : 'Unknown') : el('b', {}, value);
      return el('li', { class: value == null ? 'unknown' : cls, title }, `${label}:`, href && value != null ? out(href, {}, v) : v);
    };

    const created = info.created ? new Date(info.created) : null;
    const createdOk = created && !Number.isNaN(created.getTime());
    const age = createdOk ? years(created) : null;

    let restr;
    if (info.vac == null) restr = row('', 'Restrictions', null, 'Steam didn\'t say');
    else {
      const flag = (name, on, what) => el('b', { class: on ? 'flag-bad' : on === false ? 'flag-ok' : '', title: on ? what : on === false ? `No ${what.toLowerCase()}` : 'Unknown' }, name);
      const any = info.vac || info.trade || info.limited;
      restr = el('li', { class: `restr ${any ? 'bad' : ''}` }, 'Restrictions:',
        flag('VAC', info.vac, 'VAC ban on record'),
        flag('Trade', info.trade, 'Trade ban or probation'),
        flag('Limited', info.limited, 'Limited account (has spent under $5 on Steam)'));
    }

    const since = info.since ? new Date(info.since) : null;
    const hours = num(info.hours, 1);
    const recent = num(info.recent, 1);

    steamBox.replaceChildren(
      el('button', { type: 'button', class: 'gear', title: 'FACEIT API key (optional)', 'aria-label': 'FACEIT API key settings', onclick: () => showKeyForm() }, '⚙'),
      el('ul', {},
        row(age != null && age < 1 ? 'bad' : age != null && age < 2 ? 'warn' : '', 'Created',
          createdOk ? dateText(created) : info.created, age != null ? `${age.toFixed(1)} years old` : null),
        restr,
        row(since && years(since) < 0.5 ? 'warn' : '', 'CS2 since',
          since ? dateText(since) : info.since === 0 ? 'No achievements' : null,
          'The day of their first CS2 achievement'),
        row(hours != null && Number(info.hours.replace(/,/g, '')) < 100 ? 'warn' : '', 'CS total hours', hours,
          'Hours on record in Counter-Strike 2', `${base}/games/?tab=all`),
        row('', 'CS2 last 2 weeks hours', recent, null, `${base}/games/?tab=recent`)),
      el('div', { class: 'sites' },
        out(`https://csstats.gg/player/${steamId}`, {}, 'csstats.gg ↗'),
        out(`https://leetify.com/app/profile/${steamId}`, {}, 'Leetify ↗')));
  }

  // ── FACEIT ──────────────────────────────────────────────────────────────
  class ApiError extends Error {
    constructor(status, message) { super(message); this.status = status; }
  }

  async function faceitApi(path, key) {
    const res = await get(FACEIT_API + path, { Authorization: `Bearer ${key}`, Accept: 'application/json' });
    if (res.status === 404) return null;
    if (res.status === 401 || res.status === 403) throw new ApiError(res.status, 'FACEIT rejected the API key.');
    if (res.status === 429) throw new ApiError(429, 'FACEIT is rate-limiting requests. Try again in a minute.');
    if (res.status < 200 || res.status > 299) throw new ApiError(res.status, `FACEIT answered ${res.status}.`);
    return JSON.parse(res.body);
  }

  // With your own key: FACEIT's official Data API.
  async function fromFaceit(key) {
    const player = await faceitApi(`players?game=cs2&game_player_id=${steamId}`, key);
    if (!player || !player.player_id) return { source: 'faceit', found: false };
    const stats = await faceitApi(`players/${encodeURIComponent(player.player_id)}/stats/cs2`, key);
    const cs2 = (player.games && player.games.cs2) || {};
    const life = (stats && stats.lifetime) || {};
    const url = String(player.faceit_url || '').replace('{lang}', 'en');
    const pct = (v) => (num(v) == null ? null : `${num(v)}%`);
    return {
      source: 'faceit',
      found: true,
      nickname: player.nickname || null,
      country: player.country || null,
      cover: player.cover_image || null,
      url: url.startsWith('https://www.faceit.com/') ? url : null,
      level: Number(cs2.skill_level) || 0,
      pages: [
        [['Matches', num(life.Matches)], ['ELO', num(cs2.faceit_elo)], ['K/D', life['Average K/D Ratio'] ?? null]],
        [['Headshots', pct(life['Average Headshots %'])], ['ADR', num(life.ADR, 1)], ['Win rate', pct(life['Win Rate %'])]],
      ],
    };
  }

  // Without a key: Leetify's public API, which carries the FACEIT level of
  // players who use Leetify.
  async function fromLeetify() {
    const res = await get(LEETIFY_API + steamId, { Accept: 'application/json' });
    if (res.status === 404) return { source: 'leetify', found: false };
    if (res.status === 429) throw new ApiError(429, 'Leetify is rate-limiting requests. Try again in a minute.');
    if (res.status !== 200) throw new ApiError(res.status, `Leetify answered ${res.status}.`);
    const d = JSON.parse(res.body);
    const ranks = d.ranks || {};
    if (!ranks.faceit) return { source: 'leetify', found: false, leetify: true };
    const rating = d.rating || {};
    const win = Number(d.winrate);
    return {
      source: 'leetify',
      found: true,
      nickname: null,
      name: typeof d.name === 'string' ? d.name : null,
      level: Number(ranks.faceit) || 0,
      pages: [
        [['Premier', num(ranks.premier)], ['Win rate', Number.isFinite(win) ? `${Math.round(win <= 1 ? win * 100 : win)}%` : null], ['Matches', num(d.total_matches)]],
        [['Aim', num(rating.aim, 0)], ['Utility', num(rating.utility, 0)], ['Leetify', Number.isFinite(Number(ranks.leetify)) && ranks.leetify != null ? `${ranks.leetify > 0 ? '+' : ''}${num(ranks.leetify, 2)}` : null]],
      ],
    };
  }

  // Your key, else Stellar's, else Leetify. If Stellar's key is refused or
  // rate-limited, Leetify still answers for players who use it.
  async function fetchFaceit() {
    const own = await stellar.storage.get('apiKey');
    if (own) return fromFaceit(own);
    if (KEY_SHAPE.test(SHIPPED_KEY)) {
      try {
        return await fromFaceit(SHIPPED_KEY);
      } catch (e) {
        stellar.log.warn(`FACEIT Stats: Stellar's FACEIT key didn't work (${e.message}); using Leetify`);
      }
    }
    return fromLeetify();
  }

  // FACEIT's own skill level icons (0 = no level), as FACEIT's site draws them.
  const LEVEL_ICONS = {
    0: '<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="12" fill="#1F1F22"/><path fill-rule="evenodd" clip-rule="evenodd" d="M16.685 17.467a7.2 7.2 0 1 0-9.371 0l-1.563 1.822A9.58 9.58 0 0 1 2.4 12 9.6 9.6 0 0 1 12 2.4a9.6 9.6 0 0 1 9.6 9.6 9.58 9.58 0 0 1-3.352 7.29l-1.563-1.823z" fill="#CDCDCD" fill-opacity=".1"/></svg>',
    1: '<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="12" fill="#1F1F22"/><path fill-rule="evenodd" clip-rule="evenodd" d="M16.685 17.467a7.2 7.2 0 1 0-9.371 0l-1.563 1.822A9.58 9.58 0 0 1 2.4 12 9.6 9.6 0 0 1 12 2.4a9.6 9.6 0 0 1 9.6 9.6 9.58 9.58 0 0 1-3.352 7.29l-1.563-1.823z" fill="#CDCDCD" fill-opacity=".1"/><path fill-rule="evenodd" clip-rule="evenodd" d="M5.894 15.816L3.858 17.09a9.656 9.656 0 0 0 1.894 2.2l1.562-1.822a7.206 7.206 0 0 1-1.42-1.65z" fill="#EEE"/><path d="M11.765 10.233l-1.487.824v-1.034L12 8.948h.991V14.4h-1.226v-4.167z" fill="#EEE"/></svg>',
    2: '<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="12" fill="#1F1F22"/><path fill-rule="evenodd" clip-rule="evenodd" d="M16.685 17.467a7.2 7.2 0 1 0-9.371 0l-1.563 1.822A9.58 9.58 0 0 1 2.4 12 9.6 9.6 0 0 1 12 2.4a9.6 9.6 0 0 1 9.6 9.6 9.58 9.58 0 0 1-3.352 7.29l-1.563-1.823z" fill="#CDCDCD" fill-opacity=".1"/><path fill-rule="evenodd" clip-rule="evenodd" d="M5.257 14.53l-2.249.842a9.613 9.613 0 0 0 2.743 3.917l1.563-1.822a7.206 7.206 0 0 1-2.057-2.938z" fill="#1CE400"/><path d="M10.05 13.157c0-.303.084-.566.252-.79a1.6 1.6 0 0 1 .655-.512 8.17 8.17 0 0 1 .748-.286 2.78 2.78 0 0 0 .663-.302c.157-.107.235-.233.235-.378v-.698c0-.173-.07-.288-.21-.344-.15-.062-.386-.092-.705-.092-.387 0-.896.07-1.529.21V9.04a8.523 8.523 0 0 1 1.756-.177c.66 0 1.15.101 1.47.303.324.201.487.537.487 1.008v.756c0 .285-.087.534-.26.747a1.567 1.567 0 0 1-.656.47c-.252.107-.51.202-.773.286a2.65 2.65 0 0 0-.68.336c-.162.123-.244.27-.244.437v.277h2.621v.916h-3.83v-1.243z" fill="#1CE400"/></svg>',
    3: '<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="12" fill="#1F1F22"/><path fill-rule="evenodd" clip-rule="evenodd" d="M16.686 17.467a7.2 7.2 0 1 0-9.371 0l-1.563 1.822A9.58 9.58 0 0 1 2.4 12 9.6 9.6 0 0 1 12 2.4a9.6 9.6 0 0 1 9.6 9.6 9.58 9.58 0 0 1-3.352 7.29l-1.562-1.823z" fill="#CDCDCD" fill-opacity=".1"/><path fill-rule="evenodd" clip-rule="evenodd" d="M2.4 12a9.58 9.58 0 0 0 3.352 7.29l1.562-1.823A7.184 7.184 0 0 1 4.801 12H2.4z" fill="#1CE400"/><path d="M11.79 14.484c-.47 0-1.08-.042-1.831-.126v-.975l.269.05c.106.023.165.037.176.043l.286.05c.067.011.21.028.428.05.168.017.339.026.513.026.324 0 .548-.04.672-.118.128-.078.193-.227.193-.445v-.63c0-.263-.283-.395-.849-.395h-.99v-.84h.99c.437 0 .656-.16.656-.479v-.529a.453.453 0 0 0-.068-.269c-.044-.067-.126-.114-.243-.142a2.239 2.239 0 0 0-.504-.042c-.32 0-.812.033-1.479.1V8.94c.762-.05 1.3-.076 1.613-.076.683 0 1.176.079 1.479.235.308.157.462.434.462.832v.899a.62.62 0 0 1-.152.42.703.703 0 0 1-.37.227c.494.173.74.445.74.814v.89c0 .466-.16.799-.479 1-.319.202-.823.303-1.512.303z" fill="#1CE400"/></svg>',
    4: '<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="12" fill="#1F1F22"/><path fill-rule="evenodd" clip-rule="evenodd" d="M16.686 17.467a7.2 7.2 0 1 0-9.371 0l-1.563 1.822A9.58 9.58 0 0 1 2.4 12 9.6 9.6 0 0 1 12 2.4a9.6 9.6 0 0 1 9.6 9.6 9.58 9.58 0 0 1-3.352 7.29l-1.562-1.823z" fill="#CDCDCD" fill-opacity=".1"/><path fill-rule="evenodd" clip-rule="evenodd" d="M6.91 6.91L5.211 5.211A9.57 9.57 0 0 0 2.4 12a9.58 9.58 0 0 0 3.352 7.289l1.562-1.822A7.184 7.184 0 0 1 4.801 12c0-1.988.805-3.788 2.108-5.09z" fill="#FFC800"/><path d="M12.303 13.3h-2.52v-.967l2.243-3.385h1.386v3.47H14v.881h-.588v1.1h-1.109v-1.1zm0-.883v-2.31l-1.47 2.31h1.47z" fill="#FFC800"/></svg>',
    5: '<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="12" fill="#1F1F22"/><path fill-rule="evenodd" clip-rule="evenodd" d="M16.686 17.467a7.2 7.2 0 1 0-9.371 0l-1.563 1.822A9.58 9.58 0 0 1 2.4 12 9.6 9.6 0 0 1 12 2.4a9.6 9.6 0 0 1 9.6 9.6 9.58 9.58 0 0 1-3.352 7.29l-1.562-1.823z" fill="#CDCDCD" fill-opacity=".1"/><path fill-rule="evenodd" clip-rule="evenodd" d="M12 2.4A9.6 9.6 0 0 0 2.4 12a9.58 9.58 0 0 0 3.352 7.29l1.562-1.823A7.2 7.2 0 0 1 12 4.8V2.4z" fill="#FFC800"/><path d="M11.815 14.484c-.386 0-.966-.031-1.739-.093v-1.016c.695.129 1.218.193 1.571.193.308 0 .532-.033.672-.1a.357.357 0 0 0 .21-.337v-.814c0-.152-.05-.258-.151-.32-.101-.067-.266-.1-.496-.1h-1.68V8.948h3.444v.941H11.43v1.109h.856c.325 0 .642.061.95.185a.909.909 0 0 1 .554.865v1.142c0 .219-.042.415-.126.588-.084.168-.19.297-.32.387a1.315 1.315 0 0 1-.453.201c-.185.05-.364.084-.537.101a10.05 10.05 0 0 1-.538.017z" fill="#FFC800"/></svg>',
    6: '<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="12" fill="#1F1F22"/><path fill-rule="evenodd" clip-rule="evenodd" d="M16.686 17.467a7.2 7.2 0 1 0-9.371 0l-1.563 1.822A9.58 9.58 0 0 1 2.4 12 9.6 9.6 0 0 1 12 2.4a9.6 9.6 0 0 1 9.6 9.6 9.58 9.58 0 0 1-3.352 7.29l-1.562-1.823z" fill="#CDCDCD" fill-opacity=".1"/><path fill-rule="evenodd" clip-rule="evenodd" d="M15.816 5.895a7.2 7.2 0 0 0-8.502 11.572l-1.562 1.822A9.58 9.58 0 0 1 2.4 12 9.6 9.6 0 0 1 12 2.4c1.87 0 3.613.535 5.089 1.458l-1.273 2.037z" fill="#FFC800"/><path d="M11.992 14.484a5.99 5.99 0 0 1-.613-.025 2.48 2.48 0 0 1-.496-.11 1.24 1.24 0 0 1-.453-.243 1.184 1.184 0 0 1-.286-.437 1.89 1.89 0 0 1-.118-.689v-2.537c0-.268.045-.506.135-.714.095-.212.215-.375.361-.487.123-.095.288-.173.496-.235a2.71 2.71 0 0 1 .604-.126c.213-.011.406-.017.58-.017.24 0 .745.028 1.512.084v.9c-.756-.09-1.296-.135-1.621-.135-.269 0-.46.014-.571.042-.112.028-.188.084-.227.168-.034.078-.05.22-.05.428v.647h.898c.303 0 .521.005.655.017.135.005.286.03.454.075.18.045.31.11.395.193.09.079.168.2.235.362.062.168.092.366.092.596v.74c0 .257-.039.484-.117.68-.079.19-.18.338-.303.445-.112.1-.26.182-.445.243a2.04 2.04 0 0 1-.537.11 5.58 5.58 0 0 1-.58.025zm.017-.815c.246 0 .417-.014.512-.042.101-.028.165-.081.193-.16a1.51 1.51 0 0 0 .042-.428v-.79c0-.134-.016-.23-.05-.285-.034-.062-.104-.104-.21-.126a2.557 2.557 0 0 0-.496-.034h-.756v1.243c0 .19.014.328.042.412.034.084.101.14.202.168.106.028.28.042.52.042z" fill="#FFC800"/></svg>',
    7: '<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="12" fill="#1F1F22"/><path fill-rule="evenodd" clip-rule="evenodd" d="M16.686 17.467a7.2 7.2 0 1 0-9.371 0l-1.563 1.822A9.58 9.58 0 0 1 2.4 12 9.6 9.6 0 0 1 12 2.4a9.6 9.6 0 0 1 9.6 9.6 9.58 9.58 0 0 1-3.352 7.29l-1.562-1.823z" fill="#CDCDCD" fill-opacity=".1"/><path fill-rule="evenodd" clip-rule="evenodd" d="M17.934 7.92a7.2 7.2 0 1 0-10.62 9.546L5.752 19.29A9.58 9.58 0 0 1 2.4 12a9.6 9.6 0 0 1 17.512-5.44l-1.978 1.36z" fill="#FFC800"/><path d="M12.546 9.906H9.9v-.958h4v.84L11.807 14.4h-1.36l2.1-4.494z" fill="#FFC800"/></svg>',
    8: '<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="12" fill="#1F1F22"/><path fill-rule="evenodd" clip-rule="evenodd" d="M16.686 17.467a7.2 7.2 0 1 0-9.371 0l-1.563 1.822A9.58 9.58 0 0 1 2.4 12 9.6 9.6 0 0 1 12 2.4a9.6 9.6 0 0 1 9.6 9.6 9.58 9.58 0 0 1-3.352 7.29l-1.562-1.823z" fill="#CDCDCD" fill-opacity=".1"/><path fill-rule="evenodd" clip-rule="evenodd" d="M19.2 12h2.4A9.6 9.6 0 0 0 12 2.4 9.6 9.6 0 0 0 2.4 12a9.58 9.58 0 0 0 3.352 7.29l1.562-1.823A7.2 7.2 0 1 1 19.2 12z" fill="#FF6309"/><path d="M12 14.484c-.723 0-1.252-.09-1.588-.269-.33-.18-.496-.49-.496-.932v-.941c0-.18.09-.347.269-.504.179-.157.392-.263.638-.32v-.033a.879.879 0 0 1-.504-.235.614.614 0 0 1-.218-.462v-.781c0-.392.143-.68.428-.866.291-.184.781-.277 1.47-.277s1.176.093 1.462.277c.291.185.437.474.437.866v.78a.614.614 0 0 1-.219.463.879.879 0 0 1-.504.235v.034c.247.056.46.162.639.319s.268.325.268.504v.94c0 .454-.17.768-.512.941-.342.174-.865.26-1.57.26zm0-3.293c.246 0 .416-.034.512-.1.1-.074.15-.188.15-.345v-.63c0-.163-.05-.277-.15-.345-.096-.072-.266-.109-.513-.109-.246 0-.42.037-.52.11-.096.067-.143.181-.143.344v.63a.41.41 0 0 0 .142.336c.09.073.264.11.521.11zm0 2.495c.24 0 .414-.014.52-.042.112-.028.185-.076.218-.143.04-.067.06-.174.06-.32v-.738c0-.163-.048-.283-.144-.362-.095-.072-.31-.109-.646-.109-.32 0-.535.037-.647.11-.107.067-.16.187-.16.36v.74c0 .145.017.252.05.32.04.066.113.114.219.142.112.028.288.042.53.042z" fill="#FF6309"/></svg>',
    9: '<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="12" fill="#1F1F22"/><path fill-rule="evenodd" clip-rule="evenodd" d="M16.686 17.467a7.2 7.2 0 1 0-9.371 0l-1.563 1.822A9.58 9.58 0 0 1 2.4 12 9.6 9.6 0 0 1 12 2.4a9.6 9.6 0 0 1 9.6 9.6 9.58 9.58 0 0 1-3.352 7.29l-1.562-1.823z" fill="#CDCDCD" fill-opacity=".1"/><path fill-rule="evenodd" clip-rule="evenodd" d="M18.517 15.066a7.2 7.2 0 1 0-11.202 2.4L5.751 19.29A9.58 9.58 0 0 1 2.4 12 9.6 9.6 0 0 1 12 2.4a9.6 9.6 0 0 1 9.6 9.6 9.563 9.563 0 0 1-.91 4.089l-2.173-1.023z" fill="#FF6309"/><path d="M11.84 14.484c-.48 0-.999-.028-1.553-.084v-.874c.717.079 1.229.118 1.537.118.286 0 .493-.02.622-.059.128-.04.212-.112.252-.218.044-.107.067-.275.067-.504v-.513h-.907c-.303 0-.521-.003-.656-.008a2.63 2.63 0 0 1-.453-.084.898.898 0 0 1-.395-.193 1.052 1.052 0 0 1-.235-.37 1.706 1.706 0 0 1-.093-.588v-.74c0-.257.04-.48.118-.671.078-.196.18-.35.302-.462.112-.095.258-.174.437-.235.185-.062.367-.101.546-.118.213-.011.406-.017.58-.017.263 0 .47.009.621.025.157.012.322.045.496.101a1.129 1.129 0 0 1 .74.689 1.9 1.9 0 0 1 .117.689v2.537c0 .565-.171.971-.513 1.218-.336.24-.879.36-1.63.36zm.925-2.949V10.26c0-.19-.017-.322-.05-.395-.029-.073-.093-.12-.194-.143a2.73 2.73 0 0 0-.529-.034 2.11 2.11 0 0 0-.504.042.26.26 0 0 0-.193.152c-.034.072-.05.198-.05.378v.831c0 .135.016.233.05.294.033.056.1.095.201.118a2.7 2.7 0 0 0 .504.033h.765z" fill="#FF6309"/></svg>',
    10: '<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="12" fill="#1F1F22"/><path fill-rule="evenodd" clip-rule="evenodd" d="M16.686 17.467a7.2 7.2 0 1 0-9.371 0l-1.563 1.822A9.58 9.58 0 0 1 2.4 12 9.6 9.6 0 0 1 12 2.4a9.6 9.6 0 0 1 9.6 9.6 9.58 9.58 0 0 1-3.352 7.29l-1.562-1.823z" fill="#CDCDCD" fill-opacity=".1"/><path fill-rule="evenodd" clip-rule="evenodd" d="M16.686 17.467a7.2 7.2 0 1 0-9.371 0l-1.563 1.822A9.58 9.58 0 0 1 2.4 12 9.6 9.6 0 0 1 12 2.4a9.6 9.6 0 0 1 9.6 9.6 9.58 9.58 0 0 1-3.352 7.29l-1.562-1.823z" fill="#FE1F00"/><path d="M9.233 10.233l-1.487.824v-1.034l1.722-1.075h.991V14.4H9.233v-4.167zm4.595 4.251c-.246 0-.448-.009-.604-.025a3.295 3.295 0 0 1-.513-.101 1.237 1.237 0 0 1-.462-.235 1.202 1.202 0 0 1-.294-.454 1.7 1.7 0 0 1-.126-.689v-2.612c0-.258.04-.485.118-.68a1.23 1.23 0 0 1 .302-.463c.107-.095.252-.17.437-.226a2.45 2.45 0 0 1 .554-.118c.213-.011.41-.017.588-.017.252 0 .454.009.605.025a2.4 2.4 0 0 1 .504.101c.202.062.361.143.479.244.118.1.218.246.302.437.084.19.126.422.126.697v2.612c0 .258-.042.485-.126.68a1.15 1.15 0 0 1-.302.454 1.32 1.32 0 0 1-.462.235c-.19.062-.372.098-.546.11a5.58 5.58 0 0 1-.58.025zm.017-.79c.235 0 .403-.014.504-.042a.306.306 0 0 0 .202-.176c.033-.084.05-.221.05-.412v-2.78c0-.19-.017-.328-.05-.412a.282.282 0 0 0-.202-.168c-.1-.033-.269-.05-.504-.05-.24 0-.414.017-.52.05a.282.282 0 0 0-.202.168c-.034.084-.05.221-.05.412v2.78c0 .19.016.328.05.412.033.084.1.143.201.176.107.028.28.042.521.042z" fill="#FE1F00"/></svg>',
  };
  function gauge(level) {
    const icon = svg(LEVEL_ICONS[level] || LEVEL_ICONS[0]);
    icon.setAttribute('role', 'img');
    icon.setAttribute('aria-label', `FACEIT level ${level || 'unknown'}`);
    return icon;
  }
  // FACEIT's arrow mark, linking to the player's FACEIT profile.
  const ARROW = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAAAXNSR0IArs4c6QAAAARnQU1BAACxjwv8YQUAAAAJcEhZcwAADsMAAA7DAcdvqGQAAAAZdEVYdFNvZnR3YXJlAHBhaW50Lm5ldCA0LjAuMTM0A1t6AAAB3UlEQVRYR+2WwWoTURSGf2MaTdKsuii4EOmymyK4d6E7N4Kko7WTJjOZTBIDWnwA3bgT3LgT+gDFF1AEly7FB9CNqyKoUAqF3HuO/5QJDKEtLZm5WdgfPoZ7h3vPxzAz9+Ai/230Nsrq43o6dB9pYyQdbKdDt9Et3JB2aV86JfcCqrjEwh80uKzzEQhK7aT4kUBYdisgQfUai/7RsKwJ7gW6C++1u6ATJHIoIFHlgUYVzcI5NwLypLEkvSt7Gl/VLBJXHQn0qzs6qOk0MnQgIMP6HSI6rOs0nC9WQJ4v12W0+F1HDT0OGTW28Tn5JxeExLXXMljUE0mewLiJHdPEb3KQN9xbzDr0RJrpWSD3sWQ8PCVfxx4XebzpgodTh5GC/+l1rNlHeMubv3jVIpGNU05DbaJiNuCZx/hIjN3kopyRzTMex0njYH28ND5+2BYX54S0ztkP6AuUxj7umhZ2zRYO2VToTMzSkIjPF7eDZ7aDb0Qk4IbnJZxBYJKjFzfALfLOhvgrXW58VvIQyEZ7qHHjkCJfbBdWIhY5nXwFspEYqyzwxkbYkx6LHUeRApMknzOLeRT6xKvVmG1hCueKF8hGB1hh0Vfkp/bnIDAJP+eyDHBP+riZTl1kXgH+AUCxwMC91sg8AAAAAElFTkSuQmCC';

  function flag(country) {
    if (!/^[a-z]{2}$/i.test(country || '')) return null;
    const cc = country.toLowerCase();
    const chip = el('span', { class: 'cc', title: cc.toUpperCase() }, cc.toUpperCase());
    const img = el('img', { class: 'flag', src: `https://flagcdn.com/w40/${cc}.png`, alt: cc.toUpperCase(), referrerpolicy: 'no-referrer', width: '24', height: '18' });
    img.addEventListener('error', () => img.replaceWith(chip), { once: true });
    return img;
  }

  function renderFaceit(f, at) {
    const finder = `https://faceitfinder.com/profile/${steamId}`;
    const age = () => {
      const mins = Math.max(0, Math.round((Date.now() - at) / 60_000));
      return mins < 1 ? 'just now' : `${mins} min ago`;
    };
    faceitBox.dataset.source = f.source;
    if (!f.found) {
      const keyed = f.source === 'faceit';
      return faceitBox.replaceChildren(
        el('div', { class: 'msg' }, gauge(0),
          el('div', {},
            el('strong', {}, keyed ? 'No FACEIT account' : 'No public FACEIT level'),
            el('small', {}, keyed ? 'None is linked to this Steam profile' : 'They aren\'t on Leetify'))),
        out(finder, { class: 'more', title: `Checked ${age()}` }, 'Find on FACEIT'));
    }

    const profile = f.url || (f.nickname ? `https://www.faceit.com/en/players/${encodeURIComponent(f.nickname)}` : finder);
    // With FACEIT's own data, the nickname and flag; from Leetify there's no
    // nickname, so just the level.
    const title = f.nickname
      ? out(profile, {}, flag(f.country), el('span', { class: 'name' }, f.nickname))
      : el('span', { class: 'name' }, el('span', { class: 'brand' }, 'FACEIT'), el('span', { class: 'lvl' }, `Level ${f.level || '–'}`));

    let page = 0;
    const statsRow = el('div', { class: 'stats' });
    const dots = el('div', { class: 'dots', 'aria-hidden': 'true' }, f.pages.map(() => el('i')), el('em', {}, 'More'));
    const showPage = () => {
      statsRow.replaceChildren(...f.pages[page].map(([label, value]) =>
        el('div', {}, el('strong', {}, value == null ? '–' : String(value)), el('span', {}, label))));
      [...dots.children].forEach((d, i) => d.classList.toggle('on', i === page));
      pager.setAttribute('aria-label', `${f.pages[page].map(([l, v]) => `${l} ${v ?? 'unknown'}`).join(', ')}. Show more stats`);
    };
    const pager = el('button', { type: 'button', class: 'pager', title: 'More stats', onclick: () => { page = (page + 1) % f.pages.length; showPage(); } }, statsRow, dots);
    showPage();

    const detailed = f.nickname ? `https://faceittracker.net/players/${encodeURIComponent(f.nickname)}` : finder;
    faceitBox.replaceChildren(...[
      f.cover && /^https:\/\//.test(f.cover) ? el('div', { class: 'cover', style: `background-image:url("${encodeURI(f.cover)}")` }) : null,
      out(profile, { class: 'arrow', title: 'Open FACEIT profile', 'aria-label': 'Open FACEIT profile' }, el('img', { src: ARROW, alt: '', width: '16', height: '16' })),
      el('div', { class: 'title' }, title),
      el('div', { class: 'level' }, out(f.nickname ? `${profile}/stats/cs2` : profile, { title: `FACEIT level ${f.level || 'unknown'}` }, gauge(f.level))),
      pager,
      out(detailed, { class: 'more', title: `${f.source === 'faceit' ? 'From FACEIT' : 'From Leetify'}, ${age()}` }, 'Show detailed Faceit stats')].filter(Boolean));
  }

  function faceitError(e) {
    stellar.log.warn(`FACEIT Stats: ${e.message}`);
    if (e.status === 401 || e.status === 403) return showKeyForm(`${e.message} Check it and save it again.`);
    delete faceitBox.dataset.source;
    faceitBox.replaceChildren(
      el('div', { class: 'msg' }, gauge(0),
        el('div', {},
          el('strong', {}, 'Couldn\'t load FACEIT stats'),
          el('small', {}, e instanceof ApiError ? e.message : 'The stats service didn\'t answer.'))),
      el('button', { type: 'button', class: 'more', onclick: () => load(true) }, 'Try again'));
  }

  // ── API key (optional) ──────────────────────────────────────────────────
  async function showKeyForm(message) {
    const had = await stellar.storage.get('apiKey');
    const input = el('input', { type: 'password', placeholder: 'xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx', 'aria-label': 'FACEIT API key', autocomplete: 'off', spellcheck: 'false' });
    const status = el('p', { class: message ? 'err' : null, role: 'status' }, message || '');
    const form = el('form', {},
      el('p', {}, 'Optional: Stellar already includes a FACEIT key. Use your own if that one stops working or is busy: sign in at ',
        out('https://developers.faceit.com/', { class: 'help' }, 'developers.faceit.com'), ', create an app and copy its Server-side API key.'),
      el('div', { class: 'row' }, input, el('button', { type: 'submit', class: 'btn' }, 'Save')),
      status,
      el('div', { class: 'row' },
        had ? el('button', { type: 'button', class: 'btn quiet', onclick: async () => { await stellar.storage.remove('apiKey'); await stellar.storage.remove('cache'); load(true); } }, 'Remove key') : null,
        el('button', { type: 'button', class: 'btn quiet', onclick: () => load() }, 'Cancel')));
    form.addEventListener('submit', async (e) => {
      e.preventDefault();
      const key = input.value.trim();
      if (!KEY_SHAPE.test(key)) {
        status.className = 'err';
        status.textContent = 'That doesn\'t look like a FACEIT key (it has the form xxxxxxxx-xxxx-…).';
        return;
      }
      await stellar.storage.set('apiKey', key);
      await stellar.storage.remove('cache');
      load(true);
    });
    faceitBox.replaceChildren(form);
    input.focus();
  }

  // ── Load ────────────────────────────────────────────────────────────────
  function skeleton() {
    steamBox.replaceChildren(...['62%', '74%', '58%', '50%', '80%'].map((w) => el('span', { class: 'sk', style: `--w:${w}` })));
    faceitBox.replaceChildren(el('span', { class: 'sk', style: '--w:50%;margin:14px auto 0' }), el('span', { class: 'sk ring' }),
      el('span', { class: 'sk', style: '--w:80%;margin:12px auto 14px' }));
  }

  async function remember(entry) {
    const cache = (await stellar.storage.get('cache')) || {};
    cache[steamId] = entry;
    const keep = Object.entries(cache).sort((a, b) => b[1].at - a[1].at).slice(0, CACHE_ENTRIES);
    await stellar.storage.set('cache', Object.fromEntries(keep));
  }

  async function load(fresh = false) {
    const cache = (await stellar.storage.get('cache')) || {};
    const hit = cache[steamId];
    if (!fresh && hit && hit.steam && hit.faceit && Date.now() - hit.at < CACHE_MINUTES * 60_000) {
      renderSteam(hit.steam);
      return renderFaceit(hit.faceit, hit.at);
    }
    skeleton();
    const at = Date.now();
    // The two halves load side by side; each shows as soon as it's ready.
    const steam = fetchSteam().catch((e) => {
      stellar.log.info(`FACEIT Stats: Steam profile: ${e.message}`);
      return {};
    }).then((info) => {
      const full = fromPage(info);
      renderSteam(full);
      return full;
    });
    const faceit = fetchFaceit().then((f) => { renderFaceit(f, at); return f; }, (e) => { faceitError(e); return null; });
    const [s, f] = await Promise.all([steam, faceit]);
    if (f) await remember({ at, steam: s, faceit: f });
  }

  load();
}
