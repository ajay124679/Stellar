// Library Tools: hide games, mark them with colour tags, and let a dice roll
// pick one. It changes what this window shows and nothing else: Steam's own
// collections, its hidden games and your account are never touched. What you
// hide or tag is kept in Stellar's storage, per Steam account.

// ═══ Part 1: finding games in Steam's library, and hiding or marking them ═══
//
// Nothing here relies on Steam's hashed class names. The game list is a
// react-virtualized list (its own class names are plain text) and covers sit
// in ARIA grids and lists. Games are known by the app number in their art,
// or by name when there is no art. If Steam changes any of that, games simply
// stay visible.

const TAG = 'data-stellar-tag';
const HIDDEN = 'data-stellar-hidden';
const FIRST = 'data-stellar-first';
const LIST = 'data-stellar-list';

const sheet = document.createElement('style');
sheet.setAttribute('data-stellar-library-tools', '');
sheet.textContent = `
  [${HIDDEN}="gone"] { display: none !important; }
  [${HIDDEN}="blank"] { visibility: hidden !important; }
  [${HIDDEN}="peek"] { opacity: 0.4 !important; }
  [${FIRST}] { grid-column-start: 1 !important; }
  [${LIST}] { clip-path: inset(0 0 var(--stellar-list-cut) 0) !important; }
  [${LIST}] .ReactVirtualized__Grid::-webkit-scrollbar-track { margin-bottom: var(--stellar-list-cut); }
  /* Covers use ::before: themes glow with ::after. */
  [${TAG}="row"]::after, [${TAG}="cover"]::before { content: '' !important; position: absolute !important; inset: auto !important; box-sizing: border-box !important;
    border-radius: 50% !important; background: var(--stellar-tag) !important; opacity: 1 !important; mix-blend-mode: normal !important;
    animation: none !important; transform: none !important; pointer-events: none !important; z-index: 3 !important; }
  [${TAG}="row"]::after { width: 8px !important; height: 8px !important; right: 8px !important; top: calc(50% - 4px) !important; }
  [${TAG}="cover"]::before { width: 14px !important; height: 14px !important; right: 8px !important; top: 8px !important;
    border: 2px solid rgb(0 0 0 / 0.55) !important; }
`;
(document.head || document.documentElement).appendChild(sheet);

// What to draw, set by part 2: `look(id, name)` → { hidden, color } or null.
const view = { look: () => null, peek: false, any: false };

const ART = /\/(?:assets|apps)\/(\d+)\/|\/customimages\/(\d+)\D/;
const idOf = (img) => {
  const m = img && ART.exec(img.getAttribute('src') || '');
  return m ? Number(m[1] || m[2]) : null;
};
const set = (el, name, value) => {
  if (value === null) { if (el.hasAttribute(name)) el.removeAttribute(name); }
  else if (el.getAttribute(name) !== value) el.setAttribute(name, value);
};
const style = (el, name, value) => {
  if (el.style.getPropertyValue(name) !== value) el.style.setProperty(name, value); // '' removes it
};
const tag = (el, kind, color) => {
  set(el, TAG, color ? kind : null);
  style(el, '--stellar-tag', color || '');
};
const clean = (el) => { set(el, HIDDEN, null); set(el, FIRST, null); tag(el); };

// ── The game list ────────────────────────────────────────────────────────
// Rows are absolutely positioned, and only those near the view exist. Taking
// one out means moving the rest up by its height, and drawing the list that
// much taller (the extra cut off) so the rows moved into view are there and
// the scroll range ends where the visible rows do.
const lists = new Map(); // inner container → { tall, gone: Map(top → height), box }

/** A row's game: `{ id, name }`, or null for headers and anything else. */
const gameInRow = (row) => {
  const height = parseFloat(row.style.height);
  if (row.style.position !== 'absolute' || !(height > 0 && height <= 48)) return null;
  const img = row.querySelector('img');
  const id = idOf(img);
  // "Name", "Name - 45%", "Name [beta]": the first text in the row.
  const words = document.createTreeWalker(row, NodeFilter.SHOW_TEXT);
  const name = words.nextNode() ? words.currentNode.data.trim() : '';
  return id || name ? { id, name, art: !!img } : null;
};

const release = (inner, state) => {
  for (const row of inner.children) { style(row, 'translate', ''); clean(row); }
  if (state.box) {
    set(state.box, LIST, null);
    state.box.style.removeProperty('margin-bottom');
    state.box.style.removeProperty('--stellar-list-cut');
  }
  lists.delete(inner);
};

const drawList = (inner) => {
  let state = lists.get(inner);
  const games = [...inner.children].map(gameInRow);
  // With icons on, a row without one is a collection's heading, whose name
  // may well be a game's.
  const icons = games.some((g) => g && g.id);
  const rows = [...inner.children].map((el, i) => {
    const game = games[i] && (!icons || games[i].art) ? games[i] : null;
    return { el, game, top: parseFloat(el.style.top), height: parseFloat(el.style.height), mark: game && view.look(game.id, game.name) };
  });
  if (!state) {
    if (!rows.some((r) => r.mark)) return;
    // scroller → the zero-size box that measures → the box it measures.
    const measure = inner.parentElement && inner.parentElement.parentElement;
    state = { tall: null, gone: new Map(), box: measure && measure.parentElement };
    lists.set(inner, state);
  }
  // Filtered, regrouped or collapsed: what was gone may be elsewhere now.
  const stale = state.tall !== inner.style.height
    || rows.some((r) => state.gone.has(r.top) && !(r.mark && r.mark.hidden && !view.peek));
  if (stale) { state.gone.clear(); state.tall = inner.style.height; }
  for (const r of rows) {
    const hide = !!(r.mark && r.mark.hidden);
    set(r.el, HIDDEN, hide ? (view.peek ? 'peek' : 'gone') : null);
    tag(r.el, 'row', r.mark && r.mark.color);
    if (hide && !view.peek) state.gone.set(r.top, r.height);
  }
  let cut = 0;
  for (const h of state.gone.values()) cut += h;
  for (const r of rows) {
    let up = 0;
    if (cut) for (const [top, h] of state.gone) if (top < r.top) up += h;
    style(r.el, 'translate', up ? `0px ${-up}px` : '');
  }
  if (state.box) {
    if (cut) {
      set(state.box, LIST, '');
      style(state.box, 'margin-bottom', `${-cut}px`);
      style(state.box, '--stellar-list-cut', `${cut}px`);
    } else if (state.box.hasAttribute(LIST)) {
      set(state.box, LIST, null);
      state.box.style.removeProperty('margin-bottom');
      state.box.style.removeProperty('--stellar-list-cut');
    }
  }
  if (!cut && !rows.some((r) => r.mark)) release(inner, state);
};

// ── Covers ───────────────────────────────────────────────────────────────
const marked = new Set();
const shelves = new Map(); // a shelf's track → Map(left → width) of what's gone from it

const releaseShelf = (track) => {
  for (const el of track.children) style(el, 'translate', '');
  shelves.delete(track);
};
/** Shelves place covers side by side by hand; the ones after a gap move up. */
const closeRanks = (track, hiddenNow) => {
  const gone = shelves.get(track) || new Map();
  const items = [...track.children].map((el) => ({ el, left: parseFloat(el.style.left), width: parseFloat(el.style.width) || el.offsetWidth }));
  if (items.some((i) => gone.has(i.left) && !hiddenNow.has(i.el))) gone.clear();
  for (const i of items) if (hiddenNow.has(i.el)) gone.set(i.left, i.width);
  if (!gone.size) { releaseShelf(track); return; }
  shelves.set(track, gone);
  for (const i of items) {
    // Up to the next cover, so the space between them goes too.
    let by = 0;
    for (const [left, width] of gone) {
      if (left >= i.left) continue;
      const next = items.find((n) => n.left > left);
      by += next && next.left - left < width * 1.5 ? next.left - left : width;
    }
    style(i.el, 'translate', by ? `${-by}px` : '');
  }
};

/** The cover's game, from its art or, without art, its spoken label. */
const gameOnCover = (cover) => {
  for (const img of cover.querySelectorAll('img')) {
    const id = idOf(img);
    if (id) return { id, name: '' };
  }
  const label = (cover.getAttribute('aria-labelledby') || '').split(' ')[0];
  const el = label && document.getElementById(label);
  return el ? { id: null, name: el.textContent.trim() } : null;
};

/** The box a cover takes up: the first real one inside its cell. */
const cellOf = (cover) => {
  const cell = cover.closest('[role="gridcell"], [role="listitem"]');
  if (!cell) return null;
  if (cell.style.display !== 'contents') return { cell, box: cell };
  let box = cover;
  while (box.parentElement !== cell) box = box.parentElement;
  return { cell, box };
};

// A cover is a link, or a button where a click picks the game.
const COVERS = ['[role="gridcell"]', '[role="listitem"]'].flatMap((at) => ['[role="link"]', '[role="button"][aria-labelledby]'].map((c) => `${at} ${c}`)).join();

const drawCovers = () => {
  const now = new Set();
  const gridRows = new Set();
  const tracks = new Map([...shelves.keys()].map((t) => [t, new Set()]));
  const covers = view.any || marked.size || shelves.size
    ? document.querySelectorAll(COVERS) : [];
  for (const cover of covers) {
    const game = gameOnCover(cover);
    const mark = game && view.look(game.id, game.name);
    tag(cover, 'cover', mark && mark.color);
    if (mark && mark.color) now.add(cover);
    const at = cellOf(cover);
    if (!at) continue;
    const row = at.cell.getAttribute('role') === 'gridcell' ? at.cell.closest('[role="row"]') : null;
    let how = null;
    if (mark && mark.hidden) {
      const placed = !row && at.box.style.position === 'absolute' && at.box.style.left;
      how = view.peek ? 'peek' : placed ? 'blank' : 'gone';
      if (how === 'blank') {
        const track = at.box.parentElement;
        if (!tracks.has(track)) tracks.set(track, new Set());
        tracks.get(track).add(at.box);
      }
      now.add(at.box);
      if (row) gridRows.add(row);
    }
    set(at.box, HIDDEN, how);
  }
  for (const [track, gone] of tracks) if (track.isConnected) closeRanks(track, gone); else shelves.delete(track);
  // In the grid, games close ranks within their own row only. Steam draws
  // rows as they scroll into view, so letting games flow into the next row
  // would shuffle everything on every scroll.
  for (const row of gridRows) {
    const boxes = [...row.children].map((c) => (c.style.display === 'contents' ? c.firstElementChild : c)).filter(Boolean);
    const left = boxes.filter((b) => b.getAttribute(HIDDEN) !== 'gone');
    // Nothing left: one stays, unseen, to hold the row open.
    if (!left.length && boxes.length) { set(boxes[0], HIDDEN, 'blank'); left.push(boxes[0]); }
  }
  if (gridRows.size || marked.size) for (const row of document.querySelectorAll('[role="grid"] > [role="row"]')) {
    const boxes = [...row.children].map((c) => (c.style.display === 'contents' ? c.firstElementChild : c)).filter(Boolean);
    const first = boxes.find((b) => b.getAttribute(HIDDEN) !== 'gone');
    const grid = row.parentElement;
    const on = [...gridRows].some((r) => r.parentElement === grid);
    for (const b of boxes) { set(b, FIRST, on && b === first ? '' : null); if (on && b === first) now.add(b); }
  }
  for (const el of marked) if (!now.has(el)) clean(el);
  marked.clear();
  for (const el of now) marked.add(el);
};

// ── Keeping up with Steam ────────────────────────────────────────────────
let frame = 0;
const draw = () => {
  frame = 0;
  for (const [inner, state] of [...lists]) if (!inner.isConnected || !view.any) release(inner, state);
  if (view.any) for (const inner of document.querySelectorAll('.ReactVirtualized__Grid__innerScrollContainer')) drawList(inner);
  drawCovers();
};
const drawSoon = () => { if (!frame) frame = requestAnimationFrame(draw); };
// `style` is watched on the lists only: Steam reuses rows as they scroll.
const watch = new MutationObserver((records) => {
  if (!view.any && !marked.size && !lists.size) return;
  if (records.some((r) => !(r.target instanceof Element && r.target.closest('[data-stellar-plugin]')))) drawSoon();
});
watch.observe(document.documentElement, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ['src'] });

stellar.onUnload(() => {
  watch.disconnect();
  cancelAnimationFrame(frame);
  for (const [inner, state] of [...lists]) release(inner, state);
  for (const el of marked) clean(el);
  for (const track of [...shelves.keys()]) releaseShelf(track);
  sheet.remove();
});

// ═══ Part 2: what's hidden and tagged, and the two cards ═══

const COLORS = {
  blue: ['#338ced', 'Up next'],
  yellow: ['#d28e05', 'Playing'],
  green: ['#0aac23', 'Finished'],
  violet: ['#9887ef', 'With friends'],
  orange: ['#e76624', 'Come back to'],
  red: ['#eb6263', 'Dropped'],
};

let known = new Map(); // appId → what Steam's files say about it
let storeKey = null; // set once we know whose library this is
let state = { games: {}, labels: {} }; // games: id → { name, hidden, tag }
let names = new Map(); // name → id, for games shown without art

const labelOf = (color) => state.labels[color] || COLORS[color][1];
const markOf = (id) => state.games[id] || {};

const refresh = () => {
  names = new Map(Object.entries(state.games).map(([id, g]) => [g.name, id]));
  view.any = names.size > 0;
  drawSoon();
};
view.look = (id, name) => {
  const g = state.games[id ?? names.get(name)];
  return g ? { hidden: !!g.hidden, color: g.tag && COLORS[g.tag] ? COLORS[g.tag][0] : null } : null;
};

const save = async () => {
  refresh();
  if (!storeKey) return;
  try { await stellar.storage.set(storeKey, state); }
  catch (e) { stellar.log.error(`could not save: ${e.message}`); }
};
const change = (id, what) => {
  const g = { ...markOf(id), ...what, name: nameOf(id) };
  if (g.hidden || g.tag) state.games[id] = g; else delete state.games[id];
  render();
  return save();
};

/** A game's name: from Steam's files, what we saved, or its row in the list. */
const nameOf = (id) => {
  if (known.has(id)) return known.get(id).name;
  if (markOf(id).name) return markOf(id).name;
  for (const row of document.querySelectorAll('.ReactVirtualized__Grid__innerScrollContainer > *')) {
    const g = gameInRow(row);
    if (g && g.id === id && g.name) return g.name;
  }
  return `App ${id}`;
};

const TAG_ICON = '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" aria-hidden="true"><path d="M2 2.75h5.2L14 9.5 9.5 14 2 7.2z"/><circle cx="5.2" cy="5.8" r=".9" fill="currentColor" stroke="none"/></svg>';
const DICE_ICON = '<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><rect x="2" y="2" width="12" height="12" rx="3"/><g fill="currentColor" stroke="none"><circle cx="5.4" cy="5.4" r="1.1"/><circle cx="10.6" cy="5.4" r="1.1"/><circle cx="8" cy="8" r="1.1"/><circle cx="5.4" cy="10.6" r="1.1"/><circle cx="10.6" cy="10.6" r="1.1"/></g></svg>';
const pill = stellar.ui.pill({
  label: 'Library Tools',
  order: 40,
  icon: TAG_ICON,
  css: `
    .card { width: 288px; }
    .pill svg { color: var(--mark, var(--accent)); }
    .tags { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; margin-bottom: 10px; }
    .tags .btn { justify-content: flex-start; min-width: 0; padding: 0 9px; }
    .tags span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .dot { width: 9px; height: 9px; flex: none; border-radius: 50%; background: var(--dot); }
    input { all: unset; box-sizing: border-box; width: 100%; height: 28px; padding: 0 9px; border-radius: 8px;
      background: var(--fill); border: 1px solid var(--line); box-shadow: inset 3px 0 0 var(--dot); padding-left: 11px; }
    input:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
    .row { display: flex; gap: 6px; }
    .row .btn { flex: 1; }
    .note { margin-top: 10px; font-size: 11px; }
    .pick { display: grid; grid-template-columns: 84px 1fr; gap: 12px; margin-bottom: 12px; }
    .cover { position: relative; width: 84px; height: 126px; border-radius: 8px; overflow: hidden; background: var(--fill); border: 1px solid var(--line);
      display: grid; place-items: center; color: var(--muted); }
    .cover svg { width: 28px; height: 28px; }
    .cover img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
    .about { display: flex; flex-direction: column; min-width: 0; }
    .about h2 { margin: 2px 0 4px; font-size: 14px; line-height: 1.3; display: -webkit-box; -webkit-line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; }
    .about .row { margin-top: auto; }
    .about .btn { padding: 0 8px; }
    .filters { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; }
    .filters .btn { min-height: 24px; padding: 0 9px; border-radius: 999px; font-size: 11px; }
    .filters .swatch { width: 24px; padding: 0; }
    section { margin-top: 12px; padding-top: 12px; border-top: 1px solid var(--line); }
    section header { display: flex; align-items: center; justify-content: space-between; margin-bottom: 8px; }
    section h2 { margin: 0; }
    section .btn { min-height: 24px; padding: 0 9px; font-size: 11px; }
    ul { list-style: none; margin: 0; padding: 0; max-height: 168px; overflow: auto; scrollbar-width: thin; scrollbar-color: var(--line) transparent; }
    li { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 3px 4px 3px 0; }
    li span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }`,
});

const h = (name, props = {}, ...children) => {
  const el = document.createElement(name);
  for (const [k, v] of Object.entries(props)) {
    if (k === 'html') el.innerHTML = v;
    else if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'dot') el.style.setProperty('--dot', v);
    else if (k.startsWith('aria-')) el.setAttribute(k, String(v));
    else if (v !== false && v !== undefined) el.setAttribute(k, v === true ? '' : String(v));
  }
  el.append(...children);
  return el;
};
const btn = (label, onclick, props = {}) => h('button', { type: 'button', class: 'btn', onclick, ...props }, label);

let page = null; // { appId } on a game's page, {} in the library, null before that
let renaming = false;

// ── A game's page: its tag, and hiding it ────────────────────────────────
const gameCard = (id) => {
  const mark = markOf(id);
  const tags = Object.entries(COLORS).map(([color, [hex]]) => (renaming
    ? h('input', {
      value: labelOf(color), maxlength: 24, 'aria-label': `Name for the ${color} tag`, dot: hex,
      onchange: (e) => {
        const text = e.target.value.trim();
        if (text) state.labels[color] = text; else delete state.labels[color];
        e.target.value = labelOf(color);
        save();
      },
      onkeydown: (e) => { if (e.key === 'Enter') { e.target.blur(); renaming = false; render(); } },
    })
    : h('button', {
      type: 'button', class: 'btn', 'aria-pressed': mark.tag === color,
      onclick: () => change(id, { tag: mark.tag === color ? null : color }),
    }, h('i', { class: 'dot', dot: hex }), h('span', {}, labelOf(color)))));
  return [
    h('h2', {}, nameOf(id)),
    h('div', { class: 'tags' }, ...tags),
    h('div', { class: 'row' },
      btn(mark.hidden ? 'Show in library' : 'Hide from library', () => change(id, { hidden: !mark.hidden })),
      btn(renaming ? 'Done' : 'Rename tags', () => { renaming = !renaming; render(); })),
    h('p', { class: 'note' }, 'Only what this PC shows. Steam\'s own collections and hidden games stay as they are.'),
  ];
};

// ── The library: the dice, and what's hidden ─────────────────────────────
const want = { installed: true, unplayed: false, tag: null };
let picked = null;
let rolling = 0;

const pool = () => [...known.values()].filter((g) => !markOf(g.appId).hidden
  && (!want.installed || g.installed)
  && (!want.unplayed || g.playtimeMinutes === 0)
  && (!want.tag || markOf(g.appId).tag === want.tag));

const played = (g) => {
  if (!g.playtimeMinutes) return 'Never played';
  const hours = g.playtimeMinutes / 60;
  const time = hours < 1 ? `${g.playtimeMinutes} min` : `${hours < 10 ? hours.toFixed(1) : Math.round(hours).toLocaleString()} h`;
  return g.lastPlayed ? `${time} played, last in ${new Date(g.lastPlayed * 1000).toLocaleDateString([], { month: 'long', year: 'numeric' })}` : `${time} played`;
};

const cover = (g) => {
  const box = h('div', { class: 'cover', html: DICE_ICON });
  if (g && g.cover) {
    const img = h('img', { src: `/assets/${g.cover}`, alt: '' });
    img.addEventListener('error', () => img.remove());
    box.append(img);
  }
  return box;
};

const roll = () => {
  const from = pool();
  if (!from.length) return;
  const others = from.length > 1 ? from.filter((g) => g !== picked) : from;
  const land = others[Math.floor(Math.random() * others.length)];
  clearInterval(rolling);
  let turns = matchMedia('(prefers-reduced-motion: reduce)').matches || from.length < 3 ? 0 : 7;
  const turn = () => {
    picked = turns ? from[Math.floor(Math.random() * from.length)] : land;
    if (!turns) { clearInterval(rolling); rolling = 0; }
    turns -= 1;
    render();
  };
  rolling = setInterval(turn, 70);
  turn();
};
stellar.onUnload(() => clearInterval(rolling));

const libraryCard = () => {
  const count = pool().length;
  const toggle = (key) => () => { want[key] = !want[key]; render(); };
  const used = Object.keys(COLORS).filter((c) => Object.values(state.games).some((g) => g.tag === c));
  if (want.tag && !used.includes(want.tag)) want.tag = null;
  const hidden = Object.entries(state.games).filter(([, g]) => g.hidden).sort(([, a], [, b]) => a.name.localeCompare(b.name));
  return [
    h('div', { class: 'pick' }, cover(picked), h('div', { class: 'about' },
      h('h2', {}, picked ? picked.name : 'What shall we play?'),
      h('p', {}, picked ? played(picked) : count ? `Roll for one of ${count} ${count === 1 ? 'game' : 'games'}.` : 'No game fits these filters.'),
      h('div', { class: 'row' },
        btn(picked ? 'Again' : 'Roll', roll, { class: picked ? 'btn' : 'btn primary', 'data-do': 'roll', disabled: !count }),
        ...(picked && !rolling ? [btn('Open', () => { stellar.steam.showGame(picked.appId); pill.close(); }, { class: 'btn primary', 'data-do': 'open' })] : [])))),
    h('div', { class: 'filters' },
      btn('Installed', toggle('installed'), { 'aria-pressed': want.installed, 'data-do': 'installed' }),
      btn('Never played', toggle('unplayed'), { 'aria-pressed': want.unplayed, 'data-do': 'unplayed' }),
      ...used.map((c) => h('button', {
        type: 'button', class: 'btn swatch', 'aria-pressed': want.tag === c, 'aria-label': `Only ${labelOf(c)}`, title: labelOf(c), 'data-do': `tag-${c}`,
        onclick: () => { want.tag = want.tag === c ? null : c; render(); },
      }, h('i', { class: 'dot', dot: COLORS[c][0] })))),
    h('section', {},
      h('header', {}, h('h2', {}, hidden.length ? `Hidden games (${hidden.length})` : 'Hidden games'),
        ...(hidden.length ? [btn(view.peek ? 'Hide again' : 'Peek', () => { view.peek = !view.peek; drawSoon(); render(); }, { 'aria-pressed': view.peek, 'data-do': 'peek' })] : [])),
      hidden.length
        ? h('ul', {}, ...hidden.map(([id, g]) => h('li', {}, h('span', { title: g.name }, g.name),
          btn('Show', () => change(Number(id), { hidden: false }), { 'aria-label': `Show ${g.name}` }))))
        : h('p', {}, 'None. Hide one, or give it a tag, from the pill on its page.')),
  ];
};

function render() {
  if (!page) return;
  // Redrawing must not lose the keyboard's place.
  const root = pill.card.getRootNode();
  const at = [...pill.card.querySelectorAll('button, input')].indexOf(root.activeElement);
  const did = root.activeElement && root.activeElement.getAttribute('data-do');
  const icon = pill.button.querySelector('svg');
  if (page.appId) {
    const mark = markOf(page.appId);
    pill.host.style.setProperty('--mark', mark.tag ? COLORS[mark.tag][0] : 'var(--accent)');
    pill.text(mark.tag ? labelOf(mark.tag) : mark.hidden ? 'Hidden' : 'Tag', mark.tag && mark.hidden ? 'hidden' : '');
    if (icon) icon.outerHTML = TAG_ICON;
    pill.card.replaceChildren(...gameCard(page.appId));
  } else {
    pill.host.style.setProperty('--mark', 'var(--accent)');
    const hidden = Object.values(state.games).filter((g) => g.hidden).length;
    pill.text('Pick a game', hidden ? `${hidden} hidden` : '');
    if (icon) icon.outerHTML = DICE_ICON;
    pill.card.replaceChildren(...libraryCard());
  }
  const back = (did && pill.card.querySelector(`[data-do="${did}"]`)) || (at >= 0 && pill.card.querySelectorAll('button, input')[at]);
  if (back) back.focus({ preventScroll: true });
  pill.fit();
}

const loaded = (async () => {
  try {
    const list = await stellar.steam.games();
    known = new Map((list ? list.games : []).map((g) => [g.appId, g]));
    storeKey = `marks:${(list && list.account) || 'this-pc'}`;
    const saved = await stellar.storage.get(storeKey);
    if (saved && typeof saved.games === 'object') state = { games: saved.games || {}, labels: saved.labels || {} };
  } catch (e) {
    stellar.log.error(`could not read the library: ${e.message}`);
  }
  refresh();
})();

// Games installed or played since: read again when the card opens.
let readAt = Date.now();
pill.onOpen = async () => {
  if (!page || page.appId || Date.now() - readAt < 60000) return;
  readAt = Date.now();
  try {
    const list = await stellar.steam.games();
    if (list && `marks:${list.account || 'this-pc'}` === storeKey) known = new Map(list.games.map((g) => [g.appId, g]));
  } catch (_) { return; } // the list from before will do
  if (page && !page.appId && !rolling) render();
};

const turnTo = async (next) => {
  page = next;
  renaming = false;
  await loaded;
  if (page !== next) return;
  render();
  pill.show();
};
stellar.onNavigate(() => { page = null; });
stellar.onGamePageLoad(({ appId }) => turnTo({ appId }));
stellar.onLibraryLoad(() => turnTo({}));
