// Quick CSS: the user's own tweaks, over whichever theme is on. Everything
// typed is saved to a plain file (quick.css, quick-web.css) and is in Steam a
// moment later.

import * as api from './api.js';
import * as motion from './motion.js';
import { h, mount } from './dom.js';
import { editor, check } from './editor.js';

const AREAS = {
  steam: { label: 'Steam', file: 'quick.css', where: 'Steam’s own windows: the library, friends, settings and menus.' },
  web: { label: 'Store & Community', file: 'quick-web.css', where: 'The Store and Community pages Steam shows.' },
};

// Starting points that work on their own. The Steam ones use class names
// from Steam's own code, which Stellar makes available (see docs/QUICK-CSS.md).
const STARTERS = {
  steam: [
    ['Change the font', '/* Any font installed on this PC */\nbody, button, input {\n  font-family: "Segoe UI Variable", "Segoe UI", sans-serif !important;\n}'],
    ['Hide What’s New', '/* The news shelf at the top of the library */\n.LibraryHomeWhatsNew {\n  display: none !important;\n}'],
    ['Round the covers', '/* Game covers in the library */\n.LibraryItemBox {\n  border-radius: 12px;\n}'],
  ],
  web: [
    ['Hide the footer', '/* The links at the bottom of Store pages */\n#footer {\n  display: none !important;\n}'],
    ['Change the font', '/* Any font installed on this PC */\nbody, button, input {\n  font-family: "Segoe UI Variable", "Segoe UI", sans-serif !important;\n}'],
  ],
};

const SAVE_AFTER = 180;
// While a { or a comment is still open, the rest of the file would drop out
// of Steam for a moment; give it time to be closed.
const SAVE_OPEN_AFTER = 2500;

// The most a browser sends for a page that has closed is 64 KB.
const KEEPALIVE = 20000;

export function quickCss({ toast, getState }) {
  let area = 'steam';
  const loaded = { steam: false, web: false };
  const failed = { steam: null, web: null };
  let loading = false;
  let edits = 0;                        // counts them, to spot an answer that's out of date
  let rev = null;                       // the files' state as last seen here
  const text = { steam: '', web: '' };
  const pending = { steam: false, web: false };
  let timer = 0, saving = null;
  let problem = null;
  let root = null;                      // the view's parts, once built
  const ed = editor({ label: 'Quick CSS for Steam', describedby: 'qc-help', onChange: edited, onSave: () => flush(true) });

  const dirty = () => pending.steam || pending.web;

  async function load() {
    if (loading) return;
    loading = true;
    const asked = edits;
    const now = getState().host.quick;
    await Promise.all(Object.keys(AREAS).map(async (a) => {
      try {
        const got = await api.getQuick(a);
        // Typed something since? Then what's here is newer.
        if (edits !== asked) return;
        loaded[a] = true;
        failed[a] = null;
        rev = got.rev;
        if (text[a] === got.css) return;
        text[a] = got.css;
        if (a === area) { ed.set(got.css); inspect(); }
      } catch (e) {
        // A file that can't be read is never written over.
        loaded[a] = false;
        failed[a] = e.message;
        if (now) rev = now.rev;
      }
    }));
    loading = false;
    status();
  }

  function inspect() {
    problem = check(text[area]);
    ed.mark(problem ? problem.line : 0);
  }

  function edited(value) {
    if (!loaded[area]) return;
    edits++;
    text[area] = value;
    pending[area] = true;
    inspect();
    status();
    clearTimeout(timer);
    timer = setTimeout(() => flush(), problem && /never closed|closing quote|no \{ \} yet/.test(problem.message) ? SAVE_OPEN_AFTER : SAVE_AFTER);
  }

  /** Save what's pending, one request at a time so the last one wins. */
  async function flush(asked = false) {
    clearTimeout(timer);
    if (saving) { await saving; if (dirty()) return flush(asked); return undefined; }
    const which = Object.keys(pending).filter((a) => pending[a]);
    if (!which.length) { if (asked) toast('Saved. Quick CSS saves as you type', 'ok'); return undefined; }
    saving = (async () => {
      for (const a of which) {
        pending[a] = false;
        try { rev = (await api.putQuick(a, text[a])).rev; failed[a] = null; } catch (e) { pending[a] = true; failed[a] = e.message; }
      }
    })();
    status();
    await saving;
    saving = null;
    status();
    if (dirty()) timer = setTimeout(() => flush(), 3000);
    else if (asked) toast('Saved', 'ok');
    return undefined;
  }

  // Leaving with something typed a moment ago: send it off with the page.
  window.addEventListener('pagehide', () => {
    for (const a of Object.keys(pending)) if (pending[a]) api.putQuick(a, text[a], text[a].length < KEEPALIVE).catch(() => {});
  });
  // A browser won't send that much on the way out: ask to stay a moment.
  window.addEventListener('beforeunload', (e) => {
    if (Object.keys(pending).some((a) => pending[a] && text[a].length >= KEEPALIVE)) { flush(); e.preventDefault(); }
  });

  function choose(a) {
    if (a === area) return;
    flush();
    area = a;
    ed.area.setAttribute('aria-label', a === 'steam' ? 'Quick CSS for Steam' : 'Quick CSS for the Store and Community');
    ed.set(text[a]);
    ed.area.scrollTop = 0;
    inspect();
    frame();
  }

  async function toggle(el) {
    if (el.getAttribute('aria-busy') === 'true') return;
    const on = el.getAttribute('aria-checked') !== 'true';
    motion.press(el);
    el.setAttribute('aria-checked', String(on));
    motion.knob(el, on);
    el.setAttribute('aria-busy', 'true');
    try {
      await flush();
      await api.post(`/settings/quick-css/${on ? 'on' : 'off'}`);
      toast(on ? 'Quick CSS is on' : 'Quick CSS is off. What you wrote is kept', 'ok');
    } catch (e) {
      el.setAttribute('aria-checked', String(!on));
      motion.knob(el, !on);
      toast(e.message, 'error');
    }
    el.removeAttribute('aria-busy');
  }

  /** The parts that depend on which file is open. */
  function frame() {
    for (const b of root.tabs.querySelectorAll('button')) {
      const on = b.dataset.key === area;
      b.setAttribute('aria-pressed', String(on));
      if (on) motion.thumb(root.tabs.querySelector('.thumb'), b, {});
    }
    root.where.textContent = AREAS[area].where;
    mount(root.starters, h('span', { class: 'qc-starters-label' }, 'Start with'),
      STARTERS[area].map(([label, css]) => h('button', { type: 'button', class: 'btn btn-sm', onclick: () => { if (loaded[area]) ed.append(css); } }, label)));
    status();
  }

  function status() {
    if (!root) return;
    const s = getState();
    const quick = s && s.host.quick;
    const on = !quick || quick.on;
    const linked = s && s.status.phase.state === 'connected';
    ed.area.readOnly = !loaded[area];
    for (const b of root.starters.querySelectorAll('button')) b.disabled = !loaded[area];
    const bad = failed[area];
    let tone = 'ok', line;
    if (bad) { tone = 'bad'; line = loaded[area] ? `Couldn’t save: ${bad}. Trying again.` : `Couldn’t open ${AREAS[area].file}: ${bad}.`; }
    else if (!loaded[area]) { tone = 'idle'; line = 'Opening…'; }
    else if (problem) { tone = 'warn'; line = null; }
    else if (!text[area].trim()) { tone = 'idle'; line = 'Empty. Write a rule, or start with one of these.'; }
    else if (!on) { tone = 'idle'; line = 'Saved, but Quick CSS is off.'; }
    else if (dirty() || saving) { tone = 'idle'; line = 'Saving…'; }
    else line = linked ? 'Saved, and on in Steam.' : 'Saved. Steam gets it when it’s open.';
    const key = [tone, line, problem && problem.line, problem && problem.message].join('|');
    if (root.statusKey !== key) {
      root.statusKey = key;
      root.status.dataset.tone = tone;
      mount(root.status, line || [
        h('button', { type: 'button', class: 'qc-line', onclick: () => ed.goTo(problem.line) }, `Line ${problem.line}`),
        h('span', {}, `${problem.message}.`)]);
    }
    if (root.sw.getAttribute('aria-busy') !== 'true' && root.sw.getAttribute('aria-checked') !== String(on)) {
      root.sw.setAttribute('aria-checked', String(on));
      motion.knob(root.sw, on);
    }
  }

  return {
    /** Draw the view once; later calls only refresh what changed. */
    render(el) {
      const s = getState();
      if (!root || !el.contains(ed.el)) {
        root = {
          tabs: h('div', { class: 'segmented', role: 'group', 'aria-label': 'Which pages' }, h('span', { class: 'thumb', 'aria-hidden': 'true' }),
            Object.entries(AREAS).map(([a, { label }]) => h('button', { type: 'button', 'data-key': a, 'aria-pressed': String(a === area), onclick: () => choose(a) }, label))),
          sw: h('button', { class: 'switch', id: 'qc-on', role: 'switch', 'aria-checked': String(!s.host.quick || s.host.quick.on), 'aria-labelledby': 'qc-on-label', onclick: (e) => toggle(e.currentTarget) }, h('span', { class: 'knob' })),
          where: h('p', { class: 'qc-where' }),
          status: h('div', { class: 'qc-status', role: 'status' }),
          starters: h('div', { class: 'qc-starters' }),
        };
        mount(el,
          h('p', { class: 'eyebrow reveal' }, 'Your own CSS'),
          h('h1', { class: 'title reveal', id: 'h-css' }, 'Quick CSS'),
          h('p', { class: 'lede reveal' }, 'Small changes of your own, on top of whichever theme is on. Steam follows as you type.'),
          h('div', { class: 'qc-bar reveal' }, root.tabs, root.where,
            h('div', { class: 'qc-switch' }, h('span', { id: 'qc-on-label' }, 'Use Quick CSS'), root.sw)),
          h('div', { class: 'reveal' }, ed.el),
          h('div', { class: 'qc-foot reveal' }, root.status, root.starters),
          h('p', { class: 'qc-help', id: 'qc-help' }, 'Tab indents; press Esc, then Tab to leave the editor. If a rule ever hides something you need, switch Quick CSS off here: this window isn’t affected by it.'));
        frame();
        motion.thumb(root.tabs.querySelector('.thumb'), root.tabs.querySelector('[aria-pressed="true"]'), { instant: true });
      }
      // Edited somewhere else (the file itself, another window)?
      const now = s.host.quick && s.host.quick.rev;
      if ((!loaded[area] && !failed[area]) || (now && now !== rev && !dirty() && !saving)) load();
      status();
    },
    leave() { if (dirty()) flush(); },
    /** Save what's left, before the window closes. */
    async finish() { if (dirty() || saving) await flush(); },
  };
}
