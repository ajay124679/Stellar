// Runs in Steam's own window, once per question, and only reads. Every name
// here is Steam's own and undocumented, so each step may come up empty.
(async () => {
  const only = __STELLAR_APP_ID__; // a game, or 0 for every recent one
  const cutoff = Date.now() / 1000 - __STELLAR_DAYS__ * 86400;
  // The library's data is kept by the hidden window that opened this one.
  let steam = window;
  try { for (let i = 0; i < 5 && !steam.appStore && steam.opener && steam.opener !== steam; i++) steam = steam.opener; } catch (_) {}
  const store = steam.appStore;
  if (!store || !store.m_mapApps) return null;
  const num = (v) => (Number.isFinite(Number(v)) && Number(v) > 0 ? Math.floor(Number(v)) : 0);
  // Steam's status numbers: 4 running; 10 and 16 preloading, 13 not out yet.
  const statusOf = (app) => (app.local_per_client_data || {}).display_status;
  const early = (app) => [10, 13, 16].includes(statusOf(app));
  const describe = (app) => {
    const known = steam.appDetailsStore && steam.appDetailsStore.m_mapAppData && steam.appDetailsStore.m_mapAppData.get(app.appid);
    const details = known && known.details;
    const status = statusOf(app);
    let free = null;
    if (details && typeof details.bIsFreeApp === 'boolean') free = details.bIsFreeApp;
    else if (typeof app.BHasStoreTag === 'function' && app.BHasStoreTag(113)) free = true; // the "Free to Play" tag
    return {
      appId: num(app.appid),
      name: String(app.display_name || '').slice(0, 200),
      kind: num(app.app_type),
      purchasedAt: num(app.rt_purchased_time),
      releasedAt: num(app.rt_steam_release_date),
      unreleased: early(app),
      playtimeMinutes: num(app.minutes_playtime_forever),
      running: status === 4,
      shared: Boolean(app.owner_account_id),
      owned: Boolean(app.visible_in_game_list && app.subscribed_to),
      free,
    };
  };
  // Steam's current count, which can be ahead of the library's. Not waited
  // for long: this window's other work queues behind the answer.
  const live = async (game) => {
    try {
      const apps = steam.SteamClient.Apps;
      const t = await Promise.race([apps.GetPlaytime(game.appId), new Promise((r) => setTimeout(r, 400))]);
      game.playtimeMinutes = Math.max(game.playtimeMinutes, num(t && t.nPlaytimeForever));
    } catch (_) {}
    return game;
  };
  if (only) {
    const app = store.m_mapApps.get(only);
    return app ? [await live(describe(app))] : [];
  }
  const found = [];
  for (const app of store.m_mapApps.values()) {
    if (!app || !num(app.rt_purchased_time)) continue;
    // Bought long ago counts too, when it came out lately or hasn't yet.
    if (Math.max(num(app.rt_purchased_time), num(app.rt_steam_release_date)) >= cutoff || early(app)) found.push(describe(app));
  }
  found.sort((a, b) => b.purchasedAt - a.purchasedAt);
  return Promise.all(found.slice(0, __STELLAR_MOST__).map(live));
})()
