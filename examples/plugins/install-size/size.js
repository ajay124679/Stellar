// Install Size: a Stellar example plugin.
//
// On a game's library page it shows how much disk space the game really
// uses, which is more than Steam's own figure: Steam doesn't count Workshop
// content or the shader cache. A small pill sits on the game's banner; hover
// it (or click to keep it open) for the breakdown.
//
// Everything comes from `stellar.steam.appSize`, which reads Steam's own
// library files on this machine (the "library" permission). Nothing is sent
// anywhere, and the plugin never sees a full path.
//
// It finds the banner by its image (Steam's `library_hero` art), not by
// Steam's class names, so it keeps working when Steam's layout changes; if
// there is no banner it sits under the window's top bar instead.

const host = document.createElement('div');
host.setAttribute('data-stellar-plugin', 'install-size');
// !important inline, so no theme's stylesheet can move or hide it.
for (const [k, v] of [['position', 'fixed'], ['top', '96px'], ['left', 'auto'], ['right', '24px'], ['z-index', '2147483644'], ['pointer-events', 'auto'], ['transform', 'none'], ['margin', '0']]) {
  host.style.setProperty(k, v, 'important');
}
host.hidden = true;
const root = host.attachShadow({ mode: 'open' });
root.innerHTML = `
  <style>
    :host { all: initial; }
    .wrap { position: relative; font: 500 12px/1.2 "Inter", "Geist", "Segoe UI", system-ui, sans-serif; }
    button {
      all: unset; cursor: default; display: flex; gap: 7px; align-items: center;
      padding: 5px 10px 5px 8px; border-radius: 999px;
      color: #eef3fb; background: rgb(8 12 22 / 0.62);
      border: 1px solid rgb(255 255 255 / 0.12);
      backdrop-filter: blur(14px) saturate(1.2);
      box-shadow: 0 4px 16px rgb(0 0 0 / 0.28);
      transition: background 140ms ease, border-color 140ms ease;
    }
    button:hover, .wrap.open button { background: rgb(8 12 22 / 0.8); border-color: rgb(255 255 255 / 0.22); }
    button:focus-visible { outline: 2px solid #9fd8ff; outline-offset: 2px; }
    svg { width: 13px; height: 13px; flex: none; opacity: 0.8; }
    .total { font-variant-numeric: tabular-nums; font-weight: 600; letter-spacing: 0.01em; }
    .drive { color: rgb(238 243 251 / 0.55); }
    .card {
      position: absolute; bottom: calc(100% + 8px); right: 0; min-width: 210px;
      padding: 10px 12px; border-radius: 10px;
      color: #d5dcea; background: rgb(8 12 22 / 0.92);
      border: 1px solid rgb(255 255 255 / 0.12);
      box-shadow: 0 12px 32px rgb(0 0 0 / 0.45);
      backdrop-filter: blur(14px);
      opacity: 0; transform: translateY(4px); pointer-events: none;
      transition: opacity 120ms ease, transform 120ms ease;
    }
    .wrap:hover .card, .wrap.open .card, .wrap:focus-within .card { opacity: 1; transform: none; }
    .card h2 { margin: 0 0 8px; font-size: 12px; font-weight: 600; color: #eef3fb; }
    dl { display: grid; grid-template-columns: 1fr auto; gap: 5px 16px; margin: 0; }
    dt { color: rgb(213 220 234 / 0.6); }
    dd { margin: 0; text-align: right; font-variant-numeric: tabular-nums; }
    @media (prefers-reduced-motion: reduce) { .card, button { transition: none; } }
  </style>
  <div class="wrap">
    <button type="button" aria-expanded="false" aria-describedby="card">
      <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
        <rect x="2" y="3" width="12" height="10" rx="2"/><path d="M2 9.5h12M5 11.25h.01"/>
      </svg>
      <span class="total"></span><span class="drive"></span>
    </button>
    <div class="card" id="card" role="tooltip">
      <h2></h2>
      <dl></dl>
    </div>
  </div>`;

const wrap = root.querySelector('.wrap');
const button = root.querySelector('button');
const total = root.querySelector('.total');
const drive = root.querySelector('.drive');
const title = root.querySelector('h2');
const rows = root.querySelector('dl');

/** Bytes as Steam shows them: binary units, one decimal place from GB up. */
const format = (bytes) => {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let n = bytes;
  let i = 0;
  while (n >= 1024 && i < units.length - 1) { n /= 1024; i += 1; }
  return `${n.toFixed(i >= 3 ? 1 : 0)} ${units[i]}`;
};

// ── Placement: the bottom-right corner of the game's banner ──────────────
const MARGIN = 16;
let frame = 0;
const banner = (appId) => {
  for (const el of document.querySelectorAll('img[src*="library_hero"]')) {
    if (el.getAttribute('src').includes(`/${appId}/`)) return el;
  }
  return null;
};
const place = () => {
  frame = 0;
  if (host.hidden || current === null) return;
  const w = host.offsetWidth;
  const h = host.offsetHeight;
  const hero = banner(current);
  const r = hero && hero.getBoundingClientRect();
  let x;
  let y;
  if (r && r.width > 0 && r.height > 0) {
    // Inside the banner's visible part, clear of the window's top bar.
    x = Math.min(r.right, innerWidth) - w - MARGIN;
    y = Math.max(Math.min(r.bottom, innerHeight) - h - MARGIN, 72);
  } else {
    x = innerWidth - w - 24;
    y = 96;
  }
  host.style.setProperty('left', `${Math.round(Math.max(x, 8))}px`, 'important');
  host.style.setProperty('right', 'auto', 'important');
  host.style.setProperty('top', `${Math.round(y)}px`, 'important');
};
const placeSoon = () => { if (!frame) frame = requestAnimationFrame(place); };
addEventListener('resize', placeSoon, { passive: true });
document.addEventListener('scroll', placeSoon, { capture: true, passive: true });
stellar.addCleanup(() => {
  removeEventListener('resize', placeSoon);
  document.removeEventListener('scroll', placeSoon, { capture: true });
  cancelAnimationFrame(frame);
});

// ── State ────────────────────────────────────────────────────────────────
let current = null; // the appId the pill is for (or is being fetched)

const close = () => { wrap.classList.remove('open'); button.setAttribute('aria-expanded', 'false'); };
const hide = () => { current = null; host.hidden = true; close(); };

const show = (size) => {
  total.textContent = format(size.totalBytes);
  drive.textContent = size.drive.endsWith(':') ? size.drive : '';
  title.textContent = size.name || size.folder;
  const parts = [
    ['Game', size.gameBytes],
    ['DLC', size.dlcBytes],
    ['Workshop', size.workshopBytes],
    ['Shader cache', size.shaderCacheBytes],
  ].filter(([, b], i) => i === 0 || b > 0);
  rows.replaceChildren(...parts.flatMap(([label, b]) => {
    const dt = document.createElement('dt');
    dt.textContent = label;
    const dd = document.createElement('dd');
    dd.textContent = format(b);
    return [dt, dd];
  }));
  button.setAttribute('aria-label', `${title.textContent}: ${format(size.totalBytes)} on disk`);
  close();
  host.hidden = false;
  place();
};

// Click pins the breakdown open; clicking anywhere else closes it.
button.addEventListener('click', (e) => {
  e.stopPropagation();
  const open = !wrap.classList.contains('open');
  wrap.classList.toggle('open', open);
  button.setAttribute('aria-expanded', String(open));
});
const outside = (e) => { if (!e.composedPath().includes(host)) close(); };
document.addEventListener('pointerdown', outside, true);
stellar.addCleanup(() => document.removeEventListener('pointerdown', outside, true));

stellar.onGamePageLoad(async ({ appId }) => {
  current = appId;
  host.hidden = true;
  try {
    const size = await stellar.steam.appSize(appId);
    if (current !== appId) return; // the user moved on while we were asking
    if (size) show(size); else hide(); // not installed: nothing to show
  } catch (e) {
    stellar.log.warn(`no size for app ${appId}: ${e.message}`);
    hide();
  }
});

stellar.onNavigate(({ url }) => {
  // Leaving the game page: anything that isn't this game's route hides it.
  if (current !== null && !new RegExp(`/${current}(?:[/?#]|$)`).test(url)) hide();
});

document.body.appendChild(host);
stellar.onUnload(() => host.remove());
