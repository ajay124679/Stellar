// Price History: is this a good price? The lowest a game has ever been, and
// where it's cheapest now, above the buy box on its Store page.
//
// The prices are CheapShark's (cheapshark.com), which follows Steam and a
// dozen other official shops. It needs no key, asks apps to say who they are
// (Stellar does) and to send people to shops through its own links, which
// this does. It has US prices only, so that's said wherever another currency
// is on the page.
//
// Only the app number is sent, by Stellar and without cookies. The page is
// read for its currency and for the buy box's looks, and nothing in it is
// changed or pressed.

const API = 'https://www.cheapshark.com/api/1.0/games';
const HOUR = 60 * 60 * 1000;
const KEEP = 200; // games remembered
// CheapShark's numbers for the shops it follows today.
const SHOPS = {
  1: 'Steam', 2: 'GamersGate', 3: 'Green Man Gaming', 7: 'GOG', 11: 'Humble Store', 13: 'Ubisoft Store', 15: 'Fanatical', 21: 'WinGameStore',
  23: 'GameBillet', 24: 'Voidu', 25: 'Epic Games Store', 27: 'Gamesplanet', 28: 'Gamesload', 29: '2Game', 30: 'IndieGala', 32: 'AllYouPlay', 33: 'DLGamer', 35: 'DreamGame',
};

const appId = Number((/\/app\/(\d+)/.exec(location.pathname) || [])[1]) || null;

// ═══ The numbers ═══

const price = (v) => { const n = Number.parseFloat(v); return Number.isFinite(n) && n >= 0 ? n : null; };

const ask = async (query) => {
  const { status, body } = await stellar.net.get(`${API}?${query}`, { headers: { Accept: 'application/json' } });
  if (status === 404) return null;
  if (status !== 200) throw Object.assign(new Error(`CheapShark answered ${status}`), { busy: status === 429 });
  return JSON.parse(body);
};

/** What CheapShark knows, or `{ none: true }` for a game it doesn't follow. */
const look = async (gameId) => {
  let id = gameId;
  if (!id) {
    const found = await ask(`steamAppID=${appId}`);
    id = Array.isArray(found) && found[0] && /^\d+$/.test(found[0].gameID) ? found[0].gameID : null;
    if (!id) return { none: true };
  }
  const game = await ask(`id=${id}`);
  const deals = ((game && game.deals) || []).map((d) => ({ shop: String(d.storeID), now: price(d.price), full: price(d.retailPrice), link: String(d.dealID) }))
    // The ID goes into a web address, already encoded for one.
    .filter((d) => d.now !== null && /^[\w%.~-]+$/.test(d.link))
    .sort((a, b) => a.now - b.now || (b.shop === '1') - (a.shop === '1'));
  const low = game && game.cheapestPriceEver;
  if (!deals.length || !low || price(low.price) === null) return { none: true };
  return { id, low: price(low.price), at: Number(low.date) || 0, deals };
};

const prices = async () => {
  const known = ((await stellar.storage.get('prices')) || {})[appId];
  const quiet = await stellar.storage.get('quiet');
  const age = known ? Date.now() - known.asked : Infinity;
  if (known && age < (known.none ? 24 * HOUR : HOUR)) return known;
  // Without a new answer, today's earlier one will do; "now" can't be older.
  const earlier = age < 24 * HOUR ? known : null;
  if (quiet > Date.now()) return earlier; // told to slow down
  let answer;
  try {
    answer = { ...await look(known && known.id), asked: Date.now() };
  } catch (e) {
    if (e.busy) await stellar.storage.set('quiet', Date.now() + HOUR);
    stellar.log.warn(`no prices for app ${appId}: ${e.message}`);
    return earlier;
  }
  // Read again: another Store page may have saved its own meanwhile.
  const fresh = (await stellar.storage.get('prices')) || {};
  fresh[appId] = answer;
  for (const id of Object.keys(fresh).sort((a, b) => fresh[a].asked - fresh[b].asked).slice(0, -KEEP)) delete fresh[id];
  await stellar.storage.set('prices', fresh);
  return answer;
};

// ═══ What it says ═══

const h = (name, props = {}, ...children) => {
  const el = document.createElement(name);
  for (const [k, v] of Object.entries(props)) {
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else el.setAttribute(k, String(v));
  }
  el.append(...children);
  return el;
};
const pageCurrency = () => (document.querySelector('[itemprop="priceCurrency"]') || { content: '' }).content;
const abroad = () => pageCurrency() !== 'USD';
const money = (n) => (n === 0 ? 'Free' : `${abroad() ? 'US' : ''}$${n.toFixed(2)}`);
const off = (now, full) => { const n = now && full ? Math.round((1 - now / full) * 100) : 0; return n > 0 ? `-${n}%` : ''; };
const shopName = (d) => SHOPS[d.shop] || 'Another shop';
const day = (seconds) => new Date(seconds * 1000).toLocaleDateString([], { day: 'numeric', month: 'short', year: 'numeric' });

const verdict = (low, now) => {
  if (now <= low) return ['good', now === 0 ? 'Free right now' : 'Lowest price ever, right now'];
  if (low === 0) return ['', 'Has been given away'];
  const cheaper = Math.round((1 - low / now) * 100);
  return cheaper <= 10 ? ['good', 'Close to its lowest'] : ['', `Has been ${cheaper}% cheaper`];
};

const content = (p) => {
  const best = p.deals[0];
  // Its own list can be a step ahead of its record.
  const low = Math.min(p.low, best.now);
  const when = best.now < p.low ? 'Today' : p.at ? day(p.at) : '';
  const full = Math.max(...p.deals.map((d) => d.full || 0));
  const same = p.deals.filter((d) => d.now === best.now);
  const where = same.length > 2 ? `at ${shopName(best)} and ${same.length - 1} more` : `at ${same.map(shopName).join(' and ')}`;
  const [tone, words] = verdict(low, best.now);
  const amount = (n) => [h('b', {}, money(n)), ...(off(n, full) ? [h('span', { class: 'off' }, off(n, full))] : [])];
  const shop = (d) => h('li', {}, h('button', { type: 'button', onclick: () => stellar.ui.openLink(`https://www.cheapshark.com/redirect?dealID=${d.link}`) },
    h('span', { class: 'shop' }, shopName(d)), h('span', { class: 'off' }, off(d.now, d.full)), h('span', { class: 'num' }, money(d.now)), h('span', { class: 'go', 'aria-hidden': 'true' }, '↗')));
  return h('div', { class: 'body' },
    h('div', { class: 'top' },
      h('div', { class: 'fact' }, h('span', { class: 'label' }, 'Lowest ever'), h('span', { class: 'amount' }, ...amount(low)), h('span', { class: 'aside' }, when)),
      h('div', { class: 'fact' }, h('span', { class: 'label' }, 'Best price now'), h('span', { class: 'amount' }, ...amount(best.now)), h('span', { class: 'aside' }, where)),
      h('span', { class: `verdict ${tone}` }, words)),
    h('details', {},
      h('summary', {}, h('span', {}, p.deals.length === 1 ? 'See the shop' : `Compare ${p.deals.length} shops`),
        h('span', { class: 'from' }, abroad() ? 'US prices from CheapShark; yours may differ' : 'Prices from CheapShark')),
      h('ul', {}, ...p.deals.map(shop))));
};

// ═══ Where it goes ═══

const CSS = `
  * { box-sizing: border-box; }
  .top { display: flex; flex-wrap: wrap; align-items: center; gap: 12px 32px; padding: 14px 16px 10px; }
  .fact { display: grid; gap: 2px; min-width: 0; }
  .label, .aside { font-size: 12px; opacity: 0.72; }
  .amount { display: flex; align-items: baseline; gap: 8px; }
  .body b { font-size: 20px; font-weight: 500; line-height: 1.25; font-variant-numeric: tabular-nums; }
  .off { font-size: 12px; font-weight: 400; opacity: 0.72; font-variant-numeric: tabular-nums; }
  .verdict { margin-left: auto; padding: 5px 12px; border-radius: 999px; font-size: 13px; line-height: 1.3;
    background: color-mix(in srgb, currentColor 12%, transparent); }
  .verdict.good { background: #4c6b22; color: #d8f3a5; }
  summary { display: flex; justify-content: space-between; gap: 4px 16px; flex-wrap: wrap; padding: 8px 16px 10px; cursor: pointer; font-size: 12px; list-style: none; border-radius: inherit; }
  summary span:first-child::after { content: ''; display: inline-block; width: 5px; height: 5px; margin: 0 0 3px 8px; border: solid currentColor; border-width: 0 1.5px 1.5px 0;
    transform: rotate(45deg); transition: transform 140ms ease; }
  details[open] summary span:first-child::after { transform: translateY(3px) rotate(-135deg); }
  summary:hover span:first-child { text-decoration: underline; }
  .from { opacity: 0.72; }
  ul { list-style: none; margin: 0; padding: 0 8px 10px; }
  .body button { all: unset; box-sizing: border-box; cursor: pointer; display: grid; grid-template-columns: 1fr auto 84px 12px; align-items: baseline; gap: 10px;
    width: 100%; min-height: 28px; padding: 5px 8px; border-radius: 4px; font-size: 13px; }
  .body button:hover { background: color-mix(in srgb, currentColor 10%, transparent); }
  .shop { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .num { text-align: right; font-variant-numeric: tabular-nums; }
  .go { opacity: 0.6; }
  :focus-visible { outline: 2px solid currentColor; outline-offset: -2px; }
  @media (prefers-reduced-motion: reduce) { * { transition: none !important; } }`;

/** Dressed like the buy box below it, whatever theme did that. */
const dress = (host, box) => {
  const s = getComputedStyle(box);
  for (const p of ['background-color', 'background-image', 'border-radius', 'border', 'box-shadow', 'backdrop-filter', 'font-family']) {
    host.style.setProperty(p, s.getPropertyValue(p), 'important');
  }
  // The box's own text is often a quiet shade; its heading is meant to be read.
  host.style.setProperty('color', getComputedStyle(box.querySelector('h1, h2, .title') || box).color, 'important');
};

const show = (p) => {
  const area = document.querySelector('#game_area_purchase');
  const box = area && area.querySelector('.game_area_purchase_game');
  if (!box) {
    // No buy box where Steam has always had one: a pill in the corner says it.
    const pill = stellar.ui.pill({ label: 'Price history', css: `${CSS} .card { width: 320px; padding: 0; } .verdict { margin-left: 0; }` });
    pill.text(money(Math.min(p.low, p.deals[0].now)), 'lowest ever');
    pill.card.replaceChildren(content(p));
    pill.show();
    return;
  }
  const host = document.createElement('div');
  host.setAttribute('data-stellar-plugin', 'price-history');
  host.setAttribute('role', 'region');
  host.setAttribute('aria-label', 'Price history');
  host.style.cssText = 'display: block; margin: 0 0 16px; font-size: 13px; line-height: 1.4; text-align: left;';
  const root = host.attachShadow({ mode: 'open' });
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(CSS);
  root.adoptedStyleSheets = [sheet];
  root.append(content(p));
  area.prepend(host);
  dress(host, box);
  // The theme's own styles can arrive after this has looked.
  const again = () => dress(host, box);
  addEventListener('load', again);
  const later = setTimeout(again, 1500);
  stellar.addCleanup(() => { removeEventListener('load', again); clearTimeout(later); host.remove(); });
};

let gone = false;
stellar.addCleanup(() => { gone = true; });
const ready = () => new Promise((done) => {
  if (document.readyState !== 'loading') done();
  else document.addEventListener('DOMContentLoaded', done, { once: true });
});
if (appId) {
  Promise.all([prices(), ready()]).then(([p]) => {
    if (gone || !p) return;
    if (p.none) stellar.log.info(`CheapShark has no prices for app ${appId}`);
    else show(p);
  }).catch((e) => stellar.log.error(`price history: ${e.message}`));
}
