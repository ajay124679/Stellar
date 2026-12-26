// Achievement Progress: how close you are to 100%, and what's easiest next.
//
// Everything comes from files Steam keeps on this PC (`stellar.steam`), so
// it works offline and asks nobody. It only reads: nothing here can unlock
// an achievement.

const TROPHY = `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path d="M5 2.5h6v4a3 3 0 0 1-6 0zM5 3.5H2.8c0 2.2.9 3.4 2.5 3.6M11 3.5h2.2c0 2.2-.9 3.4-2.5 3.6M8 9.5v2.2M5.5 13.5h5"/></svg>`;

const pill = stellar.ui.pill({
  label: 'Achievements',
  order: 35,
  icon: TROPHY,
  css: `
    .card { width: 290px; }
    .total { display: flex; align-items: baseline; gap: 8px; }
    .total b { font-size: 24px; font-weight: 600; line-height: 1.2; font-variant-numeric: tabular-nums; }
    .meter { height: 4px; margin-top: 8px; border-radius: 2px; background: var(--fill); }
    .meter i { display: block; height: 100%; border-radius: 2px; background: var(--accent); }
    section { margin-top: 12px; padding-top: 10px; border-top: 1px solid var(--line); }
    ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 8px; }
    .row { display: grid; grid-template-columns: 1fr auto; gap: 0 12px; }
    .row p { grid-column: 1 / -1; font-size: 11px; overflow: hidden; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; }
    .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .side { color: var(--muted); white-space: nowrap; font-variant-numeric: tabular-nums; }
    button.row { all: unset; box-sizing: border-box; cursor: pointer; display: grid; grid-template-columns: 1fr auto; gap: 0 12px; width: 100%; border-radius: 4px; }
    button.row:hover .name { color: var(--accent); }
    button.row:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
    button.row .meter { grid-column: 1 / -1; margin-top: 4px; }
    .note { margin-top: 10px; font-size: 11px; }`,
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
// Rounded down, so 100% always means every one of them.
const percent = (done, total) => Math.floor((done / total) * 100);
const meter = (done, total) => {
  const fill = h('i');
  fill.style.width = `${(done / total) * 100}%`;
  return h('div', { class: 'meter' }, fill);
};
const day = (seconds) => {
  const d = new Date(seconds * 1000);
  const year = d.getFullYear() === new Date().getFullYear() ? undefined : 'numeric';
  return d.toLocaleDateString([], { day: 'numeric', month: 'short', year });
};
const rarity = (p) => `${p < 1 ? '<1' : Math.round(p)}% have it`;
// A secret one stays secret until it's yours.
const secret = (a) => a.hidden && !a.unlocked;
const row = (a, side) => h('li', { class: 'row' },
  h('span', { class: 'name' }, secret(a) ? 'Hidden achievement' : a.name || a.id),
  h('span', { class: 'side' }, side),
  ...(a.description && !secret(a) ? [h('p', {}, a.description)] : []));
const section = (title, rows) => (rows.length ? [h('section', {}, h('h2', {}, title), h('ul', {}, ...rows))] : []);

const gameCard = ({ unlocked, total, list }) => {
  const latest = list.filter((a) => a.unlocked && a.unlockedAt).sort((a, b) => b.unlockedAt - a.unlockedAt).slice(0, 2);
  const easiest = list.filter((a) => !a.unlocked && a.percent).sort((a, b) => b.percent - a.percent).slice(0, 3);
  return [
    h('div', { class: 'total' }, h('b', {}, `${percent(unlocked, total)}%`),
      h('p', {}, unlocked === total ? `All ${total} unlocked` : `${unlocked} of ${total} unlocked`)),
    meter(unlocked, total),
    ...section('Easiest left', easiest.map((a) => row(a, rarity(a.percent)))),
    ...section('Latest', latest.map((a) => row(a, day(a.unlockedAt)))),
  ];
};

const libraryCard = (started, finished, unlocked) => [
  h('h2', {}, 'Closest to 100%'),
  h('ul', {}, ...started.slice(0, 6).map((g) => h('li', {}, h('button', { type: 'button', class: 'row', onclick: () => stellar.steam.showGame(g.appId) },
    h('span', { class: 'name' }, g.name),
    h('span', { class: 'side' }, `${g.unlocked}/${g.total}`),
    meter(g.unlocked, g.total))))),
  h('p', { class: 'note' }, `${unlocked.toLocaleString()} unlocked in all${finished ? `, ${finished.toLocaleString()} ${finished === 1 ? 'game' : 'games'} at 100%` : ''}.`),
];

let page = null; // { appId } on a game's page, {} in the library
let shown = '';
const show = (key, main, sub, card) => {
  // Redrawn only when something changed, so nothing jumps under the pointer.
  if (key !== shown) {
    shown = key;
    pill.text(main, sub);
    pill.card.replaceChildren(...card());
  }
  pill.show();
};

/** Reads and draws the page's numbers. True when there was something to show. */
const refresh = async () => {
  const here = page;
  if (!here) return true;
  if (here.appId) {
    const a = await stellar.steam.achievements(here.appId);
    if (page !== here) return true;
    if (!a) return false;
    show(JSON.stringify(a), `${a.unlocked}/${a.total}`, a.unlocked === a.total ? 'complete' : `${percent(a.unlocked, a.total)}%`, () => gameCard(a));
    return true;
  }
  const [progress, known] = await Promise.all([stellar.steam.achievementProgress(), stellar.steam.games()]);
  if (page !== here) return true;
  const names = new Map(((known && known.games) || []).map((g) => [g.appId, g.name]));
  const games = (progress || []).filter((g) => names.has(g.appId) && g.unlocked > 0).map((g) => ({ ...g, name: names.get(g.appId) }));
  const started = games.filter((g) => g.unlocked < g.total).sort((a, b) => b.unlocked / b.total - a.unlocked / a.total || a.total - b.total);
  if (!started.length) { pill.hide(); return false; }
  const unlocked = games.reduce((n, g) => n + g.unlocked, 0);
  const best = percent(started[0].unlocked, started[0].total);
  show(JSON.stringify(games), best >= 75 ? 'Nearly done' : 'Achievements', best >= 75 ? `${best}%` : unlocked.toLocaleString(), () => libraryCard(started, games.length - started.length, unlocked));
  return true;
};
const look = () => refresh().catch((e) => { stellar.log.warn(`couldn't read achievements: ${e.message}`); return true; });

let waiting = 0;
const open = async (next) => {
  clearTimeout(waiting);
  page = next;
  shown = '';
  // Steam stores a game's achievements once its page has loaded them, which
  // the first time can be after this has looked.
  for (const wait of [4000, 15000]) {
    if (await look() || page !== next) return;
    await new Promise((done) => { waiting = setTimeout(done, wait); });
    if (page !== next) return;
  }
  await look();
};

stellar.onNavigate(() => { clearTimeout(waiting); page = null; });
stellar.onGamePageLoad(({ appId }) => open({ appId }));
stellar.onLibraryLoad(() => open({}));
pill.onOpen = look;
// Back from a game, perhaps with a new one.
addEventListener('focus', look);
stellar.addCleanup(() => { clearTimeout(waiting); page = null; removeEventListener('focus', look); });
