// Break Reminder: counts time in Steam across window reloads, not just the
// current page, and resets after a real absence.

const CHOICES = [30, 45, 60, 90];
const GAP_MS = 10 * 60 * 1000; // a gap this long means a new session
const TICK_MS = 15 * 1000;

const host = document.createElement('div');
host.setAttribute('data-stellar-plugin', 'break-reminder');
const root = host.attachShadow({ mode: 'open' });
const sheet = new CSSStyleSheet();
sheet.replaceSync(`
  :host { all: initial; }
  .toast { position: fixed; left: 50%; bottom: 16px; translate: -50% 0; z-index: 2147483645; display: none; width: min(320px, calc(100vw - 32px));
    padding: 14px 16px; border-radius: 10px; border: 1px solid rgb(205 238 255 / 0.12); border-left: 2px solid #7fdcc4;
    background: rgb(11 17 34 / 0.95); backdrop-filter: blur(12px); box-shadow: 0 18px 50px -20px rgb(0 0 0 / 0.8);
    font: 14px/1.45 system-ui, -apple-system, "Segoe UI", sans-serif; color: #a3adc2; }
  .toast.show { display: block; animation: in 260ms cubic-bezier(.16,1,.3,1); }
  @keyframes in { from { opacity: 0; transform: translateY(8px); } }
  @media (prefers-reduced-motion: reduce) { .toast.show { animation: none; } }
  strong { display: block; color: #eef3fb; font-weight: 500; margin-bottom: 2px; }
  .row { display: flex; gap: 6px; margin-top: 12px; align-items: center; }
  button { all: unset; cursor: pointer; padding: 6px 10px; border-radius: 6px; font-size: 13px; color: #eef3fb; border: 1px solid rgb(205 238 255 / 0.14); }
  button:hover, button:focus-visible { border-color: rgb(159 216 255 / 0.45); }
  button.quiet { border-color: transparent; color: #7a859e; margin-left: auto; font: 500 11px/1 ui-monospace, Menlo, Consolas, monospace; }
`);
root.adoptedStyleSheets = [sheet];
root.innerHTML = `
  <div class="toast" role="status" aria-live="polite">
    <strong class="headline"></strong>
    <span>Stretch, look at something far away, drink some water.</span>
    <div class="row">
      <button type="button" class="done">Done</button>
      <button type="button" class="snooze">Snooze 10 min</button>
      <button type="button" class="quiet interval" title="Change how often"></button>
    </div>
  </div>`;

const toast = root.querySelector('.toast');
const headline = root.querySelector('.headline');
const intervalBtn = root.querySelector('.interval');
let state = { intervalMin: 60, sessionStart: Date.now(), lastSeen: Date.now(), nextAt: null };

async function save() {
  await stellar.storage.set('state', state).catch(() => {});
}

function minutesIn() {
  return Math.round((Date.now() - state.sessionStart) / 60000);
}

function label() {
  intervalBtn.textContent = `every ${state.intervalMin}m`;
}

function show() {
  const m = minutesIn();
  headline.textContent = m >= 60 ? `${Math.floor(m / 60)}h ${m % 60}m in Steam. Time for a break?` : `${Math.max(1, m)} minutes in Steam. Time for a break?`;
  toast.classList.add('show');
}

function schedule(fromNow) {
  state.nextAt = Date.now() + fromNow;
  save();
}

function tick() {
  const now = Date.now();
  if (now - state.lastSeen > GAP_MS) {
    // Steam was closed, or the machine slept: start a fresh session.
    state.sessionStart = now;
    state.nextAt = now + state.intervalMin * 60000;
  }
  state.lastSeen = now;
  if (state.nextAt && now >= state.nextAt && !toast.classList.contains('show')) show();
  save();
}

root.querySelector('.done').addEventListener('click', () => { toast.classList.remove('show'); schedule(state.intervalMin * 60000); });
root.querySelector('.snooze').addEventListener('click', () => { toast.classList.remove('show'); schedule(10 * 60000); });
intervalBtn.addEventListener('click', () => {
  const i = CHOICES.indexOf(state.intervalMin);
  state.intervalMin = CHOICES[(i + 1) % CHOICES.length];
  label();
  schedule(state.intervalMin * 60000);
});

let timer = null;
(async () => {
  const stored = await stellar.storage.get('state').catch(() => null);
  if (stored && typeof stored === 'object') state = { ...state, ...stored };
  if (!state.nextAt) state.nextAt = state.sessionStart + state.intervalMin * 60000;
  label();
  document.body.append(host);
  tick();
  timer = setInterval(tick, Math.min(TICK_MS, Math.max(250, state.intervalMin * 60000 / 4)));
})();

stellar.onUnload(() => {
  clearInterval(timer);
  host.remove();
});
