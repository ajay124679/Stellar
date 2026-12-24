// ProtonDB: how well a game runs on Linux and Steam Deck, from players'
// reports on protondb.com.
//
// One request per game, made by Stellar (`stellar.net.get`): the address
// holds the app number and nothing else goes with it. Answers are kept for
// three days, so opening the same page again asks nobody.

const TIERS = {
  native: ['Native', '#4caf6d', 'Has its own Linux version'],
  platinum: ['Platinum', '#b9cfe4', 'Runs perfectly as it is'],
  gold: ['Gold', '#d9b53c', 'Runs perfectly after a few changes'],
  silver: ['Silver', '#a9adb3', 'Runs with small problems'],
  bronze: ['Bronze', '#c98246', 'Runs, but often crashes or has problems'],
  borked: ['Borked', '#e5484d', 'Doesn\'t start, or can\'t be played'],
  pending: ['Pending', '#8a94a6', 'Not enough reports for a rating yet'],
};
const CONFIDENCE = { strong: 'High', good: 'Good', moderate: 'Fair', low: 'Low', inadequate: 'Too few reports' };
const DAY = 24 * 60 * 60 * 1000;
const KEEP = 300; // games remembered

const pill = stellar.ui.pill({
  label: 'ProtonDB',
  order: 20,
  // An atom, for Proton, in the rating's colour.
  icon: `<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" aria-hidden="true">
    <ellipse cx="8" cy="8" rx="7" ry="2.9" transform="rotate(45 8 8)"/><ellipse cx="8" cy="8" rx="7" ry="2.9" transform="rotate(-45 8 8)"/>
    <circle cx="8" cy="8" r="1.4" fill="currentColor" stroke="none"/></svg>`,
  css: `
    .pill svg { color: var(--tier); }
    .card { width: 260px; }
    .tier { display: flex; align-items: center; gap: 8px; margin-bottom: 4px; font-size: 14px; font-weight: 600; }
    .tier::before { content: ''; width: 9px; height: 9px; border-radius: 50%; background: var(--tier); }
    dl { margin-top: 10px; padding-top: 10px; border-top: 1px solid var(--line); }`,
});
pill.card.innerHTML = '<div class="tier"></div><p></p><dl></dl><button type="button" class="btn link">Reports on ProtonDB</button>';
const el = (sel) => pill.card.querySelector(sel);

let current = null;
el('.link').addEventListener('click', () => { if (current) stellar.ui.openLink(`https://www.protondb.com/app/${current}`); });

const name = (tier) => (TIERS[tier] || TIERS.pending)[0];

const show = (r) => {
  const [label, colour, meaning] = TIERS[r.tier] || TIERS.pending;
  pill.host.style.setProperty('--tier', colour);
  pill.text(label);
  el('.tier').textContent = label;
  el('p').textContent = `${meaning}, on Linux and Steam Deck.`;
  const rows = [['Reports', r.total.toLocaleString()]];
  if (r.trending && r.trending !== r.tier) rows.push(['Lately', name(r.trending)]);
  if (r.best && r.best !== r.tier) rows.push(['Best reported', name(r.best)]);
  if (CONFIDENCE[r.confidence]) rows.push(['Confidence', CONFIDENCE[r.confidence]]);
  el('dl').replaceChildren(...rows.flatMap(([k, v]) => {
    const dt = document.createElement('dt');
    dt.textContent = k;
    const dd = document.createElement('dd');
    dd.textContent = v;
    return [dt, dd];
  }));
  pill.show();
};

/** ProtonDB's summary, `{ none: true }` when it has none, or a throw. */
const ask = async (appId) => {
  const { status, body } = await stellar.net.get(`https://www.protondb.com/api/v1/reports/summaries/${appId}.json`, { headers: { Accept: 'application/json' } });
  if (status === 404) return { none: true };
  if (status !== 200) throw new Error(`ProtonDB answered ${status}`);
  const d = JSON.parse(body);
  if (typeof d.tier !== 'string') throw new Error('ProtonDB sent something unexpected');
  return { tier: d.tier, trending: d.trendingTier, best: d.bestReportedTier, confidence: d.confidence, total: Number(d.total) || 0 };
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
  current = appId;
  let known = null;
  try {
    known = ((await stellar.storage.get('cache')) || {})[appId] || null;
    if (current !== appId) return;
    if (known && !known.none) show(known);
    if (known && Date.now() - known.at < (known.none ? DAY : 3 * DAY)) return;
    const answer = await ask(appId);
    await remember(appId, answer);
    if (current !== appId) return;
    if (answer.none) pill.hide(); else show(answer);
  } catch (e) {
    // An older answer, if there was one, stays up.
    stellar.log.warn(`no ProtonDB rating for app ${appId}: ${e.message}`);
  }
});
