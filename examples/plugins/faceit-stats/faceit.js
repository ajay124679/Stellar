// FACEIT Stats: a Stellar example plugin.
//
// On a Steam Community profile, a card with what you want to know about a
// CS2 player before a match: how old the account is, whether it has VAC,
// trade or limited-account restrictions, when they started CS2, their hours,
// and their FACEIT level, Elo and stats. No API key needed.
//
// Where the numbers come from, all through `stellar.net.get` (made by
// Stellar, never with your Steam cookies):
//
// * Steam's public profile XML: the same profile, games list and CS2
//   achievements anyone signed out can see. "CS2 since" is the player's
//   first CS2 achievement. Private profiles show "Private".
// * FACEIT level and Elo, without a key: Leetify's public API, for the many
//   players who use Leetify. With your own free FACEIT key (optional, under
//   ⚙) they come from FACEIT itself for every player, with lifetime stats.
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
      .gear { all: unset; position: absolute; top: 6px; right: 8px; cursor: pointer; color: #6b7680; font-size: 14px;
        width: 22px; height: 22px; display: grid; place-items: center; border-radius: 50%; }
      .gear:hover, .gear:focus-visible { color: #fff; background: rgb(255 255 255 / 0.1); }

      /* FACEIT */
      .faceit { position: relative; border-top: 2px solid #222; isolation: isolate; min-height: 120px; }
      .cover { position: absolute; inset: 0 0 auto; height: 150px; z-index: -1; opacity: 0.4;
        background: center / cover no-repeat; box-shadow: inset 0 0 30px 10px #000; }
      .cover::after { content: ""; position: absolute; inset: 0; background: linear-gradient(transparent 40%, rgb(0 0 0 / 0.6)); }
      .arrow { position: absolute; top: 6px; right: 7px; width: 20px; height: 20px; display: grid; place-items: center;
        color: var(--orange); border-radius: 3px; }
      .arrow:hover, .arrow:focus-visible { background: rgb(255 85 0 / 0.18); }
      .arrow svg { width: 14px; height: 14px; }
      .title { display: flex; justify-content: center; align-items: center; gap: 7px; padding: 8px 30px 0; font-size: 17px;
        min-width: 0; }
      .title a, .title span.name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; display: flex; align-items: center; gap: 7px; }
      .title a:hover .name, .title a:focus-visible .name { text-decoration: underline; }
      .flag { flex: none; width: 24px; height: 18px; border-radius: 2px; object-fit: cover; box-shadow: 0 0 0 1px rgb(0 0 0 / 0.4); }
      .cc { flex: none; font: 700 10px/16px Arial, sans-serif; padding: 0 4px; border-radius: 2px; color: #ddd;
        background: rgb(255 255 255 / 0.12); letter-spacing: 0.05em; }
      .level { display: flex; justify-content: center; margin-top: 9px; }
      .level svg { width: 46px; height: 46px; overflow: visible; filter: drop-shadow(0 2px 6px rgb(0 0 0 / 0.6)); }
      .pager { all: unset; display: block; width: 100%; cursor: pointer; padding: 7px 4px 6px; border-radius: 6px; }
      .pager:hover { background: rgb(255 255 255 / 0.04); }
      .stats { display: flex; justify-content: space-evenly; gap: 6px; font-size: 14.5px; white-space: nowrap; font-variant-numeric: tabular-nums; }
      .stats strong { color: #fff; }
      .dots { display: flex; justify-content: center; gap: 4px; margin-top: 5px; }
      .dots i { width: 4px; height: 4px; border-radius: 50%; background: rgb(255 255 255 / 0.25); }
      .dots i.on { background: var(--orange); }
      .msg { text-align: center; padding: 18px 14px 10px; color: var(--text); }
      .msg strong { display: block; margin-bottom: 4px; }
      .msg small { color: var(--dim); font-size: 12px; }
      .via { text-align: center; font-size: 11px; color: var(--dim); padding-bottom: 4px; }
      .more { display: block; text-align: center; font-size: 14px; line-height: 28px; height: 30px; margin-top: 4px; color: #fff;
        background: rgb(241 99 0 / 0.05); border-top: 2px dashed rgb(255 103 0 / 0.5); }
      .more:hover, .more:focus-visible { background: rgb(241 99 0 / 0.16); outline-offset: -2px; }
      button.more { all: unset; display: block; width: 100%; text-align: center; font-size: 14px; line-height: 28px; height: 30px;
        margin-top: 4px; color: #fff; cursor: pointer; background: rgb(241 99 0 / 0.05); border-top: 2px dashed rgb(255 103 0 / 0.5); }

      /* Loading */
      .sk { display: block; height: 12px; margin: 9px 0 0 13px; border-radius: 3px; width: var(--w, 70%);
        background: linear-gradient(90deg, rgb(255 255 255 / 0.06), rgb(255 255 255 / 0.14), rgb(255 255 255 / 0.06)) 0 0 / 200% 100%;
        animation: sk 1.2s linear infinite; }
      .sk.ring { width: 46px; height: 46px; border-radius: 50%; margin: 10px auto 0; }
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
        [['H/S', pct(life['Average Headshots %'])], ['ADR', num(life.ADR, 1)], ['WIN', pct(life['Win Rate %'])]],
      ],
    };
  }

  // Without a key: Leetify's public API, which carries the FACEIT level and
  // Elo of players who use Leetify.
  async function fromLeetify() {
    const res = await get(LEETIFY_API + steamId, { Accept: 'application/json' });
    if (res.status === 404) return { source: 'leetify', found: false };
    if (res.status === 429) throw new ApiError(429, 'Leetify is rate-limiting requests. Try again in a minute.');
    if (res.status !== 200) throw new ApiError(res.status, `Leetify answered ${res.status}.`);
    const d = JSON.parse(res.body);
    const ranks = d.ranks || {};
    if (!ranks.faceit && !ranks.faceit_elo) return { source: 'leetify', found: false, leetify: true };
    const rating = d.rating || {};
    const win = Number(d.winrate);
    return {
      source: 'leetify',
      found: true,
      nickname: null,
      name: typeof d.name === 'string' ? d.name : null,
      level: Number(ranks.faceit) || 0,
      pages: [
        [['ELO', num(ranks.faceit_elo)], ['Premier', num(ranks.premier)], ['WIN', Number.isFinite(win) ? `${Math.round(win <= 1 ? win * 100 : win)}%` : null]],
        [['Matches', num(d.total_matches)], ['Aim', num(rating.aim, 0)], ['Util', num(rating.utility, 0)]],
      ],
    };
  }

  async function fetchFaceit() {
    const key = await stellar.storage.get('apiKey');
    return key ? fromFaceit(key) : fromLeetify();
  }

  // FACEIT's level gauge: a ring that fills with the level, in its colour.
  const LEVEL_COLOURS = { 1: '#eeeeee', 2: '#1ce400', 3: '#1ce400', 4: '#ffc800', 5: '#ffc800', 6: '#ffc800', 7: '#ffc800', 8: '#ff6309', 9: '#ff6309', 10: '#fe1f00' };
  function gauge(level) {
    const colour = LEVEL_COLOURS[level] || '#8f98a0';
    const r = 19;
    const c = 2 * Math.PI * r;
    // FACEIT's gauge is an open ring (a gap at the bottom), filled clockwise.
    const arc = c * 0.8;
    const fill = arc * Math.min(1, Math.max(0, level / 10));
    return svg(`<svg viewBox="0 0 48 48" role="img" aria-label="FACEIT level ${level || 'unknown'}">
      <circle cx="24" cy="24" r="23" fill="#1f1f22"/>
      <circle cx="24" cy="24" r="${r}" fill="none" stroke="rgb(255 255 255 / 0.12)" stroke-width="3.5" stroke-linecap="round"
        stroke-dasharray="${arc} ${c}" transform="rotate(126 24 24)"/>
      <circle cx="24" cy="24" r="${r}" fill="none" stroke="${colour}" stroke-width="3.5" stroke-linecap="round"
        stroke-dasharray="${fill} ${c}" transform="rotate(126 24 24)"/>
      <text x="24" y="25" text-anchor="middle" dominant-baseline="middle" fill="${colour}"
        font-family="Arial, sans-serif" font-weight="700" font-size="${level >= 10 ? 15 : 17}">${level || '?'}</text>
    </svg>`);
  }
  const ARROW = '<svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 12 12 4M6 4h6v6" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>';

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
    if (!f.found) {
      const keyed = f.source === 'faceit';
      return faceitBox.replaceChildren(
        el('div', { class: 'msg' },
          el('strong', {}, keyed ? 'No FACEIT account found.' : 'No public FACEIT level.'),
          el('small', {}, keyed ? 'No FACEIT CS2 account is linked to this Steam profile.' : 'This player isn\'t on Leetify. Add a free FACEIT key under ⚙ to look up every player.')),
        out(finder, { class: 'more' }, 'Find on FACEIT'));
    }

    const name = f.nickname || f.name || 'FACEIT player';
    const profile = f.url || (f.nickname ? `https://www.faceit.com/en/players/${encodeURIComponent(f.nickname)}` : finder);
    const nameKids = [flag(f.country), el('span', { class: 'name' }, name)];

    let page = 0;
    const statsRow = el('div', { class: 'stats' });
    const dots = el('div', { class: 'dots', 'aria-hidden': 'true' }, f.pages.map(() => el('i')));
    const showPage = () => {
      statsRow.replaceChildren(...f.pages[page].map(([label, value]) =>
        el('div', {}, `${label}: `, el('strong', {}, value == null ? '–' : String(value)))));
      [...dots.children].forEach((d, i) => d.classList.toggle('on', i === page));
      pager.setAttribute('aria-label', `${f.pages[page].map(([l, v]) => `${l} ${v ?? 'unknown'}`).join(', ')}. Show more stats`);
    };
    const pager = el('button', { type: 'button', class: 'pager', title: 'More stats', onclick: () => { page = (page + 1) % f.pages.length; showPage(); } }, statsRow, dots);
    showPage();

    const mins = Math.max(0, Math.round((Date.now() - at) / 60_000));
    const detailed = f.nickname ? `https://faceittracker.net/players/${encodeURIComponent(f.nickname)}` : finder;
    faceitBox.replaceChildren(...[
      f.cover && /^https:\/\//.test(f.cover) ? el('div', { class: 'cover', style: `background-image:url("${encodeURI(f.cover)}")` }) : null,
      out(profile, { class: 'arrow', title: 'Open FACEIT profile', 'aria-label': 'Open FACEIT profile' }, svg(ARROW)),
      el('div', { class: 'title' }, f.nickname ? out(profile, {}, ...nameKids) : el('span', { class: 'name' }, ...nameKids)),
      el('div', { class: 'level' }, out(f.nickname ? `${profile}/stats/cs2` : profile, { title: `FACEIT level ${f.level || 'unknown'}` }, gauge(f.level))),
      pager,
      el('div', { class: 'via' }, `${f.source === 'faceit' ? 'FACEIT' : 'via Leetify'} · ${mins < 1 ? 'just now' : `${mins} min ago`}`),
      out(detailed, { class: 'more' }, 'Show detailed Faceit stats')].filter(Boolean));
  }

  function faceitError(e) {
    stellar.log.warn(`FACEIT Stats: ${e.message}`);
    if (e.status === 401 || e.status === 403) return showKeyForm(`${e.message} Check it and save it again.`);
    faceitBox.replaceChildren(
      el('div', { class: 'msg' },
        el('strong', {}, 'Couldn\'t load FACEIT stats.'),
        el('small', {}, e instanceof ApiError ? e.message : 'The stats service didn\'t answer.')),
      el('button', { type: 'button', class: 'more', onclick: () => load(true) }, 'Try again'));
  }

  // ── API key (optional) ──────────────────────────────────────────────────
  async function showKeyForm(message) {
    const had = await stellar.storage.get('apiKey');
    const input = el('input', { type: 'password', placeholder: 'xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx', 'aria-label': 'FACEIT API key', autocomplete: 'off', spellcheck: 'false' });
    const status = el('p', { class: message ? 'err' : null, role: 'status' }, message || '');
    const form = el('form', {},
      el('p', {}, 'Optional. Without a key, FACEIT levels come from Leetify for players who use it. A free FACEIT key shows every player\'s level and lifetime stats: sign in at ',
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
