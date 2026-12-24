// HowLongToBeat: how long a game takes, from players' times on
// howlongtobeat.com.
//
// The site has no public API, and its search is closed to programs, so this
// doesn't use it. Wikidata, the free database behind Wikipedia, lists which
// HowLongToBeat page belongs to which Steam app; the plugin asks it once per
// game and then reads that one public page. Stellar makes both requests
// (`stellar.net.get`), and nothing goes with them but the game's number.
// Times are kept for a month, so a game's page is rarely read twice.

const DAY = 24 * 60 * 60 * 1000;
const KEEP = 300; // games remembered

const pill = stellar.ui.pill({
  label: 'HowLongToBeat',
  order: 30,
  icon: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" aria-hidden="true">
    <circle cx="8" cy="8" r="6"/><path d="M8 4.75V8l2.25 1.5"/></svg>`,
  css: '.card { width: 236px; } .note { margin-top: 10px; font-size: 11px; }',
});
pill.card.innerHTML = '<h2>How long to beat</h2><dl></dl><p class="note"></p><button type="button" class="btn link">Open HowLongToBeat</button>';
const el = (sel) => pill.card.querySelector(sel);

let current = null; // the game page being shown: { page }
el('.link').addEventListener('click', () => {
  if (current && current.page) stellar.ui.openLink(`https://howlongtobeat.com/game/${current.page}`);
});

/** Seconds as the site writes them: to the half hour. */
const time = (seconds) => {
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes} min`;
  const halves = Math.round(minutes / 30);
  return `${Math.floor(halves / 2)}${halves % 2 ? '½' : ''} h`;
};

const show = (t) => {
  current.page = t.page;
  const rows = [['Main story', t.main], ['Main + extras', t.plus], ['Completionist', t.full], ['All styles', t.all], ['Co-op', t.coop], ['Versus', t.versus]]
    .filter(([, s]) => s > 0);
  if (!rows.length) { pill.hide(); return; }
  const [name, first] = rows[0];
  pill.text(time(first), name.toLowerCase());
  el('dl').replaceChildren(...rows.flatMap(([k, s]) => {
    const dt = document.createElement('dt');
    dt.textContent = k;
    const dd = document.createElement('dd');
    dd.textContent = time(s);
    return [dt, dd];
  }));
  el('.note').textContent = t.count ? `Average of ${t.count.toLocaleString()} players' times.` : '';
  pill.show();
};

/** The page exists but couldn't be read: at least lead there. */
const showLink = (page) => {
  current.page = page;
  pill.text('How long?');
  el('dl').replaceChildren();
  el('.note').textContent = 'Couldn\'t read this game\'s times just now. Its page has them.';
  pill.show();
};

const get = async (url, what, accept) => {
  const { status, body } = await stellar.net.get(url, { headers: { Accept: accept } });
  if (status !== 200) throw new Error(`${what} answered ${status}`);
  return body;
};

/** The number of the game's HowLongToBeat page, or null. */
const pageOf = async (appId) => {
  const query = `SELECT ?page WHERE { ?game wdt:P1733 "${appId}"; wdt:P2816 ?page } LIMIT 1`;
  const body = await get(`https://query.wikidata.org/sparql?format=json&query=${encodeURIComponent(query)}`, 'Wikidata', 'application/sparql-results+json');
  const found = JSON.parse(body).results.bindings[0];
  return found && /^\d+$/.test(found.page.value) ? found.page.value : null;
};

/**
 * The times in a game's page, where the site leaves its data as JSON. It is
 * read by field name wherever it sits, so a new layout doesn't matter.
 */
const readPage = (html) => {
  const text = html.replaceAll('\\"', '"');
  const start = text.search(/"comp_main"\s*:/);
  if (start < 0) return null;
  const number = (field) => {
    const m = new RegExp(`"${field}"\\s*:\\s*(\\d+)`).exec(text);
    return m ? Number(m[1]) : 0;
  };
  return {
    main: number('comp_main'), plus: number('comp_plus'), full: number('comp_100'), all: number('comp_all'),
    coop: number('invested_co'), versus: number('invested_mp'), count: number('comp_all_count'), steam: number('profile_steam'),
  };
};

const timesOn = async (page) => {
  const times = readPage(await get(`https://howlongtobeat.com/game/${page}`, 'HowLongToBeat', 'text/html'));
  if (!times) throw new Error('HowLongToBeat\'s page has changed');
  return { page, ...times };
};

const remember = async (appId, answer) => {
  const cache = (await stellar.storage.get('cache')) || {};
  cache[appId] = { ...answer, at: Date.now() };
  const old = Object.keys(cache).sort((a, b) => cache[a].at - cache[b].at).slice(0, -KEEP);
  for (const id of old) delete cache[id];
  await stellar.storage.set('cache', cache);
};

stellar.onNavigate(() => { current = null; });
stellar.onGamePageLoad(async ({ appId }) => {
  const here = { page: null };
  current = here;
  let page = null;
  let shown = false;
  try {
    const known = ((await stellar.storage.get('cache')) || {})[appId] || null;
    if (current !== here) return;
    if (known && !known.none) { show(known); shown = true; }
    if (known && Date.now() - known.at < (known.none ? 7 : 30) * DAY) return;
    page = (known && known.page) || await pageOf(appId);
    const answer = page ? await timesOn(page) : { none: true };
    await remember(appId, answer);
    if (current !== here) return;
    if (answer.none) pill.hide(); else show(answer);
  } catch (e) {
    // Older times, if there were any, stay up.
    if (page && !shown && current === here) showLink(page);
    stellar.log.warn(`no times for app ${appId}: ${e.message}`);
  }
});
