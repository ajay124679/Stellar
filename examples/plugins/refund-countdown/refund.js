// Refund Countdown: how long a game can still be refunded.
//
// Steam's usual rule: ask within 14 days of buying it and with under 2 hours
// played. For a game bought before it came out, the 14 days start at release.
// https://store.steampowered.com/steam_refunds/
//
// It only counts, from what Steam already knows (`stellar.steam`). Nothing
// here asks for a refund: the button opens Steam Support, and the rest is
// between you and Steam.

const DAY = 86400e3;
const WINDOW = 14 * DAY;
const PLAY = 120; // minutes
const ASK_SOON = 0.4, ASK_LATER = 5; // seconds, while Steam doesn't know yet
const pill = stellar.ui.pill({
  label: 'Refund',
  order: 45,
  icon: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M3 3.2v3h3M3.3 6.2a5.4 5.4 0 1 1-.6 3.3M8 5.4V8.3l1.9 1.2"/></svg>`,
  css: `
    .pill.soon svg { color: var(--caution); }
    .card { --caution: var(--stellar-caution, #efc58a); width: 270px; }
    .pill { --caution: var(--stellar-caution, #efc58a); }
    .limit + .limit { margin-top: 12px; }
    .limit div { display: flex; justify-content: space-between; gap: 12px; }
    .limit b { font-weight: 600; font-variant-numeric: tabular-nums; }
    .limit span { color: var(--muted); }
    .limit p { margin-top: 5px; font-size: 11px; font-variant-numeric: tabular-nums; }
    .meter { display: block; height: 4px; margin-top: 6px; border-radius: 2px; background: var(--fill); }
    .meter i { display: block; height: 100%; min-width: 4px; border-radius: 2px; background: var(--accent); }
    .soon .meter i { background: var(--caution); }
    ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
    button.row { all: unset; box-sizing: border-box; cursor: pointer; display: grid; grid-template-columns: 1fr auto; gap: 0 12px; width: 100%; border-radius: 4px; }
    button.row:hover .name { color: var(--accent); }
    button.row:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
    .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .side, .row small { color: var(--muted); font-size: inherit; font-variant-numeric: tabular-nums; white-space: nowrap; }
    .row small { grid-column: 1 / -1; font-size: 11px; font-weight: 400; }
    .row .low { color: var(--caution); }
    .note { margin-top: 12px; padding-top: 10px; border-top: 1px solid var(--line); font-size: 11px; }`,
});

const h = (name, props = {}, ...children) => {
  const el = document.createElement(name);
  for (const [k, v] of Object.entries(props)) {
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else el.setAttribute(k, String(v));
  }
  el.append(...children);
  return el;
};
const count = (n, one) => `${n} ${one}${n === 1 ? '' : 's'}`;
// Always rounded down: better a little early than a little late.
const span = (ms) => {
  if (ms >= 2 * DAY) return count(Math.floor(ms / DAY), 'day');
  if (ms >= 3600e3) return count(Math.floor(ms / 3600e3), 'hour');
  return `${Math.max(1, Math.floor(ms / 60e3))} min`;
};
const minutes = (n) => (n < 60 ? `${n} min` : `${Math.floor(n / 60)} h${n % 60 ? ` ${n % 60} m` : ''}`);
const when = (ms) => new Date(ms).toLocaleString([], { day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' });

/** What's left of both limits, or null when there's nothing to count. */
const left = (game, now = Date.now()) => {
  if (!game || game.free) return null;
  const bought = game.purchasedAt * 1000, out = game.releasedAt * 1000;
  // Not out: the 14 days haven't started.
  const waiting = game.unreleased || out > now;
  const ends = waiting ? Infinity : Math.max(bought, out) + WINDOW;
  const play = PLAY - game.playtimeMinutes;
  if (ends <= now || play <= 0) return null;
  const time = waiting ? WINDOW : Math.min(ends - now, WINDOW);
  return { waiting, late: !waiting && out > bought, ends, time, play, soonTime: time < 2 * DAY, soonPlay: play <= 30 };
};

const limit = (name, value, part, detail, soon) => {
  const fill = h('i');
  fill.style.width = `${part * 100}%`;
  return h('div', { class: soon ? 'limit soon' : 'limit' },
    h('div', {}, h('span', {}, name), h('b', {}, value)),
    h('span', { class: 'meter' }, fill), h('p', {}, detail));
};
const gameCard = (game, r) => [
  h('h2', {}, 'Refund window'),
  limit('Time', r.waiting ? '14 days from release' : `${span(r.time)} left`, r.time / WINDOW,
    r.waiting ? 'Starts when the game comes out' : `Until ${when(r.ends)}${r.late ? ', 14 days from release' : ''}`, r.soonTime),
  limit('Playtime', `${minutes(r.play)} left`, r.play / PLAY,
    (game.playtimeMinutes ? `${minutes(game.playtimeMinutes)} of 2 h played` : 'Not played yet') + (game.running ? '. This session may not be counted yet' : ''), r.soonPlay),
  h('p', { class: 'note' }, 'Steam decides each request. A key from another shop can’t be refunded by Steam.'),
  h('button', { type: 'button', class: 'btn link', onclick: () => stellar.steam.showSupport(game.appId) }, 'Open Steam Support'),
];
const libraryCard = (games) => [
  h('h2', {}, 'Still refundable'),
  h('ul', {}, ...games.slice(0, 7).map(({ game, r }) => h('li', {}, h('button', { type: 'button', class: 'row', onclick: () => stellar.steam.showGame(game.appId) },
    h('span', { class: 'name' }, game.name),
    h('span', { class: r.soonTime ? 'side low' : 'side' }, r.waiting ? 'Not out yet' : `${span(r.time)} left`),
    h('small', r.soonPlay ? { class: 'low' } : {}, `${minutes(r.play)} of play left`))))),
  h('p', { class: 'note' }, `${games.length > 7 ? `And ${games.length - 7} more. ` : ''}Steam decides each request. A key from another shop can’t be refunded by Steam.`),
];

let page = null; // { appId } on a game's page, {} in the library
let shown = '';
const show = (main, sub, soon, card) => {
  // Redrawn only when it says something else, and without taking the focus away.
  const key = JSON.stringify([main, sub, ...card.map((el) => el.textContent)]);
  if (key !== shown) {
    shown = key;
    const buttons = () => [...pill.card.querySelectorAll('button')];
    const at = buttons().indexOf(pill.card.getRootNode().activeElement);
    pill.text(main, sub);
    pill.button.classList.toggle('soon', soon);
    pill.card.replaceChildren(...card);
    if (at >= 0 && buttons()[at]) buttons()[at].focus();
  }
  pill.show();
};

/** Reads and draws. Answers how many seconds until it's worth asking again. */
const refresh = async () => {
  const here = page;
  if (!here) return 0;
  if (here.appId) {
    const game = await stellar.steam.purchase(here.appId);
    if (page !== here) return 0;
    const r = left(game);
    // Steam says whether a game is free once its page has loaded.
    if (r && game.free === null && misses < 3) return ASK_SOON;
    if (r) {
      show(r.waiting ? 'Refundable' : `${span(r.time)} to refund`, r.waiting ? 'not out yet' : `${minutes(r.play)} of play left`, r.soonTime || r.soonPlay, gameCard(game, r));
      return 60;
    }
    pill.hide();
    return game ? 0 : ASK_LATER; // too late stays too late; Steam may just not know yet
  }
  const bought = await stellar.steam.recentPurchases();
  if (page !== here) return 0;
  const games = (bought || []).map((game) => ({ game, r: left(game) })).filter((g) => g.r)
    .sort((a, b) => (a.r.ends > b.r.ends ? 1 : a.r.ends < b.r.ends ? -1 : a.r.play - b.r.play));
  if (games.length) {
    const { r } = games[0];
    show(`${games.length} refundable`, r.waiting ? 'not out yet' : `${games.length > 1 ? 'first ends in ' : ''}${span(r.time)}${games.length > 1 ? '' : ' left'}`, games.some((g) => g.r.soonTime || g.r.soonPlay), libraryCard(games));
  } else pill.hide();
  return bought ? 60 : ASK_LATER;
};

let next = 0, misses = 0;
const look = async () => {
  clearTimeout(next);
  let wait = 0;
  if (!document.hidden) {
    try { wait = await refresh(); } catch (e) { stellar.log.warn(`couldn't read the purchase date: ${e.message}`); }
    if (wait && wait < 60 && ++misses > 3) wait = 0;
  } else wait = 60;
  clearTimeout(next);
  if (page && wait) next = setTimeout(look, wait * 1000);
};
const open = (where) => { page = where; shown = ''; misses = 0; look(); };

stellar.onNavigate(() => { clearTimeout(next); page = null; });
stellar.onGamePageLoad(({ appId }) => open({ appId }));
stellar.onLibraryLoad(() => open({}));
pill.onOpen = look;
// Back from a game, with more of the 2 hours gone.
addEventListener('focus', look);
stellar.addCleanup(() => { clearTimeout(next); page = null; removeEventListener('focus', look); });
