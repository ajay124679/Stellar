// Stellar's button and panel in Steam's main window (see menu.rs).
//
// Steam gives nothing here a stable name except the window buttons
// (`.title-bar-actions.window-controls`, the same in every Steam window), so
// the title bar is found from those and the rest from how the page is laid
// out. If that ever fails, the button floats at the top of the window
// instead; if the page can't make room for the panel, it lies on top.
const BINDING = '__STELLAR_MENU_BINDING__';
const W = globalThis;
if (W.top !== W || (W.__stellarMenu && W.__stellarMenu.binding === BINDING)) return;

const WIDTH = 344;
const FIND_FOR = 20000;
const MARK = 'data-stellar-menu';
// A Stellar that stopped without cleaning up (ended in Task Manager, say) has
// left its script and button behind, here or in a world this one can't
// reach. That one hears this and takes itself out.
const REPLACED = 'stellar-menu-replaced';
if (W.__stellarMenu) W.__stellarMenu.remove();
document.dispatchEvent(new Event(REPLACED));
for (const el of document.querySelectorAll(`[${MARK}]`)) el.remove();

// ── Asking the engine ───────────────────────────────────────────────────
let calls = 0;
const waiting = new Map();
W.__stellarResolve = (id, ok, value) => {
  const w = waiting.get(id);
  if (!w) return;
  waiting.delete(id);
  clearTimeout(w.timer);
  if (ok) w.resolve(value); else w.reject(new Error(String(value)));
};
const ask = (op, args = {}) => new Promise((resolve, reject) => {
  const id = ++calls;
  const timer = setTimeout(() => { waiting.delete(id); reject(new Error("Stellar didn't answer. Is it still running?")); }, 15000);
  waiting.set(id, { resolve, reject, timer });
  try { W[BINDING](JSON.stringify({ id, op, args })); } catch (_) { waiting.delete(id); clearTimeout(timer); reject(new Error("Stellar isn't connected.")); }
});

// ── Elements ────────────────────────────────────────────────────────────
// Every name and description comes from a theme or plugin: text only.
const make = (doc) => (tag, props = {}, ...kids) => {
  const el = doc.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (v === null || v === undefined || v === false) continue;
    if (k === 'class') el.className = v;
    else if (k.startsWith('on')) {
      // The page can send events here too; only the user's own count.
      el.addEventListener(k.slice(2), (e) => { if (e.isTrusted) v(e); });
    } else el.setAttribute(k, v === true ? '' : String(v));
  }
  for (const c of kids.flat(Infinity)) if (c !== null && c !== undefined && c !== false) el.append(c);
  return el;
};
const h = make(document);
const SVG = 'http://www.w3.org/2000/svg';
const icon = (box, paths, width = 1.5) => {
  const svg = document.createElementNS(SVG, 'svg');
  svg.setAttribute('viewBox', `0 0 ${box} ${box}`);
  for (const [k, v] of Object.entries({ fill: 'none', stroke: 'currentColor', 'stroke-width': width, 'stroke-linecap': 'round', 'stroke-linejoin': 'round', 'aria-hidden': 'true' })) svg.setAttribute(k, v);
  for (const p of paths) {
    const dot = Array.isArray(p);
    const el = document.createElementNS(SVG, dot ? 'circle' : 'path');
    if (dot) { el.setAttribute('cx', p[0]); el.setAttribute('cy', p[1]); el.setAttribute('r', p[2]); el.setAttribute('fill', 'currentColor'); el.setAttribute('stroke', 'none'); } else el.setAttribute('d', p);
    svg.append(el);
  }
  return svg;
};
const mark = () => icon(34, ['M17 5.5a11.5 11.5 0 0 1 10.8 7.6', 'M17 28.5A11.5 11.5 0 0 1 6.2 20.9', 'M24.5 17a7.5 7.5 0 0 1-7.5 7.5', 'M9.5 17A7.5 7.5 0 0 1 17 9.5', [17, 17, 2.6]], 2.4);
const chevron = () => icon(12, ['m4.5 2.5 3.5 3.5-3.5 3.5']);

const CSS_TEXT = `
  :host { all: initial; color-scheme: dark;
    --accent: var(--stellar-accent, var(--aika-accent-bright, rgb(var(--st-accent-1, 159, 216, 255))));
    --surface: var(--stellar-surface, var(--aika-bg-elevated, rgb(var(--st-color-1, 13, 18, 27))));
    --text: var(--stellar-text, var(--aika-fg, #eef3fb));
    --muted: color-mix(in srgb, var(--text) 68%, transparent);
    --line: color-mix(in srgb, var(--text) 13%, transparent);
    --fill: color-mix(in srgb, var(--text) 8%, transparent);
    --font: var(--stellar-font, var(--aika-font-ui, "Inter", "Geist", "Segoe UI", system-ui, sans-serif)); }
  * { box-sizing: border-box; }
  [hidden] { display: none !important; }
  button { all: unset; box-sizing: border-box; cursor: pointer; font: inherit; color: inherit; }
  :focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  svg { display: block; flex: none; }

  .open { display: grid; place-items: center; width: 28px; height: 24px; border-radius: 6px; color: var(--muted);
    transition: background 140ms ease, color 140ms ease; }
  .open svg { width: 20px; height: 20px; }
  .open:hover, .open[aria-expanded="true"] { background: var(--fill); color: var(--text); }
  .open[aria-expanded="true"] { color: var(--accent); }
  .float .open { background: color-mix(in srgb, var(--surface) 88%, transparent); border: 1px solid var(--line); }

  .panel { position: fixed; width: ${WIDTH}px; display: flex; flex-direction: column; font: 400 13px/1.45 var(--font); color: var(--text);
    background: var(--surface); border-left: 1px solid var(--line); overflow: hidden; }
  .panel.over { box-shadow: -14px 0 36px rgb(0 0 0 / 0.42); }
  @media (prefers-reduced-motion: no-preference) {
    .panel { animation: in 170ms cubic-bezier(0.2, 0.7, 0.2, 1); }
    .thumb { transition: transform 150ms cubic-bezier(0.2, 0.7, 0.2, 1); }
  }
  @keyframes in { from { opacity: 0; transform: translateX(16px); } }

  header { display: flex; align-items: center; gap: 9px; padding: 14px 10px 12px 18px; flex: none; }
  header svg.mark { width: 20px; height: 20px; color: var(--accent); }
  h2 { margin: 0; font-size: 15px; font-weight: 600; flex: 1; }
  .icon { display: grid; place-items: center; width: 30px; height: 30px; border-radius: 7px; color: var(--muted); }
  .icon:hover { background: var(--fill); color: var(--text); }
  .icon svg { width: 12px; height: 12px; }

  .list { flex: 1; min-height: 0; overflow: auto; padding: 0 18px 18px; scrollbar-width: thin; scrollbar-color: var(--line) transparent; }
  h3 { margin: 18px 0 2px; font-size: 12px; font-weight: 600; color: var(--muted); }
  .list > section:first-child h3 { margin-top: 2px; }
  .empty { margin: 6px 0 0; color: var(--muted); }

  .row { display: grid; grid-template-columns: minmax(0, 1fr) auto; column-gap: 14px; align-items: center; padding: 9px 0; }
  .row + .row, .row + .options, .options + .row { border-top: 1px solid var(--line); }
  .name { font-weight: 500; overflow-wrap: anywhere; }
  .by { font-size: 12px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .more { grid-column: 1 / -1; display: flex; flex-wrap: wrap; gap: 4px 14px; align-items: center; margin-top: 3px; font-size: 12px; color: var(--muted); }
  .link { color: color-mix(in srgb, var(--accent) 72%, var(--text)); font-weight: 500; font-size: 12px; min-height: 24px; display: inline-flex; align-items: center; gap: 4px; border-radius: 4px; }
  .link:hover { text-decoration: underline; text-underline-offset: 3px; }
  .link svg { width: 10px; height: 10px; }
  .link[aria-expanded="true"] svg { transform: rotate(90deg); }

  .switch { position: relative; width: 36px; height: 20px; border-radius: 999px; background: color-mix(in srgb, var(--text) 20%, transparent); flex: none; }
  .switch::after { content: ""; position: absolute; inset: -6px -4px; }
  .switch .thumb { position: absolute; top: 3px; left: 3px; width: 14px; height: 14px; border-radius: 50%; background: var(--text); }
  .switch:hover { background: color-mix(in srgb, var(--text) 28%, transparent); }
  .switch[aria-checked="true"] { background: var(--accent); }
  .switch[aria-checked="true"] .thumb { transform: translateX(16px); background: var(--surface); }
  .switch[aria-busy="true"] { opacity: 0.6; }

  .options { padding: 4px 0 14px; }
  .options h4 { margin: 14px 0 0; font-size: 12px; font-weight: 600; color: var(--muted); }
  .option { display: block; padding: 10px 0 0; }
  .option .label { display: flex; justify-content: space-between; gap: 12px; font-weight: 500; }
  .option output { color: var(--muted); font-variant-numeric: tabular-nums; font-weight: 400; }
  .option p { margin: 1px 0 0; font-size: 12px; color: var(--muted); }
  .choices { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 7px; }
  .choice { min-height: 26px; display: inline-flex; align-items: center; padding: 2px 10px; border-radius: 7px; border: 1px solid var(--line); font-size: 12px; }
  .choice:hover { background: var(--fill); }
  .choice[aria-checked="true"] { background: color-mix(in srgb, var(--accent) 24%, transparent); border-color: color-mix(in srgb, var(--accent) 60%, transparent); }
  input[type="range"] { appearance: none; width: 100%; height: 24px; margin: 4px 0 0; background: none; cursor: pointer; }
  input[type="range"]::-webkit-slider-runnable-track { height: 4px; border-radius: 2px; background: color-mix(in srgb, var(--text) 24%, transparent); }
  input[type="range"]::-webkit-slider-thumb { appearance: none; width: 16px; height: 16px; margin-top: -6px; border-radius: 50%; background: var(--accent); }

  .note { flex: none; margin: 0 18px 12px; padding: 9px 12px; border-radius: 9px; background: var(--fill); font-size: 12px; }
  .note.bad { background: color-mix(in srgb, #ef8f9f 20%, transparent); }
  footer { flex: none; display: grid; grid-template-columns: 1fr 1fr; gap: 8px; padding: 12px 18px 14px; border-top: 1px solid var(--line); }
  .btn { display: inline-flex; align-items: center; justify-content: center; min-height: 32px; padding: 0 12px; border-radius: 8px; background: var(--fill); font-weight: 500; }
  .btn:hover { background: color-mix(in srgb, var(--text) 15%, transparent); }
`;

const shadow = (host) => {
  const root = host.attachShadow({ mode: 'closed' });
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(CSS_TEXT);
  root.adoptedStyleSheets = [sheet];
  return root;
};
// Whatever a theme does to every <div>, these stay as they are.
const important = (el, styles) => { for (const [k, v] of Object.entries(styles)) el.style.setProperty(k, v, 'important'); };

// ── The button ──────────────────────────────────────────────────────────
const buttonHost = document.createElement('div');
buttonHost.setAttribute(MARK, 'button');
const buttonRoot = shadow(buttonHost);
const button = h('button', { type: 'button', class: 'open', title: 'Stellar', 'aria-label': 'Stellar', 'aria-expanded': 'false', onclick: () => (panel ? close() : open()) }, mark());
const buttonBox = h('div', {}, button);
buttonRoot.append(buttonBox);

const started = performance.now();
let bar = null;

/** The title bar's own row, and the element in it that holds the window buttons. */
function findBar() {
  for (const controls of document.querySelectorAll('.title-bar-actions.window-controls')) {
    let item = controls;
    for (let p = item.parentElement; p && p !== document.documentElement; item = p, p = p.parentElement) {
      if (p.childElementCount > 1 && p.getBoundingClientRect().width > innerWidth * 0.7) return { row: p, item };
    }
  }
  return null;
}

function place() {
  if (!document.body) return;
  if (buttonHost.isConnected && bar && bar.contains(buttonHost)) return;
  const found = findBar();
  if (found) {
    // Before Steam's own buttons (news, notifications, account) if they're
    // there, else before the window's.
    let next = found.item;
    let prev = next.previousElementSibling;
    if (prev === buttonHost) prev = prev.previousElementSibling;
    if (prev && prev.childElementCount > 0 && !/absolute|fixed/.test(getComputedStyle(prev).position) && prev.getBoundingClientRect().width < innerWidth / 2 && prev !== found.row.firstElementChild) next = prev;
    bar = found.row;
    buttonBox.className = '';
    bar.insertBefore(buttonHost, next);
    level(next);
  } else if (performance.now() - started > FIND_FOR && !buttonHost.isConnected) {
    buttonBox.className = 'float';
    important(buttonHost, { position: 'fixed', top: '4px', left: '50%', width: 'auto', height: 'auto', margin: '0', display: 'block', 'z-index': '2147483645', '-webkit-app-region': 'no-drag' });
    document.body.append(buttonHost);
  }
}

/** On the same line as the buttons beside it, however the theme moves them. */
function level(beside) {
  const box = getComputedStyle(beside);
  const controls = beside.querySelector('.title-bar-actions.window-controls');
  important(buttonHost, { position: 'static', display: 'flex', 'align-items': 'center', flex: 'none', order: box.order, width: 'auto',
    height: controls ? controls.offsetHeight + 'px' : 'auto', 'align-self': controls ? 'flex-start' : 'auto',
    'margin-top': box.marginTop, 'margin-right': '8px', 'margin-bottom': box.marginBottom, 'margin-left': '0', '-webkit-app-region': 'no-drag', 'z-index': 'auto' });
  clear();
}

/** Keep off the window's buttons: a theme can make them wider than their place. */
function clear() {
  const controls = bar && bar.querySelector('.title-bar-actions.window-controls');
  if (!controls) return;
  const mine = buttonHost.getBoundingClientRect(), theirs = controls.getBoundingClientRect();
  if (theirs.right <= mine.left) return;
  const end = mine.right + parseFloat(buttonHost.style.marginRight);
  buttonHost.style.setProperty('margin-right', Math.max(8, Math.ceil(end - theirs.left) + 4) + 'px', 'important');
}

// ── The panel ───────────────────────────────────────────────────────────
let panel = null;   // what's on screen while it's open
let state = null;
const expanded = new Set();

/** The part of the window below the title bar: what makes room for the panel. */
function findContent() {
  if (!bar) return null;
  const tall = (el) => el.getBoundingClientRect().height;
  let top = bar;
  while (top.parentElement && top.parentElement !== document.documentElement && tall(top.parentElement) < innerHeight * 0.8) top = top.parentElement;
  const siblings = top.parentElement ? [...top.parentElement.children].filter((el) => el !== top && el !== buttonHost) : [];
  const content = siblings.sort((a, b) => tall(b) - tall(a))[0];
  return content && tall(content) > innerHeight * 0.5 ? content : null;
}

// Steam draws its Store and Community pages in a separate layer over this
// page, sized to an element in the content. Making the content narrower
// moves that layer too; anything merely on top would end up behind it.
function dock(content) {
  const had = { value: content.style.getPropertyValue('margin-right'), priority: content.style.getPropertyPriority('margin-right') };
  const right = content.getBoundingClientRect().right;
  const margin = parseFloat(getComputedStyle(content).marginRight) || 0;
  content.style.setProperty('margin-right', margin + WIDTH + 'px', 'important');
  const undock = () => { if (had.value) content.style.setProperty('margin-right', had.value, had.priority); else content.style.removeProperty('margin-right'); };
  if (content.getBoundingClientRect().right > right - WIDTH + 2) { undock(); return null; }
  return undock;
}

function open() {
  if (panel) return;
  const host = document.createElement('div');
  host.setAttribute(MARK, 'panel');
  important(host, { position: 'fixed', top: '0', left: '0', width: '0', height: '0', margin: '0', display: 'block', transform: 'none', 'z-index': '2147483645', '-webkit-app-region': 'no-drag' });
  const root = shadow(host);
  const list = h('div', { class: 'list' });
  const note = h('p', { class: 'note', role: 'status', hidden: true });
  const box = h('section', { class: 'panel', role: 'dialog', 'aria-label': 'Stellar', tabindex: '-1' },
    h('header', {}, mark(), h('h2', {}, 'Stellar'),
      h('button', { type: 'button', class: 'icon', 'aria-label': 'Close', title: 'Close', onclick: () => close() }, icon(12, ['m2.5 2.5 7 7M9.5 2.5l-7 7']))),
    list, note,
    h('footer', {},
      h('button', { type: 'button', class: 'btn', onclick: () => go('workshop') }, 'Get more'),
      h('button', { type: 'button', class: 'btn', onclick: () => go('overview') }, 'Open Stellar')));
  box.querySelector('header svg').setAttribute('class', 'mark');
  // Typing here isn't for Steam.
  for (const type of ['keydown', 'keyup', 'keypress']) {
    box.addEventListener(type, (e) => {
      e.stopPropagation();
      if (type === 'keydown' && e.key === 'Escape' && e.isTrusted) { e.preventDefault(); close(); }
    });
  }
  root.append(box);
  document.body.append(host);
  const content = findContent();
  const undock = content && dock(content);
  box.classList.toggle('over', !undock);
  const fit = () => {
    const r = content ? content.getBoundingClientRect() : null;
    const top = r ? Math.max(0, r.top) : 40;
    box.style.top = top + 'px';
    box.style.left = Math.max(0, innerWidth - WIDTH) + 'px';
    box.style.height = Math.max(200, (r ? r.height : innerHeight - top)) + 'px';
  };
  const sized = new ResizeObserver(fit);
  if (content) sized.observe(content);
  W.addEventListener('resize', fit);
  fit();
  panel = { host, box, list, note, root, stop() { sized.disconnect(); W.removeEventListener('resize', fit); if (undock) undock(); host.remove(); } };
  button.setAttribute('aria-expanded', 'true');
  if (state) draw(); else list.append(h('p', { class: 'empty' }, 'Loading…'));
  load().then(() => { if (panel && !root.activeElement) box.focus({ preventScroll: true }); });
  box.focus({ preventScroll: true });
}

function close() {
  if (!panel) return;
  sliding.clear();
  const had = panel.root.activeElement;
  panel.stop();
  panel = null;
  button.setAttribute('aria-expanded', 'false');
  if (had) button.focus({ preventScroll: true });
}

function say(text, bad = false) {
  if (!panel) return;
  clearTimeout(panel.timer);
  const { note } = panel;
  note.textContent = text;
  note.classList.toggle('bad', bad);
  note.setAttribute('role', bad ? 'alert' : 'status');
  note.hidden = !text;
  if (text) panel.timer = setTimeout(() => { note.hidden = true; }, bad ? 9000 : 6000);
}

async function load() {
  try { state = await ask('state'); draw(); } catch (e) { if (!state && panel) panel.list.replaceChildren(h('p', { class: 'empty' }, e.message)); else say(e.message, true); }
}

async function go(view) {
  try { await ask('open', { view }); } catch (e) { say(e.message, true); }
}

/** Theme authors write a little BBCode in descriptions; show it as plain text. */
const plain = (text) => String(text || '').replace(/\[url=[^\]]*\]([\s\S]*?)\[\/url\]/gi, '$1').replace(/\[\/?(?:b|i|u|s|code|color(?:=[^\]]*)?|size(?:=[^\]]*)?)\]/gi, '').replace(/\s+/g, ' ').trim();

function toggle({ key, on, label, set }) {
  return h('button', { type: 'button', role: 'switch', class: 'switch', 'data-key': key, 'aria-checked': String(on), 'aria-label': label, onclick: async (e) => {
    const el = e.currentTarget;
    if (el.getAttribute('aria-busy') === 'true') return;
    const want = el.getAttribute('aria-checked') !== 'true';
    el.setAttribute('aria-checked', String(want));
    el.setAttribute('aria-busy', 'true');
    try { say(''); await set(want); } catch (err) { el.setAttribute('aria-checked', String(!want)); say(err.message, true); }
    el.removeAttribute('aria-busy');
    load();
  } }, h('span', { class: 'thumb' }));
}

function packageRow(p, kind) {
  const settings = p.on && p.options && p.options.length > 0;
  const isOpen = settings && expanded.has(p.id);
  const more = [];
  if (p.on && p.waiting) {
    more.push(h('span', {}, kind === 'theme' ? 'Its scripts are off until you allow them' : 'Waiting for a permission'),
      h('button', { type: 'button', class: 'link', 'data-key': p.id + ':review', onclick: () => go(kind === 'theme' ? 'library' : 'trust') }, 'Review in Stellar'));
  }
  if (settings) {
    more.push(h('button', { type: 'button', class: 'link', 'data-key': p.id + ':settings', 'aria-expanded': String(isOpen), onclick: () => { if (expanded.has(p.id)) expanded.delete(p.id); else expanded.add(p.id); draw(); } },
      chevron(), 'Settings'));
  }
  const row = h('div', { class: 'row' },
    h('div', {}, h('div', { class: 'name' }, p.name), h('div', { class: 'by' }, p.by ? `by ${p.by}` : `Version ${p.version}`)),
    toggle({ key: p.id, on: p.on, label: p.name, set: async (on) => {
      await ask('set', { id: p.id, on });
      if (p.full) say(on ? `${p.name} is on. Full themes look their best after you restart Steam.` : `${p.name} is off. Restart Steam if anything still looks different.`);
    } }),
    more.length ? h('div', { class: 'more' }, more) : null);
  return isOpen ? [row, optionList(p)] : [row];
}

function optionList(p) {
  const out = h('div', { class: 'options' });
  let group = null;
  for (const o of p.options) {
    const title = [o.tab, o.section].filter(Boolean).join(' · ');
    if (title && title !== group) out.append(h('h4', {}, title));
    group = title;
    const set = (value) => ask('option', { id: p.id, name: o.name, value }).then(() => { o.current = value; }, (e) => { say(e.message, true); load(); });
    const about = plain(o.description);
    if (o.kind === 'slider') {
      const value = h('output', {}, `${parseFloat(o.current)}${o.unit || ''}`);
      let timer = 0;
      out.append(h('label', { class: 'option' }, h('span', { class: 'label' }, h('span', {}, o.name), value), about ? h('p', {}, about) : null,
        h('input', { type: 'range', 'data-key': `${p.id}/${o.name}`, min: o.min, max: o.max, step: o.step || 1, value: parseFloat(o.current), 'aria-label': o.name, onchange: settled, onpointerup: settled, oninput: (e) => {
          const v = e.currentTarget.value, key = `${p.id}/${o.name}`;
          value.textContent = v + (o.unit || '');
          sliding.add(key);
          clearTimeout(timer);
          const mine = timer = setTimeout(async () => { await set(v); if (timer === mine) { sliding.delete(key); settled(); } }, 160);
        } })));
      continue;
    }
    const pick = (el, value) => {
      for (const b of el.parentElement.children) { const on = b === el; b.setAttribute('aria-checked', String(on)); b.tabIndex = on ? 0 : -1; }
      el.focus();
      set(value);
    };
    const none = !o.choices.includes(o.current);
    const choices = h('div', { class: 'choices', role: 'radiogroup', 'aria-label': o.name, onkeydown: (e) => {
      const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
      const all = [...e.currentTarget.children];
      const at = all.indexOf(e.target);
      if (!step || at < 0) return;
      e.preventDefault();
      const next = (at + step + all.length) % all.length;
      pick(all[next], o.choices[next]);
    } }, o.choices.map((c, i) => h('button', { type: 'button', role: 'radio', class: 'choice', 'data-key': `${p.id}/${o.name}/${c}`, 'aria-checked': String(c === o.current),
      tabindex: c === o.current || (none && i === 0) ? '0' : '-1', onclick: (e) => pick(e.currentTarget, c) }, c || 'Off')));
    out.append(h('div', { class: 'option' }, h('div', { class: 'label' }, o.name), about ? h('p', {}, about) : null, choices));
  }
  return out;
}

const sliding = new Set();   // sliders whose last value isn't saved yet
let redraw = false;
// Read again rather than draw what came in meanwhile: that was from before the
// last value was saved.
const settled = () => setTimeout(() => { if (redraw && !sliding.size) { redraw = false; load(); } });

function draw() {
  if (!panel || !state) return;
  const { list, root } = panel;
  // Redrawing would take a slider out of the hand that's moving it.
  if (sliding.size || list.querySelector('input:active')) { redraw = true; return; }
  redraw = false;
  const key = root.activeElement && root.activeElement.getAttribute('data-key');
  const scroll = list.scrollTop;
  const part = (title, rows, empty) => h('section', { 'aria-label': title }, h('h3', {}, title), rows.length ? rows : h('p', { class: 'empty' }, empty));
  const quick = h('div', { class: 'row' },
    h('div', {}, h('div', { class: 'name' }, 'Quick CSS'), h('div', { class: 'by' }, state.quick.used ? 'Your own tweaks, on top of the theme' : 'Nothing written yet')),
    toggle({ key: 'quick', on: state.quick.on, label: 'Quick CSS', set: (on) => ask('quick', { on }) }),
    h('div', { class: 'more' }, h('button', { type: 'button', class: 'link', 'data-key': 'quick:edit', onclick: () => go('css') }, state.quick.used ? 'Edit in Stellar' : 'Write some in Stellar')));
  list.replaceChildren(
    part('Themes', state.themes.flatMap((p) => packageRow(p, 'theme')), 'No themes yet. “Get more” has plenty.'),
    part('Plugins', state.plugins.flatMap((p) => packageRow(p, 'plugin')), 'No plugins yet. “Get more” has some.'),
    part('Your tweaks', [quick], ''));
  list.scrollTop = scroll;
  if (key) {
    const again = [...list.querySelectorAll('[data-key]')].find((el) => el.getAttribute('data-key') === key);
    if (again) again.focus({ preventScroll: true }); else panel.box.focus({ preventScroll: true });
  }
}

// ── Life ────────────────────────────────────────────────────────────────
// Steam builds its window after the page exists, and builds it again after
// signing in: look as things appear, then only now and then.
let queued = false;
const soon = new MutationObserver(() => {
  if (queued) return;
  queued = true;
  setTimeout(() => { queued = false; settle(); }, 120);
});
function settle() {
  place();
  if (bar && buttonHost.isConnected) soon.disconnect();
}
const begin = () => { soon.observe(document.documentElement, { childList: true, subtree: true }); settle(); };
const keep = setInterval(() => {
  if (!buttonHost.isConnected || (bar && !bar.contains(buttonHost))) place();
  else if (bar && buttonHost.nextElementSibling) {
    // A theme switched on or off moves the buttons beside it.
    const m = getComputedStyle(buttonHost.nextElementSibling);
    if (m.marginTop !== buttonHost.style.marginTop || m.order !== buttonHost.style.order) level(buttonHost.nextElementSibling); else clear();
  }
}, 2000);

W.__stellarMenu = {
  binding: BINDING,
  changed() { if (panel) load(); else state = null; },
  remove() {
    document.removeEventListener(REPLACED, W.__stellarMenu.remove);
    close();
    soon.disconnect();
    clearInterval(keep);
    buttonHost.remove();
    delete W.__stellarMenu;
  },
};
document.addEventListener(REPLACED, W.__stellarMenu.remove);
if (document.documentElement) begin();
else document.addEventListener('readystatechange', begin, { once: true });
