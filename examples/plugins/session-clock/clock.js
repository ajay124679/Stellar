// Session Clock: a Stellar example plugin.
//
// It shows the SDK's main pieces: lifecycle hooks, host storage, cleanup on
// unload, and DOM work that doesn't depend on Steam's class names. The clock
// lives in its own shadow root, so Steam's CSS and this plugin's CSS can't
// interfere with each other.

const host = document.createElement('div');
host.setAttribute('data-stellar-plugin', 'session-clock');
host.style.cssText = 'position:fixed;right:14px;bottom:12px;z-index:2147483645;pointer-events:auto';
const root = host.attachShadow({ mode: 'closed' });
root.innerHTML = `
  <style>
    :host { all: initial; }
    button {
      all: unset; cursor: pointer; display: flex; gap: 8px; align-items: baseline;
      padding: 5px 10px; border-radius: 6px;
      font: 500 12px/1 ui-monospace, "Geist Mono", Menlo, Consolas, monospace;
      color: #cdeeff; background: rgb(11 17 34 / 0.72);
      border: 1px solid rgb(205 238 255 / 0.12);
      backdrop-filter: blur(12px);
      transition: border-color 160ms cubic-bezier(.33,1,.68,1);
    }
    button:hover, button:focus-visible { border-color: rgb(159 216 255 / 0.42); }
    .up { color: #7a859e; font-size: 11px; }
  </style>
  <button type="button" title="Click to switch 12/24-hour time"><span class="time"></span><span class="up"></span></button>`;

const button = root.querySelector('button');
const time = root.querySelector('.time');
const up = root.querySelector('.up');
const opened = Date.now();
let hour12 = false;

const render = () => {
  const now = new Date();
  time.textContent = now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12 });
  const mins = Math.floor((Date.now() - opened) / 60000);
  up.textContent = mins < 60 ? `${mins}m` : `${Math.floor(mins / 60)}h ${mins % 60}m`;
};

button.addEventListener('click', async () => {
  hour12 = !hour12;
  render();
  await stellar.storage.set('hour12', hour12);
});

(async () => {
  hour12 = (await stellar.storage.get('hour12')) === true;
  render();
})();

document.body.appendChild(host);
const timer = setInterval(render, 15000);
render();

stellar.onGamePageLoad(({ appId }) => stellar.log.info(`viewing app ${appId}`));
stellar.onUnload(() => {
  clearInterval(timer);
  host.remove();
});
