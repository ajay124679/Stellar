// Install Size: a Stellar example plugin.
//
// On a game's library page it shows a small chip with the space the game
// really uses, which is more than Steam's own figure: Steam doesn't count
// Workshop content or the shader cache. Hover for the breakdown; click to
// open the install folder.
//
// Everything comes from `stellar.steam`, which reads Steam's own library
// files on this machine (the "library" permission). Nothing is sent
// anywhere, and the plugin never sees a full path.
//
// The chip is fixed to the window, below Steam's title bar and top
// navigation (so it never covers the window controls), where it sits on the
// game's banner. It doesn't depend on Steam's class names, so it keeps
// working when Steam's layout changes.

const host = document.createElement('div');
host.setAttribute('data-stellar-plugin', 'install-size');
host.style.cssText = 'position:fixed;top:96px;right:24px;z-index:2147483644;pointer-events:auto';
host.hidden = true;
const root = host.attachShadow({ mode: 'open' });
root.innerHTML = `
  <style>
    :host { all: initial; }
    .wrap { position: relative; font: 500 12px/1.2 "Geist", "Segoe UI", system-ui, sans-serif; }
    button {
      all: unset; cursor: pointer; display: flex; gap: 8px; align-items: center;
      padding: 6px 11px; border-radius: 999px;
      color: #e8f2ff; background: rgb(11 17 34 / 0.78);
      border: 1px solid rgb(205 238 255 / 0.14);
      backdrop-filter: blur(12px);
      box-shadow: 0 6px 20px rgb(0 0 0 / 0.35);
      transition: border-color 160ms cubic-bezier(.33,1,.68,1);
    }
    button:hover, button:focus-visible { border-color: rgb(159 216 255 / 0.5); }
    button:focus-visible { outline: 2px solid #9fd8ff; outline-offset: 2px; }
    svg { width: 14px; height: 14px; flex: none; color: #9fd8ff; }
    .total { font-variant-numeric: tabular-nums; font-weight: 600; }
    .drive { color: #8d9ab5; }
    .card {
      position: absolute; top: calc(100% + 8px); right: 0; min-width: 220px;
      padding: 10px 12px; border-radius: 10px;
      color: #cfdcf2; background: rgb(11 17 34 / 0.94);
      border: 1px solid rgb(205 238 255 / 0.14);
      box-shadow: 0 12px 32px rgb(0 0 0 / 0.45);
      opacity: 0; transform: translateY(-4px); pointer-events: none;
      transition: opacity 140ms ease, transform 140ms ease;
    }
    .wrap:hover .card, .wrap:focus-within .card { opacity: 1; transform: none; }
    .card h2 { margin: 0 0 8px; font-size: 12px; font-weight: 600; color: #e8f2ff; }
    dl { display: grid; grid-template-columns: 1fr auto; gap: 5px 16px; margin: 0; }
    dt { color: #8d9ab5; }
    dd { margin: 0; text-align: right; font-variant-numeric: tabular-nums; }
    .hint { margin: 9px 0 0; color: #6f7b94; font-size: 11px; }
    @media (prefers-reduced-motion: reduce) { .card, button { transition: none; } }
  </style>
  <div class="wrap">
    <button type="button" aria-describedby="card">
      <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
        <rect x="2" y="3" width="12" height="10" rx="2"/><path d="M2 9.5h12M5 11.25h.01"/>
      </svg>
      <span class="total"></span><span class="drive"></span>
    </button>
    <div class="card" id="card" role="tooltip">
      <h2></h2>
      <dl></dl>
      <p class="hint">Click to open the install folder</p>
    </div>
  </div>`;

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

let current = null; // the appId the chip is showing, or is being fetched
let shown = null;

const hide = () => { current = null; shown = null; host.hidden = true; };

const show = (size) => {
  shown = size;
  total.textContent = format(size.totalBytes);
  drive.textContent = size.drive.endsWith(':') ? `on ${size.drive}` : '';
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
  button.setAttribute('aria-label', `${title.textContent}: ${format(size.totalBytes)} on disk. Open the install folder`);
  host.hidden = false;
};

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
  // Leaving the game page: anything that isn't a game route hides the chip.
  if (current !== null && !new RegExp(`/${current}(?:[/?#]|$)`).test(url)) hide();
});

button.addEventListener('click', async () => {
  if (!shown) return;
  try {
    const opened = await stellar.steam.openInstallFolder(shown.appId);
    if (!opened) stellar.log.warn(`could not find the install folder for ${shown.name}`);
  } catch (e) {
    stellar.log.warn(e.message);
  }
});

document.body.appendChild(host);
stellar.onUnload(() => host.remove());
