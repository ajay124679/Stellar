// A small CSS editor: a plain <textarea> (so undo, IME, spell-off, selection
// and screen readers all work) over a painted copy of the same text, with
// line numbers and a check for the mistakes CSS swallows silently.

import { h, mount } from './dom.js';

// Painting is per keystroke; beyond this it stays plain text.
const PAINT_MAX = 60000;

const TOKEN = /(\/\*[\s\S]*?(?:\*\/|$))|("(?:\\[\s\S]|[^"\\\n])*(?:"|$|(?=\n))|'(?:\\[\s\S]|[^'\\\n])*(?:'|$|(?=\n)))|(@[\w-]+)|([{}();:,])|(--[\w-]+|[.#]?-?[A-Za-z_][\w-]*|#[0-9a-fA-F]+)|([-+]?(?:\d+\.?\d*|\.\d+)(?:%|[a-zA-Z]+)?)|(\s+)|([\s\S])/g;

/** Split CSS into [class, text] pieces for painting. */
export function paint(css) {
  const out = [];
  const stack = [];        // for each open block: does it hold declarations?
  let value = false;       // after a property's colon
  let paren = 0;
  const holds = () => stack.length > 0;
  for (const m of css.matchAll(TOKEN)) {
    const [t, comment, string, at, punct, word, number] = m;
    let c = '';
    if (comment) c = 'com';
    else if (string) c = 'str';
    else if (at) { c = 'at'; value = false; }
    else if (punct) {
      c = 'pun';
      if (t === '(') paren++;
      else if (t === ')') paren = Math.max(0, paren - 1);
      else if (t === '{') { stack.push(1); value = false; paren = 0; } else if (t === '}') { stack.pop(); value = false; paren = 0; } else if (t === ';') value = false;
      else if (t === ':' && holds() && !paren) value = isDeclaration(css, m.index);
    } else if (word) {
      if (value) c = t[0] === '#' ? 'num' : t.startsWith('--') ? 'var' : 'val';
      else if (holds() && nextIsColon(css, m.index + t.length) && isDeclaration(css, m.index + t.length)) c = t.startsWith('--') ? 'var' : 'prop';
      else c = 'sel';
    } else if (number) c = 'num';
    out.push([c, t]);
  }
  return out;
}

const nextIsColon = (css, i) => /^\s*:/.test(css.slice(i, i + 40));
/** `a: b;` or `a:hover {`? Whichever of ; } { comes first says. */
function isDeclaration(css, i) {
  const rest = /[;{}]/.exec(css.slice(i));
  return !rest || rest[0] !== '{';
}

/** Blank out comments and strings, keeping every position and line. */
function strip(css) {
  let open = null;
  const text = css.replace(/\/\*[\s\S]*?(\*\/|$)|"(?:\\[\s\S]|[^"\\\n])*("|$|(?=\n))|'(?:\\[\s\S]|[^'\\\n])*('|$|(?=\n))/g, (m, com, dq, sq, at) => {
    if (m.startsWith('/*')) { if (!com) open ||= { at, message: 'This comment is never closed with */' }; return m.replace(/[^\n]/g, ' '); }
    if (!(dq || sq)) open ||= { at, message: 'This text is missing its closing quote' };
    return '"' + m.slice(1).replace(/[^\n]/g, '_');
  });
  return { text, open };
}

const lineAt = (css, i) => css.slice(0, i).split('\n').length;
// Rules whose blocks hold ordinary rules; other @-blocks have names of their own.
const GROUPS = /^@(media|supports|container|layer|scope|starting-style)\b/i;

/**
 * The first mistake in the CSS, or null: { line, message }. Browsers skip
 * what they can't read without a word, so this is how a typo gets noticed.
 */
export function check(css, supports = (p, v) => CSS.supports(p, v)) {
  const { text, open } = strip(css);
  const bad = (at, message) => ({ line: lineAt(css, at), message });
  if (open) return bad(open.at, open.message);
  const stack = [];
  let from = 0, first = null, paren = 0;
  const declaration = (end) => {
    const src = text.slice(from, end);
    const at = from + src.length - src.trimStart().length;
    const d = src.trim();
    if (!d || first) return;
    const top = stack[stack.length - 1];
    if (!top) { first = bad(at, `“${short(css.slice(at, end))}” isn't inside a rule`); return; }
    if (!top.styles || d.startsWith('@')) return;
    const m = /^(--[\w-]+|-?[A-Za-z][\w-]*)\s*:([\s\S]*)$/.exec(d);
    if (!m) { first = bad(at, d.includes(':') ? `“${short(css.slice(at, end))}” isn't a property: value pair` : `“${short(css.slice(at, end))}” needs a colon and a value`); return; }
    const [, prop, raw] = m;
    // Newer or vendor names: this browser and Steam's needn't agree on them.
    if (prop.startsWith('-')) return;
    const value = css.slice(at + d.indexOf(':') + 1, at + d.length).replace(/\/\*[\s\S]*?\*\//g, '').replace(/!\s*important\s*$/i, '').trim();
    if (!raw.trim()) first = bad(at, `“${prop}” has no value`);
    else if (!supports(prop, 'inherit')) first = bad(at, `“${prop}” isn't a CSS property`);
    else if (/\n\s*[\w-]+\s*:/.test(raw)) first = bad(at, `“${prop}” is missing the ; at its end`);
    else if (!supports(prop, value)) first = bad(at, `“${short(value)}” isn't a value for ${prop}`);
  };
  for (let i = 0; i < text.length && !first; i++) {
    const c = text[i];
    if (c === '(' || c === '[') paren++;
    else if (c === ')' || c === ']') paren = Math.max(0, paren - 1);
    else if (c === '{') {
      const head = text.slice(from, i).trim();
      const parent = stack[stack.length - 1];
      const styles = head.startsWith('@') ? GROUPS.test(head) && !!parent && parent.styles : !parent || parent.styles || parent.group;
      if (!head) first = bad(i, 'This { has nothing in front of it');
      // `--x: { … }` holds whatever it likes.
      const raw = /^--[\w-]+\s*:$/.test(head);
      stack.push({ at: i, styles: styles && !raw, group: !raw && ( GROUPS.test(head) || /^@keyframes|^@-webkit-keyframes/i.test(head)) });
      from = i + 1; paren = 0;
    } else if (c === '}') {
      if (!stack.length) { first = bad(i, 'There is one } too many here'); break; }
      declaration(i);
      stack.pop();
      from = i + 1; paren = 0;
    } else if (c === ';' && !paren) {
      if (!stack.length && text.slice(from, i).trim().startsWith('@')) { from = i + 1; continue; }
      declaration(i);
      from = i + 1;
    }
  }
  if (first) return first;
  if (stack.length) return bad(stack[stack.length - 1].at, 'This { is never closed with }');
  if (text.slice(from).trim()) { const s = text.slice(from); return bad(from + s.length - s.trimStart().length, 'This rule has no { } yet'); }
  return null;
}

const short = (s) => { const one = s.replace(/\s+/g, ' ').trim(); return one.length > 40 ? one.slice(0, 38) + '…' : one; };

/**
 * Build the editor. `onChange(text)` runs on every edit, `onSave()` on
 * Ctrl+S. Returns { el, get, set, focus, insert }.
 */
export function editor({ label, describedby, onChange, onSave }) {
  const gutter = h('div', { class: 'qc-gutter', 'aria-hidden': 'true' });
  const code = h('pre', { class: 'qc-paint', 'aria-hidden': 'true' });
  const area = h('textarea', { class: 'qc-area', 'aria-label': label, 'aria-describedby': describedby, spellcheck: 'false', autocomplete: 'off', autocapitalize: 'off', wrap: 'off', 'data-lenis-prevent': '' });
  const el = h('div', { class: 'qc-editor' }, gutter, h('div', { class: 'qc-code' }, code, area));
  let lines = 0, badLine = 0;

  const scroll = () => {
    code.style.transform = `translate(${-area.scrollLeft}px, ${-area.scrollTop}px)`;
    gutter.scrollTop = area.scrollTop;
  };
  const redraw = () => {
    const css = area.value;
    // A trailing newline needs something after it to have height.
    if (css.length > PAINT_MAX) mount(code, css + '\n');
    else mount(code, paint(css).map(([c, t]) => (c ? h('span', { class: 'qc-' + c }, t) : t)), '\n');
    const n = css.split('\n').length;
    if (n !== lines) {
      lines = n;
      mount(gutter, Array.from({ length: n }, (_, i) => h('div', {}, String(i + 1))));
      badLine = 0;
    }
    scroll();
  };
  const changed = () => { redraw(); onChange(area.value); };

  // Through execCommand, so Ctrl+Z undoes these like typed text.
  const type = (text) => {
    if (text ? !document.execCommand('insertText', false, text) : !document.execCommand('delete')) {
      area.setRangeText(text, area.selectionStart, area.selectionEnd, 'end');
      changed();
    }
  };
  const lineStart = (i) => area.value.lastIndexOf('\n', i - 1) + 1;
  let leaving = false;   // Escape, then Tab, moves on: never a keyboard trap
  area.addEventListener('keydown', (e) => {
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === 's') { e.preventDefault(); onSave(); return; }
    if (e.key === 'Escape') { leaving = true; return; }
    if (e.isComposing || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === 'Tab') {
      if (leaving) return;
      e.preventDefault();
      const { selectionStart: a, selectionEnd: b, value } = area;
      if (!e.shiftKey && a === b) { type('  '); return; }
      const start = lineStart(a);
      const block = value.slice(start, b);
      const moved = e.shiftKey ? block.replace(/^ {1,2}|^\t/gm, '') : block.replace(/^(?=.)/gm, '  ');
      if (moved === block) return;
      area.setSelectionRange(start, b);
      type(moved);
      area.setSelectionRange(a === b ? Math.max(start, a + moved.length - block.length) : start, start + moved.length);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const { selectionStart: a, selectionEnd: b, value } = area;
      const indent = /^[ \t]*/.exec(value.slice(lineStart(a), a))[0];
      const inside = value[a - 1] === '{';
      const closes = inside && value[b] === '}';
      type('\n' + indent + (inside ? '  ' : '') + (closes ? '\n' + indent : ''));
      if (closes) { const at = area.selectionStart - indent.length - 1; area.setSelectionRange(at, at); }
    } else if (e.key === '}') {
      // A closing brace on its own line steps back out.
      const { selectionStart: a, selectionEnd: b, value } = area;
      const start = lineStart(a);
      if (a === b && a - start >= 2 && /^ +$/.test(value.slice(start, a))) { e.preventDefault(); area.setSelectionRange(a - 2, a); type('}'); }
    }
    leaving = false;
  });
  area.addEventListener('blur', () => { leaving = false; });
  area.addEventListener('input', changed);
  area.addEventListener('scroll', scroll, { passive: true });

  return {
    el,
    area,
    get: () => area.value,
    set(text) { if (text !== area.value) { area.value = text; lines = 0; } redraw(); },
    focus: () => area.focus({ preventScroll: true }),
    /** Add a block of CSS at the end, and show it. */
    append(text) {
      area.focus({ preventScroll: true });
      const before = area.value.replace(/\s+$/, '');
      area.setSelectionRange(before.length, area.value.length);
      type((before ? '\n\n' : '') + text + '\n');
      area.scrollTop = area.scrollHeight;
    },
    /** Mark the line a mistake is on (0: none). */
    mark(line) {
      if (gutter.children[badLine - 1]) gutter.children[badLine - 1].classList.remove('bad');
      badLine = line;
      if (gutter.children[line - 1]) gutter.children[line - 1].classList.add('bad');
    },
    /** Put the cursor on a line. */
    goTo(line) {
      let i = 0;
      for (let n = 1; n < line; n++) i = area.value.indexOf('\n', i) + 1;
      const end = area.value.indexOf('\n', i);
      area.focus({ preventScroll: true });
      area.setSelectionRange(i, end < 0 ? area.value.length : end);
      const height = Number.parseFloat(getComputedStyle(area).lineHeight);
      area.scrollTop = Math.max(0, (line - 4) * height);
      scroll();
    },
  };
}
