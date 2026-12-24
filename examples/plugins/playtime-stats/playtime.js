// Playtime Stats: hours per day, week and month, and what was played most.
//
// Steam keeps one running total per game on this PC, not a history. This
// looks at those totals now and then and writes down how much each grew, so
// the history starts on the day the plugin is first turned on. It is kept in
// Stellar's storage, one per Steam account, and never sent anywhere.

const MINUTE = 60 * 1000;
const DAY = 24 * 60 * MINUTE;
const KEEP_DAYS = 1100; // about three years

// ═══ The history ═══
// totals: id → [minutes, when they last changed]; days: 'YYYY-MM-DD' → id → minutes

const pad = (n) => String(n).padStart(2, '0');
const keyOf = (d) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
const dateOf = (key) => { const [y, m, d] = key.split('-').map(Number); return new Date(y, m - 1, d); };
/** Midnight `n` days after `d`, right across clock changes. */
const addDays = (d, n) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);

/** Adds what each total grew by to the day it was played. True if anything changed. */
const record = (history, games, now) => {
  let changed = false;
  for (const g of games) {
    if (!g.playtimeMinutes) continue;
    const [before, since] = history.totals[g.appId] || [0, history.since];
    const grew = g.playtimeMinutes - before;
    if (grew <= 0) continue;
    history.totals[g.appId] = [g.playtimeMinutes, now];
    changed = true;
    // More than the clock allows is not play we saw: Steam has just brought
    // in an old total, say for a game that was reinstalled.
    if (grew > (now - since) / MINUTE + 15) continue;
    const at = g.lastPlayed ? Math.min(Math.max(g.lastPlayed * 1000, since), now) : now;
    let day = new Date(at);
    for (let left = grew; left > 0; day = addDays(day, -1)) {
      const part = Math.min(left, 24 * 60);
      const games = (history.days[keyOf(day)] ||= {});
      games[g.appId] = (games[g.appId] || 0) + part;
      left -= part;
    }
  }
  const oldest = keyOf(addDays(new Date(now), -KEEP_DAYS));
  for (const key of Object.keys(history.days)) if (key < oldest) { delete history.days[key]; changed = true; }
  return changed;
};

/** A history that starts now: today's totals, and no days yet. */
const begin = (games, now) => ({
  since: now,
  days: {},
  totals: Object.fromEntries(games.filter((g) => g.playtimeMinutes).map((g) => [g.appId, [g.playtimeMinutes, now]])),
});

const short = (d) => d.toLocaleDateString([], { day: 'numeric', month: 'short' });
const VIEWS = {
  days: {
    label: '7 days', heading: 'Past 7 days',
    spans: (today) => Array.from({ length: 7 }, (_, i) => {
      const from = addDays(today, i - 6);
      return { from, to: addDays(from, 1), tick: from.toLocaleDateString([], { weekday: 'narrow' }), name: from.toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'short' }) };
    }),
  },
  weeks: {
    label: '12 weeks', heading: 'Past 12 weeks',
    spans: (today) => Array.from({ length: 12 }, (_, i) => {
      const from = addDays(today, (i - 12) * 7 + 1);
      const to = addDays(from, 7);
      return { from, to, tick: i % 4 === 3 ? short(addDays(to, -1)) : '', name: `${short(from)} to ${short(addDays(to, -1))}` };
    }),
  },
  months: {
    label: '12 months', heading: 'Past 12 months',
    spans: (today) => Array.from({ length: 12 }, (_, i) => {
      const from = new Date(today.getFullYear(), today.getMonth() + i - 11, 1);
      return { from, to: new Date(from.getFullYear(), from.getMonth() + 1, 1), tick: from.toLocaleDateString([], { month: 'narrow' }), name: from.toLocaleDateString([], { month: 'long', year: 'numeric' }) };
    }),
  },
  all: { label: 'All time', heading: 'All time' },
};

/** Minutes per span, and per game over all of them. */
const tally = (history, spans) => {
  const sums = spans.map(() => 0);
  const games = new Map();
  for (const [key, played] of Object.entries(history.days)) {
    const day = dateOf(key);
    const i = spans.findIndex((s) => day >= s.from && day < s.to);
    if (i < 0) continue;
    for (const [id, minutes] of Object.entries(played)) {
      sums[i] += minutes;
      games.set(Number(id), (games.get(Number(id)) || 0) + minutes);
    }
  }
  return { sums, games };
};

// ═══ The pill and its card ═══

const pill = stellar.ui.pill({
  label: 'Playtime Stats',
  order: 30,
  icon: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" aria-hidden="true">
    <path d="M2.5 13.5h11M4.5 11V8M8 11V3M11.5 11V6"/></svg>`,
  css: `
    .card { width: 316px; }
    .views { display: flex; gap: 4px; margin-bottom: 12px; }
    .views .btn { flex: 1 1 auto; min-height: 24px; padding: 0 6px; border-radius: 999px; font-size: 11px; white-space: nowrap; }
    .total { display: flex; align-items: baseline; gap: 8px; }
    .total b { font-size: 24px; font-weight: 600; line-height: 1.2; }
    .chart { display: flex; align-items: flex-end; gap: 2px; height: 84px; margin-top: 12px; border-bottom: 1px solid var(--line); }
    .slot { position: relative; flex: 1; height: 100%; display: flex; align-items: flex-end; justify-content: center; border-radius: 4px 4px 0 0; }
    .slot:hover { background: var(--fill); }
    .bar { width: 100%; max-width: 24px; border-radius: 4px 4px 0 0; background: var(--accent); }
    .chart:hover .slot:not(:hover) .bar { opacity: 0.5; }
    .ticks { display: flex; gap: 2px; margin-top: 4px; font-size: 10px; color: var(--muted); }
    .ticks span { flex: 1; min-width: 0; display: flex; justify-content: center; white-space: nowrap; }
    .ticks.wide span { justify-content: flex-end; }
    .say { margin-top: 6px; min-height: 17px; font-variant-numeric: tabular-nums; }
    ol { list-style: none; margin: 10px 0 0; padding: 10px 0 0; border-top: 1px solid var(--line); display: grid; gap: 7px; }
    li button { all: unset; box-sizing: border-box; cursor: pointer; display: grid; grid-template-columns: 1fr auto; gap: 3px 12px; width: 100%; border-radius: 4px; }
    li button:hover .name { color: var(--accent); }
    .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .time { font-variant-numeric: tabular-nums; color: var(--muted); }
    .meter { grid-column: 1 / -1; height: 4px; border-radius: 2px; background: var(--fill); }
    .meter i { display: block; height: 100%; min-width: 3px; border-radius: 2px; background: var(--accent); }
    .note { margin-top: 10px; font-size: 11px; }
    .unseen { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }`,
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
const hours = (minutes) => {
  if (minutes < 60) return `${Math.round(minutes)} min`;
  const n = minutes / 60;
  return `${n < 100 ? n.toFixed(1) : Math.round(n).toLocaleString()} h`;
};

let games = [];
let history = null;
let view = 'days';
const nameOf = (id) => (games.find((g) => g.appId === id) || {}).name || `App ${id}`;

/** Steam's own two-week figure, leaving out ones it hasn't updated since. */
const twoWeeks = (now) => games.reduce((sum, g) => sum + (g.lastPlayed * 1000 > now - 14 * DAY ? g.recentMinutes : 0), 0);

const chart = (spans, sums) => {
  const most = Math.max(...sums, 1);
  const say = h('p', { class: 'say' });
  const best = sums.indexOf(Math.max(...sums));
  const rest = sums[best] ? `Most: ${hours(sums[best])}, ${spans[best].name}` : 'Nothing played yet.';
  say.textContent = rest;
  const slots = spans.map((s, i) => {
    const bar = h('div', { class: 'bar' });
    bar.style.height = sums[i] ? `max(3px, ${(sums[i] / most) * 100}%)` : '0';
    const slot = h('div', { class: 'slot' }, bar);
    slot.addEventListener('pointerenter', () => { say.textContent = `${s.name}: ${sums[i] ? hours(sums[i]) : 'nothing'}`; });
    return slot;
  });
  const plot = h('div', { class: 'chart', 'aria-hidden': 'true' }, ...slots);
  plot.addEventListener('pointerleave', () => { say.textContent = rest; });
  return [
    plot,
    h('div', { class: `ticks${view === 'weeks' ? ' wide' : ''}`, 'aria-hidden': 'true' }, ...spans.map((s) => h('span', {}, s.tick))),
    say,
    h('table', { class: 'unseen' }, h('caption', {}, 'Time played'),
      ...spans.map((s, i) => h('tr', {}, h('th', { scope: 'row' }, s.name), h('td', {}, hours(sums[i]))))),
  ];
};

const topGames = (played) => {
  const top = [...played].filter(([, m]) => m > 0).sort(([, a], [, b]) => b - a).slice(0, 5);
  if (!top.length) return [];
  return [h('ol', { 'aria-label': 'Most played' }, ...top.map(([id, minutes]) => {
    const fill = h('i');
    fill.style.width = `${(minutes / top[0][1]) * 100}%`;
    return h('li', {}, h('button', { type: 'button', title: nameOf(id), onclick: () => { stellar.steam.showGame(id); pill.close(); } },
      h('span', { class: 'name' }, nameOf(id)), h('span', { class: 'time' }, hours(minutes)), h('span', { class: 'meter' }, fill)));
  }))];
};

const render = () => {
  if (!history) return;
  const now = Date.now();
  const today = addDays(new Date(now), 0);
  const recent = twoWeeks(now);
  // Until a whole week has been counted, Steam's own figure says more.
  const young = now - history.since < 7 * DAY;
  const week = tally(history, VIEWS.days.spans(today)).sums.reduce((a, b) => a + b, 0);
  pill.text(hours(young ? recent : week), young ? 'past 2 weeks' : 'past 7 days');

  const at = pill.card.getRootNode().activeElement;
  const focused = at && at.getAttribute('data-view');
  const body = [];
  let total;
  if (view === 'all') {
    const played = games.map((g) => [g.appId, g.playtimeMinutes]);
    total = played.reduce((sum, [, m]) => sum + m, 0);
    body.push(...topGames(played), h('p', { class: 'note' }, `${played.filter(([, m]) => m > 0).length.toLocaleString()} games played, by Steam's own count.`));
  } else {
    const spans = VIEWS[view].spans(today);
    const { sums, games: played } = tally(history, spans);
    total = sums.reduce((a, b) => a + b, 0);
    body.push(...chart(spans, sums), ...topGames(played));
    if (history.since > spans[0].from.getTime()) {
      const since = new Date(history.since).toLocaleDateString([], { day: 'numeric', month: 'long', year: 'numeric' });
      body.push(h('p', { class: 'note' }, `Counting since ${since}.${young && recent ? ` Before that Steam only has totals: ${hours(recent)} in the past two weeks.` : ' Steam keeps no history from before that.'}`));
    }
  }
  pill.card.replaceChildren(
    h('div', { class: 'views' }, ...Object.entries(VIEWS).map(([id, v]) => h('button', {
      type: 'button', class: 'btn', 'data-view': id, 'aria-pressed': view === id, onclick: () => { view = id; render(); },
    }, v.label))),
    h('div', { class: 'total' }, h('b', {}, hours(total)), h('span', { class: 'sub' }, VIEWS[view].heading.toLowerCase())),
    ...body,
  );
  if (focused) pill.card.querySelector(`[data-view="${focused}"]`).focus({ preventScroll: true });
  pill.fit();
};

// ═══ Looking at Steam's totals ═══

let inLibrary = false;
let looking = null;
let lookedAt = 0;
const look = () => (looking ||= (async () => {
  try {
    const list = await stellar.steam.games();
    if (!list || !list.account) return; // nobody signed in on this PC yet
    const now = Date.now();
    const key = `history:${list.account}`;
    let h = await stellar.storage.get(key);
    let changed = false;
    if (!h || !h.totals || !h.days) { h = begin(list.games, now); changed = true; }
    else changed = record(h, list.games, now);
    if (changed) await stellar.storage.set(key, h);
    games = list.games;
    history = h;
    lookedAt = now;
  } catch (e) {
    stellar.log.error(`could not read playtime: ${e.message}`);
  } finally {
    looking = null;
  }
})());

const show = async () => {
  await look();
  if (!inLibrary || !history) return;
  render();
  pill.show();
};
pill.onOpen = () => { if (Date.now() - lookedAt > MINUTE) look().then(() => { if (inLibrary) render(); }); };

look();
const timer = setInterval(() => look().then(() => { if (inLibrary && !pill.card.matches(':hover')) render(); }), 10 * MINUTE);
stellar.onUnload(() => clearInterval(timer));
stellar.onNavigate(() => { inLibrary = false; });
stellar.onLibraryLoad(() => { inLibrary = true; show(); });
