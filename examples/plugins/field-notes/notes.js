// Field Notes: a notes panel that follows you between game pages.

const MAX_CHARS = 20000;
const host = document.createElement('div');
host.setAttribute('data-stellar-plugin', 'field-notes');
const root = host.attachShadow({ mode: 'open' });
const sheet = new CSSStyleSheet();
sheet.replaceSync(`
  :host { all: initial; }
  aside { position: fixed; top: 64px; right: 16px; bottom: 56px; width: min(340px, calc(100vw - 32px)); z-index: 2147483646;
    display: none; flex-direction: column; border-radius: 12px; overflow: hidden;
    background: linear-gradient(180deg, rgb(17 26 46 / 0.96), rgb(11 17 34 / 0.97)); backdrop-filter: blur(14px);
    border: 1px solid rgb(205 238 255 / 0.12); box-shadow: 0 24px 60px -24px rgb(0 0 0 / 0.75);
    font: 14px/1.5 system-ui, -apple-system, "Segoe UI", sans-serif; color: #eef3fb; }
  aside.open { display: flex; animation: in 220ms cubic-bezier(.16,1,.3,1); }
  @keyframes in { from { opacity: 0; transform: translateX(10px); } }
  @media (prefers-reduced-motion: reduce) { aside.open { animation: none; } }
  header { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; padding: 14px 16px 10px; border-bottom: 1px solid rgb(205 238 255 / 0.08); }
  .eyebrow { font: 500 11px/1 ui-monospace, Menlo, Consolas, monospace; letter-spacing: .14em; text-transform: uppercase; color: #7a859e; }
  h2 { margin: 6px 0 0; font-size: 16px; font-weight: 500; }
  button { all: unset; cursor: pointer; color: #7a859e; font: 500 11px/1 ui-monospace, Menlo, Consolas, monospace; letter-spacing: .08em; padding: 6px; border-radius: 6px; }
  button:hover, button:focus-visible { color: #eef3fb; background: rgb(205 238 255 / 0.06); }
  textarea { all: unset; flex: 1; padding: 14px 16px; white-space: pre-wrap; overflow-wrap: anywhere; overflow: auto; color: #eef3fb; caret-color: #9fd8ff; font: inherit; }
  textarea::placeholder { color: #7a859e; }
  footer { display: flex; justify-content: space-between; padding: 8px 16px; border-top: 1px solid rgb(205 238 255 / 0.08); font: 11px/1.4 ui-monospace, Menlo, Consolas, monospace; color: #7a859e; }
  .saved { transition: color 300ms; }
  .saved.fresh { color: #7fdcc4; }
`);
root.adoptedStyleSheets = [sheet];
root.innerHTML = `
  <aside role="complementary" aria-label="Field notes">
    <header><div><div class="eyebrow">Field notes</div><h2 class="title">General</h2></div><button type="button" class="close" aria-label="Close notes">ESC</button></header>
    <textarea placeholder="Codes, builds, to-dos, anything. Saved as you type." spellcheck="true"></textarea>
    <footer><span class="count">0</span><span class="saved">saved</span></footer>
  </aside>`;

const panel = root.querySelector('aside');
const title = root.querySelector('.title');
const area = root.querySelector('textarea');
const count = root.querySelector('.count');
const saved = root.querySelector('.saved');
let context = { key: 'notes:general', label: 'General' };
let timer = null;
let dirty = false;

const keyFor = (appId) => (appId ? { key: `notes:app:${appId}`, label: `App ${appId}` } : { key: 'notes:general', label: 'General' });

let loadSeq = 0;
async function load(ctx) {
  const seq = ++loadSeq;
  await flush();
  // Switch context only with an empty, read-only editor, so nothing typed
  // during the load can be saved under the wrong page or overwritten.
  context = ctx;
  title.textContent = ctx.label;
  area.value = '';
  area.readOnly = true;
  const text = await stellar.storage.get(ctx.key).catch(() => null);
  if (seq !== loadSeq) return; // a newer navigation won
  area.value = typeof text === 'string' ? text : '';
  area.readOnly = false;
  count.textContent = `${area.value.length} chars`;
}

async function flush() {
  if (!dirty) return;
  clearTimeout(timer);
  dirty = false;
  const value = area.value.slice(0, MAX_CHARS);
  try {
    if (value) await stellar.storage.set(context.key, value);
    else await stellar.storage.remove(context.key);
    saved.textContent = 'saved';
    saved.classList.add('fresh');
    setTimeout(() => saved.classList.remove('fresh'), 900);
  } catch (e) {
    saved.textContent = 'not saved';
    stellar.log.error('could not save notes:', e.message);
  }
}

area.addEventListener('input', () => {
  dirty = true;
  saved.textContent = 'editing…';
  count.textContent = `${area.value.length} chars${area.value.length > MAX_CHARS ? ' (over limit)' : ''}`;
  clearTimeout(timer);
  timer = setTimeout(flush, 400);
});
area.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') toggle(false);
  e.stopPropagation(); // typing in notes must not trigger Steam shortcuts
});
root.querySelector('.close').addEventListener('click', () => toggle(false));

function toggle(force) {
  const open = force ?? !panel.classList.contains('open');
  panel.classList.toggle('open', open);
  if (open) area.focus();
  else flush();
}

const onKey = (e) => {
  if (e.altKey && !e.ctrlKey && !e.metaKey && e.code === 'KeyN') {
    e.preventDefault();
    e.stopPropagation();
    toggle();
  }
};
window.addEventListener('keydown', onKey, true);

stellar.onGamePageLoad(({ appId }) => load(keyFor(appId)));
stellar.onNavigate(({ url }) => {
  if (!/\/app\/\d+/.test(url) && context.key !== 'notes:general') load(keyFor(null));
});

document.body.append(host);
load(context);

stellar.onUnload(() => {
  flush();
  window.removeEventListener('keydown', onKey, true);
  host.remove();
});
