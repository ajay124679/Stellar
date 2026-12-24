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
// The pill is `stellar.ui.pill`: it takes the theme's colours, lines up with
// other plugins' pills, and finds the banner by its image, not by Steam's
// class names, so it keeps working when Steam's layout changes.

const pill = stellar.ui.pill({
  label: 'Size on disk',
  order: 10,
  icon: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
    <rect x="2" y="3" width="12" height="10" rx="2"/><path d="M2 9.5h12M5 11.25h.01"/></svg>`,
});
pill.card.innerHTML = '<h2></h2><dl></dl>';
const title = pill.card.querySelector('h2');
const rows = pill.card.querySelector('dl');

/** Bytes as Steam shows them: binary units, one decimal place from GB up. */
const format = (bytes) => {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let n = bytes;
  let i = 0;
  while (n >= 1024 && i < units.length - 1) { n /= 1024; i += 1; }
  return `${n.toFixed(i >= 3 ? 1 : 0)} ${units[i]}`;
};

let current = null; // the game being shown or asked about

const show = (size) => {
  pill.text(format(size.totalBytes), size.drive.endsWith(':') ? size.drive : '');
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
  pill.show();
};

// Leaving a game's page hides the pill by itself.
stellar.onNavigate(() => { current = null; });
stellar.onGamePageLoad(async ({ appId }) => {
  current = appId;
  try {
    const size = await stellar.steam.appSize(appId);
    if (current !== appId) return; // the user moved on while we were asking
    if (size) show(size); else pill.hide(); // not installed: nothing to show
  } catch (e) {
    stellar.log.warn(`no size for app ${appId}: ${e.message}`);
  }
});
