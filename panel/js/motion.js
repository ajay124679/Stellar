// All motion goes through here, so it stays consistent and every animation
// respects prefers-reduced-motion. GSAP is loaded as a classic script.

import { placeOf, findPlace } from './dom.js';

const gsap = window.gsap;
const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
export const reduced = () => mq.matches;

// Mirrors the tokens in design/tokens.css.
export const ease = { out: 'expo.out', inOut: 'power3.inOut', soft: 'power2.out' };
export const dur = { fast: 0.16, base: 0.26, slow: 0.48, scene: 0.9 };

export function enter(els, { delay = 0 } = {}) {
  const list = Array.from(els).filter(Boolean);
  if (!list.length) return;
  if (reduced()) return gsap.fromTo(list, { opacity: 0 }, { opacity: 1, duration: dur.fast, delay, clearProps: 'opacity' });
  return gsap.fromTo(list, { opacity: 0, y: 8 }, { opacity: 1, y: 0, duration: dur.slow, ease: ease.out, stagger: 0.04, delay, clearProps: 'transform,opacity' });
}

/** Glide the orbit indicator to the active nav item. */
export function indicate(indicator, link, { instant = false } = {}) {
  if (!indicator || !link) return;
  const horizontal = getComputedStyle(indicator).height === '2px';
  const li = link.parentElement;
  const props = horizontal
    ? { x: li.offsetLeft + (link.offsetWidth - indicator.offsetWidth) / 2, y: 0 }
    : { y: li.offsetTop + (link.offsetHeight - indicator.offsetHeight) / 2, x: 0 };
  if (instant || reduced()) gsap.set(indicator, props);
  else gsap.to(indicator, { ...props, duration: dur.base, ease: ease.inOut });
}

/** Press feedback for buttons and switches. */
export function press(el) {
  if (reduced()) return;
  gsap.fromTo(el, { scale: 0.97 }, { scale: 1, duration: dur.fast, ease: ease.soft, clearProps: 'transform' });
}

export function knob(switchEl, on) {
  const k = switchEl.querySelector('.knob');
  const x = on ? 16 : 0;
  if (reduced()) gsap.set(k, { x });
  else gsap.to(k, { x, duration: dur.base, ease: ease.out });
}

export function expand(body, open) {
  if (reduced()) {
    gsap.set(body, { height: open ? 'auto' : 0 });
    return;
  }
  gsap.to(body, { height: open ? 'auto' : 0, duration: dur.base, ease: ease.inOut });
}

export function thumb(thumbEl, button, { instant = false } = {}) {
  const props = { x: button.offsetLeft - 3, width: button.offsetWidth };
  if (instant || reduced()) gsap.set(thumbEl, props);
  else gsap.to(thumbEl, { ...props, duration: dur.base, ease: ease.inOut });
}

// A dialog that opens while another is still closing (one dialog leading to
// the next) must not be hidden when the old close animation finishes.
let closing = null;

// While a dialog is open, the page behind it is inert: Tab stays in the
// dialog, and a screen reader reads only the dialog. Focus goes back to what
// opened it when it closes.
let opener = null;
const shell = () => document.querySelector('.shell');
export function openModal(scrim, modal) {
  if (closing) { closing.kill(); closing = null; }
  const a = document.activeElement;
  if (a && a !== document.body && !scrim.contains(a)) opener = { el: a, at: placeOf(a) };
  shell()?.setAttribute('inert', '');
  scrim.hidden = false;
  if (reduced()) return gsap.fromTo(scrim, { opacity: 0 }, { opacity: 1, duration: dur.fast });
  return gsap.timeline()
    .fromTo(scrim, { opacity: 0 }, { opacity: 1, duration: dur.base, ease: ease.soft })
    .fromTo(modal, { opacity: 0, y: 10, scale: 0.985 }, { opacity: 1, y: 0, scale: 1, duration: dur.slow, ease: ease.out, clearProps: 'transform' }, '<0.04');
}

export function closeModal(scrim, modal) {
  shell()?.removeAttribute('inert');
  const back = opener;
  opener = null;
  const el = back && (back.el.isConnected ? back.el : findPlace(back.at));
  if (el) el.focus({ preventScroll: true });
  closing = gsap.timeline({ onComplete: () => { scrim.hidden = true; closing = null; } });
  return closing
    .to(modal, { opacity: 0, y: reduced() ? 0 : 6, duration: dur.fast, ease: ease.soft })
    .to(scrim, { opacity: 0, duration: dur.fast }, '<');
}

export function toastIn(el) {
  if (reduced()) return gsap.fromTo(el, { opacity: 0 }, { opacity: 1, duration: dur.fast });
  return gsap.fromTo(el, { opacity: 0, y: 8 }, { opacity: 1, y: 0, duration: dur.base, ease: ease.out });
}

export function toastOut(el) {
  return gsap.to(el, { opacity: 0, y: reduced() ? 0 : 4, duration: dur.fast, ease: ease.soft, onComplete: () => el.remove() });
}

/** The status beacon breathes slowly while connected. */
let beaconTween = null;
export function beacon(el, state) {
  el.dataset.state = state;
  if (beaconTween) { beaconTween.kill(); beaconTween = null; gsap.set(el, { clearProps: 'boxShadow' }); }
  if (state !== 'connected' || reduced()) return;
  beaconTween = gsap.fromTo(el, { boxShadow: '0 0 0 0 rgba(127,220,196,0.45)' },
    { boxShadow: '0 0 0 7px rgba(127,220,196,0)', duration: 2.4, ease: 'sine.out', repeat: -1, repeatDelay: 1.2 });
}

/** Galaxy opacity for a route on the current viewport. */
export function stageOpacity(route) {
  const focus = route === 'overview';
  if (window.innerWidth <= 680) return focus ? 0.5 : 0.25;
  return focus ? 0.95 : 0.32;
}

/** Move the galaxy behind the content when leaving the overview. */
export function stage(renderer, canvas, route) {
  const focus = route === 'overview';
  const narrow = window.innerWidth <= 900;
  const phone = window.innerWidth <= 680;
  // On narrow screens the galaxy can't sit beside the content, so it drops
  // lower and dimmer, behind the list rather than the headline and metrics.
  const target = {
    centerX: narrow ? 0.55 : focus ? 0.735 : 0.8,
    centerY: phone ? 0.78 : narrow ? 0.62 : 0.48,
    scale: phone ? 1.05 : focus ? 0.84 : 0.78,
  };
  const opacity = stageOpacity(route);
  if (!renderer) return;
  if (reduced()) {
    Object.assign(renderer, target);
    gsap.set(canvas, { opacity });
    if (renderer.glowCanvas) gsap.set(renderer.glowCanvas, { opacity: opacity * 0.85 });
    renderer.draw();
    return;
  }
  gsap.to(renderer, { ...target, duration: dur.scene, ease: ease.inOut });
  gsap.to([canvas, renderer.glowCanvas].filter(Boolean), { opacity: (i) => (i ? opacity * 0.85 : opacity), duration: dur.scene, ease: ease.inOut });
}

/** Opening sequence: boot text → atmosphere → navigation → content. */
export function boot({ bootEl, line, galaxy, snow, rail, view, steps, route }) {
  const target = stageOpacity(route);
  const tl = gsap.timeline();
  if (reduced()) {
    bootEl.hidden = true;
    gsap.set(galaxy, { opacity: target });
    gsap.set('#galaxy-glow', { opacity: target * 0.85 });
    gsap.set(snow, { opacity: 0 });
    return tl;
  }
  for (const text of steps) {
    tl.to(line, { opacity: 0, duration: 0.12 }).call(() => { line.textContent = text; }).to(line, { opacity: 1, duration: 0.16 });
    tl.to({}, { duration: 0.18 });
  }
  tl.to(bootEl, { opacity: 0, duration: 0.5, ease: ease.soft, onComplete: () => { bootEl.hidden = true; } })
    .fromTo(galaxy, { opacity: 0, scale: 1.04 }, { opacity: target, scale: 1, duration: 1.6, ease: ease.out, clearProps: 'transform' }, '<0.1')
    .fromTo('#galaxy-glow', { opacity: 0 }, { opacity: target * 0.85, duration: 2, ease: ease.soft }, '<0.2')
    .fromTo(snow, { opacity: 0 }, { opacity: 0.85, duration: 2.2, ease: ease.soft }, '<0.3')
    .fromTo(rail, { opacity: 0, x: -8 }, { opacity: 1, x: 0, duration: dur.slow, ease: ease.out, stagger: 0.05, clearProps: 'transform' }, '<0.1')
    .add(() => enter(view), '<0.15');
  return tl;
}
