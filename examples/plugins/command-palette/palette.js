// Command Palette: keyboard access to anything clickable in a Steam window.
//
// It doesn't depend on Steam's class names. Candidates are found the way
// assistive technology finds them: buttons, links, tabs, menu items and
// focusable elements, labelled by aria-label, visible text or title.

const MAX_RESULTS = 8;
const RECENT_KEY = 'recent';

const host = document.createElement('div');
host.setAttribute('data-stellar-plugin', 'command-palette');
const root = host.attachShadow({ mode: 'open' });
// Constructable stylesheets aren't subject to the page's style-src CSP,
// unlike a <style> element, so this works whatever Steam's policy is.
const sheet = new CSSStyleSheet();
sheet.replaceSync(`
    :host { all: initial; }
    .scrim { position: fixed; inset: 0; z-index: 2147483647; display: none; justify-content: center; align-items: flex-start;
      padding-top: 14vh; background: rgb(4 6 13 / 0.45); backdrop-filter: blur(3px); }
    .scrim.open { display: flex; }
    .box { width: min(560px, calc(100vw - 32px)); border-radius: 12px; overflow: hidden;
      background: linear-gradient(180deg, rgb(17 26 46 / 0.97), rgb(11 17 34 / 0.98));
      border: 1px solid rgb(205 238 255 / 0.14); box-shadow: 0 24px 60px -20px rgb(0 0 0 / 0.8);
      font: 14px/1.4 system-ui, -apple-system, "Segoe UI", sans-serif; color: #eef3fb;
      transform-origin: top center; animation: in 160ms cubic-bezier(.16,1,.3,1); }
    @keyframes in { from { opacity: 0; transform: translateY(-6px) scale(.985); } }
    @media (prefers-reduced-motion: reduce) { .box { animation: none; } }
    .field { display: flex; align-items: center; gap: 10px; padding: 12px 14px; border-bottom: 1px solid rgb(205 238 255 / 0.08); }
    .field svg { flex: none; color: #9fd8ff; }
    input { all: unset; flex: 1; font: inherit; font-size: 15px; color: #eef3fb; caret-color: #9fd8ff; }
    input::placeholder { color: #7a859e; }
    ul { list-style: none; margin: 0; padding: 6px; max-height: 50vh; overflow: auto; }
    li { display: flex; justify-content: space-between; gap: 12px; padding: 8px 10px; border-radius: 7px; cursor: pointer; color: #a3adc2; }
    li .label { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; color: #eef3fb; }
    li mark { background: none; color: #9fd8ff; }
    li .kind { flex: none; font: 500 11px/1.6 ui-monospace, Menlo, Consolas, monospace; letter-spacing: .08em; text-transform: uppercase; color: #7a859e; }
    li[aria-selected="true"] { background: rgb(159 216 255 / 0.1); box-shadow: inset 2px 0 0 #9fd8ff; }
    .empty { padding: 14px 16px; color: #7a859e; }
    .foot { display: flex; gap: 14px; padding: 8px 14px; border-top: 1px solid rgb(205 238 255 / 0.08); font: 11px/1.4 ui-monospace, Menlo, Consolas, monospace; color: #7a859e; }
    kbd { font: inherit; color: #a3adc2; }
    .ring { position: fixed; z-index: 2147483647; pointer-events: none; border-radius: 6px; box-shadow: 0 0 0 2px #9fd8ff, 0 0 18px rgb(159 216 255 / .5);
      animation: ring 600ms ease-out forwards; }
    @keyframes ring { to { opacity: 0; } }
`);
root.adoptedStyleSheets = [sheet];
root.innerHTML = `
  <div class="scrim" part="scrim">
    <div class="box" role="dialog" aria-modal="true" aria-label="Command palette">
      <label class="field">
        <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><circle cx="7" cy="7" r="4.6"/><path d="m10.4 10.4 3.6 3.6" stroke-linecap="round"/></svg>
        <input type="text" placeholder="Go to…  (buttons, tabs, links in this window)" aria-controls="results" autocomplete="off" spellcheck="false">
      </label>
      <ul id="results" role="listbox"></ul>
      <div class="foot"><span><kbd>↑↓</kbd> choose</span><span><kbd>Enter</kbd> activate</span><span><kbd>Esc</kbd> close</span></div>
    </div>
  </div>`;

const scrim = root.querySelector('.scrim');
const input = root.querySelector('input');
const list = root.querySelector('ul');
let items = [];
let shown = [];
let selected = 0;
let recent = [];
let returnFocus = null;

const SELECTOR = 'button, a[href], [role="button"], [role="tab"], [role="menuitem"], [role="link"], [role="option"], [tabindex]:not([tabindex="-1"])';

function kindOf(el) {
  const role = el.getAttribute('role');
  if (role) return role.replace('menuitem', 'menu');
  if (el.tagName === 'A') return 'link';
  if (el.tagName === 'BUTTON') return 'button';
  return 'item';
}

function collect() {
  const seen = new Set();
  const out = [];
  for (const el of document.querySelectorAll(SELECTOR)) {
    if (host.contains(el) || el.closest('[data-stellar-plugin]')) continue;
    const r = el.getBoundingClientRect();
    if (r.width < 2 || r.height < 2) continue;
    const style = getComputedStyle(el);
    if (style.visibility === 'hidden' || style.display === 'none') continue;
    const label = (el.getAttribute('aria-label') || el.innerText || el.title || '').replace(/\s+/g, ' ').trim();
    if (!label || label.length > 80) continue;
    const key = label.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({ el, label, kind: kindOf(el) });
  }
  return out;
}

// Subsequence fuzzy match. Rewards consecutive characters and word starts.
function score(label, query) {
  if (!query) return { s: 0, hits: [] };
  const l = label.toLowerCase();
  let qi = 0, s = 0, run = 0;
  const hits = [];
  for (let i = 0; i < l.length && qi < query.length; i++) {
    if (l[i] === query[qi]) {
      const wordStart = i === 0 || /[\s\-_/:]/.test(l[i - 1]);
      run++;
      s += 1 + run * 2 + (wordStart ? 6 : 0);
      hits.push(i);
      qi++;
    } else {
      run = 0;
    }
  }
  if (qi < query.length) return null;
  return { s: s - label.length * 0.05, hits };
}

function highlight(label, hits) {
  const frag = document.createDocumentFragment();
  let last = 0;
  for (const i of hits) {
    if (i > last) frag.append(label.slice(last, i));
    const m = document.createElement('mark');
    m.textContent = label[i];
    frag.append(m);
    last = i + 1;
  }
  frag.append(label.slice(last));
  return frag;
}

function render() {
  const q = input.value.trim().toLowerCase();
  shown = items
    .map((it) => {
      const r = score(it.label, q);
      if (!r) return null;
      const boost = recent.indexOf(it.label) >= 0 ? 40 - recent.indexOf(it.label) * 5 : 0;
      return { ...it, s: r.s + boost, hits: r.hits };
    })
    .filter(Boolean)
    .sort((a, b) => b.s - a.s)
    .slice(0, MAX_RESULTS);
  selected = Math.min(selected, Math.max(0, shown.length - 1));
  list.replaceChildren();
  if (!shown.length) {
    const li = document.createElement('div');
    li.className = 'empty';
    li.textContent = items.length ? 'Nothing matches.' : 'Nothing clickable is visible in this window.';
    list.append(li);
    return;
  }
  shown.forEach((it, i) => {
    const li = document.createElement('li');
    li.setAttribute('role', 'option');
    li.setAttribute('aria-selected', String(i === selected));
    const label = document.createElement('span');
    label.className = 'label';
    label.append(highlight(it.label, it.hits));
    const kind = document.createElement('span');
    kind.className = 'kind';
    kind.textContent = it.kind;
    li.append(label, kind);
    li.addEventListener('mousemove', () => { if (selected !== i) { selected = i; render(); } });
    li.addEventListener('click', () => activate(i));
    list.append(li);
  });
}

function open() {
  items = collect();
  returnFocus = document.activeElement;
  input.value = '';
  selected = 0;
  scrim.classList.add('open');
  render();
  input.focus();
}

function close() {
  scrim.classList.remove('open');
  if (returnFocus && returnFocus.focus) returnFocus.focus();
}

function activate(i) {
  const it = shown[i];
  if (!it) return;
  close();
  const r = it.el.getBoundingClientRect();
  const ring = document.createElement('div');
  ring.className = 'ring';
  Object.assign(ring.style, { left: `${r.left - 3}px`, top: `${r.top - 3}px`, width: `${r.width + 6}px`, height: `${r.height + 6}px` });
  root.append(ring);
  setTimeout(() => ring.remove(), 700);
  it.el.focus({ preventScroll: true });
  it.el.click();
  recent = [it.label, ...recent.filter((l) => l !== it.label)].slice(0, 6);
  stellar.storage.set(RECENT_KEY, recent).catch(() => {});
}

input.addEventListener('input', () => { selected = 0; render(); });
input.addEventListener('keydown', (e) => {
  if (e.key === 'ArrowDown') { e.preventDefault(); selected = Math.min(shown.length - 1, selected + 1); render(); }
  else if (e.key === 'ArrowUp') { e.preventDefault(); selected = Math.max(0, selected - 1); render(); }
  else if (e.key === 'Enter') { e.preventDefault(); activate(selected); }
  else if (e.key === 'Escape') { e.preventDefault(); close(); }
  e.stopPropagation(); // keep Steam's own shortcuts out of the palette
});
scrim.addEventListener('mousedown', (e) => { if (e.target === scrim) close(); });

const onKey = (e) => {
  if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 'k') {
    e.preventDefault();
    e.stopPropagation();
    scrim.classList.contains('open') ? close() : open();
  }
};
window.addEventListener('keydown', onKey, true);

stellar.storage.get(RECENT_KEY).then((r) => { if (Array.isArray(r)) recent = r; }).catch(() => {});
document.body.append(host);

stellar.onUnload(() => {
  window.removeEventListener('keydown', onKey, true);
  host.remove();
});
