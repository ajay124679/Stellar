// Tiny DOM builder. Every string becomes a text node, so package names,
// descriptions and log lines (all untrusted) can never inject markup.

export function h(tag, props = {}, ...children) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(props || {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k === 'class') el.className = v;
    else if (k === 'dataset') Object.assign(el.dataset, v);
    else if (k.startsWith('on') && typeof v === 'function') el.addEventListener(k.slice(2), v);
    else if (v === true) el.setAttribute(k, '');
    else el.setAttribute(k, String(v));
  }
  append(el, children);
  return el;
}

function append(el, children) {
  for (const c of children.flat(Infinity)) {
    if (c === undefined || c === null || c === false) continue;
    el.append(c instanceof Node ? c : document.createTextNode(String(c)));
  }
}

const SVG = 'http://www.w3.org/2000/svg';
export function icon(id, cls) {
  const svg = document.createElementNS(SVG, 'svg');
  svg.setAttribute('aria-hidden', 'true');
  if (cls) svg.setAttribute('class', cls);
  const use = document.createElementNS(SVG, 'use');
  use.setAttribute('href', '#' + id);
  svg.append(use);
  return svg;
}

export function clear(el) {
  while (el.firstChild) el.firstChild.remove();
  return el;
}

/**
 * Replace an element's children. Use this rather than `clear(el).append(…)`:
 * native append() turns a skipped `cond ? node : null` into the text "null".
 */
export function mount(el, ...children) {
  clear(el);
  append(el, children);
  return el;
}

export function fmtTime(ms) {
  const d = new Date(ms);
  return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false });
}

// Views redraw as Steam's state streams in, replacing their elements. A
// control is remembered by where it is: the nearest element with a stable
// key, and its place among that element's controls. Focus and dialogs use
// this to find "the same" control after a redraw.
const KEYS = ['id', 'data-settings', 'data-remove', 'data-update', 'data-featured', 'data-route', 'data-key', 'data-id', 'data-filter'];
const CONTROLS = 'a[href], button, input, select, textarea, [tabindex]';

export function placeOf(el) {
  for (let n = el; n && n !== document.body; n = n.parentElement) {
    const k = KEYS.find((x) => n.hasAttribute(x));
    if (k) return { sel: `[${k}="${CSS.escape(n.getAttribute(k))}"]`, i: n === el ? -1 : [...n.querySelectorAll(CONTROLS)].indexOf(el) };
  }
  return null;
}

export function findPlace(p) {
  const n = p && document.querySelector(p.sel);
  if (!n) return null;
  return p.i < 0 ? n : n.querySelectorAll(CONTROLS)[p.i] || null;
}
