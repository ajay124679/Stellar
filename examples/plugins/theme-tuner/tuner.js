// Theme Tuner: live controls for themes that expose CSS custom properties.
//
// Themes stay pure CSS. They read variables with defaults
// (`opacity: var(--nebula-tint, 0.38)`) and this plugin only sets those
// variables on <html>. It knows which themes are active from the
// `data-stellar-themes` attribute and the `stellar:themechange` event.

const CONTROLS = [
  { theme: 'nebula', prop: '--nebula-tint', label: 'Nebula tint', min: 0, max: 0.8, step: 0.01, value: 0.5, fmt: (v) => `${Math.round(v * 100)}%` },
  { theme: 'noir', prop: '--noir-strength', label: 'Noir strength', min: 0, max: 1, step: 0.01, value: 1, fmt: (v) => `${Math.round(v * 100)}%` },
  { theme: 'snowfall', prop: '--snowfall-opacity', label: 'Snow density', min: 0, max: 1, step: 0.01, value: 0.7, fmt: (v) => (v < 0.02 ? 'off' : `${Math.round(v * 100)}%`) },  { theme: 'deep-space', prop: '--deep-space-stars', label: 'Star brightness', min: 0, max: 1, step: 0.01, value: 0.6, fmt: (v) => `${Math.round(v * 100)}%` },
  { theme: 'afterglow', prop: '--afterglow-light', label: 'Afterglow light', min: 0, max: 1, step: 0.01, value: 0.7, fmt: (v) => `${Math.round(v * 100)}%` },
  { theme: 'classic-xp', prop: '--classic-xp-dark', label: 'Classic XP style', min: 0, max: 1, step: 1, value: 0, fmt: (v) => (v >= 0.5 ? 'Dark' : 'Light') },
  { theme: 'aurora', prop: '--aurora-glow', label: 'Aurora glow', min: 0, max: 1, step: 0.01, value: 0.6, fmt: (v) => `${Math.round(v * 100)}%` },
  { theme: 'oled', prop: '--oled-art', label: 'Artwork brightness', min: 0.4, max: 1, step: 0.01, value: 0.88, fmt: (v) => `${Math.round(v * 100)}%` },
  { theme: 'synthwave', prop: '--synthwave-glow', label: 'Neon glow', min: 0, max: 1, step: 0.01, value: 0.5, fmt: (v) => `${Math.round(v * 100)}%` },
  { theme: 'sakura', prop: '--sakura-petals', label: 'Petal density', min: 0, max: 1, step: 0.01, value: 0.85, fmt: (v) => (v < 0.02 ? 'off' : `${Math.round(v * 100)}%`) },
];

const html = document.documentElement;
const host = document.createElement('div');
host.setAttribute('data-stellar-plugin', 'theme-tuner');
const root = host.attachShadow({ mode: 'open' });
const sheet = new CSSStyleSheet();
sheet.replaceSync(`
  :host { all: initial; }
  .panel { position: fixed; left: 16px; bottom: 16px; z-index: 2147483646; display: none; width: 280px; padding: 14px 16px 16px; border-radius: 12px;
    background: linear-gradient(180deg, rgb(17 26 46 / 0.96), rgb(11 17 34 / 0.97)); backdrop-filter: blur(14px);
    border: 1px solid rgb(205 238 255 / 0.12); box-shadow: 0 24px 60px -24px rgb(0 0 0 / 0.75);
    font: 13px/1.4 system-ui, -apple-system, "Segoe UI", sans-serif; color: #eef3fb; }
  .panel.open { display: block; animation: in 200ms cubic-bezier(.16,1,.3,1); }
  @keyframes in { from { opacity: 0; transform: translateY(6px); } }
  @media (prefers-reduced-motion: reduce) { .panel.open { animation: none; } }
  .eyebrow { font: 500 11px/1 ui-monospace, Menlo, Consolas, monospace; letter-spacing: .14em; text-transform: uppercase; color: #7a859e; margin-bottom: 12px; }
  .ctl { display: grid; grid-template-columns: 1fr auto; gap: 6px 10px; margin-top: 12px; }
  .ctl label { color: #a3adc2; }
  .ctl output { font: 500 12px/1.4 ui-monospace, Menlo, Consolas, monospace; color: #9fd8ff; }
  input[type=range] { grid-column: 1 / -1; width: 100%; accent-color: #9fd8ff; margin: 0; }
  .empty { color: #7a859e; }
  .reset { all: unset; cursor: pointer; margin-top: 14px; font: 500 11px/1 ui-monospace, Menlo, Consolas, monospace; color: #7a859e; letter-spacing: .08em; }
  .reset:hover, .reset:focus-visible { color: #eef3fb; }
`);
root.adoptedStyleSheets = [sheet];
root.innerHTML = `<div class="panel" role="dialog" aria-label="Theme tuner"><div class="eyebrow">Theme tuner</div><div class="body"></div><button type="button" class="reset">RESET</button></div>`;

const panel = root.querySelector('.panel');
const body = root.querySelector('.body');
let values = {};

const activeThemes = () => new Set((html.getAttribute('data-stellar-themes') || '').split(/\s+/).filter(Boolean));

function apply() {
  for (const c of CONTROLS) {
    if (c.prop in values) html.style.setProperty(c.prop, String(values[c.prop]));
    else html.style.removeProperty(c.prop);
  }
}

function render() {
  const active = activeThemes();
  const ctls = CONTROLS.filter((c) => active.has(c.theme));
  body.replaceChildren();
  if (!ctls.length) {
    const p = document.createElement('div');
    p.className = 'empty';
    p.textContent = 'Enable a tunable theme (Nebula, Noir, Snowfall, Deep Space, Afterglow, Classic XP, Aurora, OLED, Synthwave or Sakura) to tune it here.';
    body.append(p);
    return;
  }
  for (const c of ctls) {
    const id = `t-${c.theme}`;
    const v = c.prop in values ? values[c.prop] : c.value;
    const wrap = document.createElement('div');
    wrap.className = 'ctl';
    const label = document.createElement('label');
    label.htmlFor = id;
    label.textContent = c.label;
    const out = document.createElement('output');
    out.textContent = c.fmt(v);
    const input = document.createElement('input');
    Object.assign(input, { type: 'range', id, min: c.min, max: c.max, step: c.step, value: v });
    input.addEventListener('input', () => {
      values[c.prop] = Number(input.value);
      out.textContent = c.fmt(values[c.prop]);
      apply();
      save();
    });
    wrap.append(label, out, input);
    body.append(wrap);
  }
}

let saveTimer = null;
function save() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(() => stellar.storage.set('values', values).catch(() => {}), 250);
}

root.querySelector('.reset').addEventListener('click', () => {
  values = {};
  apply();
  render();
  stellar.storage.remove('values').catch(() => {});
});

const onKey = (e) => {
  if (e.altKey && !e.ctrlKey && !e.metaKey && e.code === 'KeyT') {
    e.preventDefault();
    e.stopPropagation();
    const open = !panel.classList.contains('open');
    if (open) render();
    panel.classList.toggle('open', open);
  }
};
const onThemes = () => { if (panel.classList.contains('open')) render(); };
window.addEventListener('keydown', onKey, true);
document.addEventListener('stellar:themechange', onThemes);

(async () => {
  const stored = await stellar.storage.get('values').catch(() => null);
  if (stored && typeof stored === 'object') values = stored;
  apply();
  document.body.append(host);
})();

stellar.onUnload(() => {
  window.removeEventListener('keydown', onKey, true);
  document.removeEventListener('stellar:themechange', onThemes);
  for (const c of CONTROLS) html.style.removeProperty(c.prop);
  host.remove();
});
