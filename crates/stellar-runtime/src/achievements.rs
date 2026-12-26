//! Achievement progress for plugins with the `library` permission
//! (`stellar.steam.achievements()` and `stellar.steam.achievementProgress()`).
//!
//! Read from files Steam's client keeps on this PC, never from Valve's
//! servers, and never written: nothing here can unlock or reset anything.
//!
//! * `userdata/<account>/config/librarycache/<app>.json`: what the game's
//!   library page shows: counts, names, unlock times and how many players
//!   have each achievement. Steam writes it when that page is opened;
//! * `userdata/<account>/config/librarycache/achievement_progress.json`:
//!   unlocked and total for every game, for the library's filters;
//! * `appcache/stats/UserGameStatsSchema_<app>.bin`: every achievement a
//!   game has, and `UserGameStats_<account>_<app>.bin`: which are unlocked.
//!
//! None of these formats is documented and Steam may change any of them, so
//! each source is optional: what can't be read is left out, and with nothing
//! to go on the answer is "don't know" rather than a wrong count.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::games::current_account;
use crate::library::{Kv, SteamLibrary, parse_binary_kv};

/// The largest file read. `achievement_progress.json` grows with the library.
const MAX_FILE: u64 = 32 * 1024 * 1024;

/// One achievement, as plugins see it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Achievement {
    /// The game's own name for it.
    pub id: String,
    pub name: String,
    pub description: String,
    /// The game keeps it secret until it's unlocked.
    pub hidden: bool,
    pub unlocked: bool,
    /// Unix seconds, 0 when locked or when Steam didn't note the time.
    pub unlocked_at: u64,
    /// The share of players who have it, 0 to 100, where Steam said.
    pub percent: Option<f64>,
}

/// The answer to `stellar.steam.achievements(appId)`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Achievements {
    pub app_id: u32,
    pub unlocked: usize,
    pub total: usize,
    /// Every achievement this PC has details for: usually all of them.
    pub list: Vec<Achievement>,
}

/// One game in the answer to `stellar.steam.achievementProgress()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub app_id: u32,
    pub unlocked: usize,
    pub total: usize,
}

/// The signed-in account's achievements in one game. `None` when the game
/// has none, or when Steam hasn't stored them on this PC yet.
pub fn achievements(lib: &SteamLibrary, app_id: u32) -> Option<Achievements> {
    let account = current_account(lib.root())?;
    let stats = lib.root().join("appcache/stats");

    let page = library_page(&library_cache(lib.root(), account), app_id);
    let progress = progress_of(lib.root(), account)
        .into_iter()
        .find(|p| p.app_id == app_id);
    let earned = read_binary(&stats.join(format!("UserGameStats_{account}_{app_id}.bin")));
    // A list of what could be unlocked says nothing about what is.
    if page.is_none() && progress.is_none() && earned.is_none() {
        return None;
    }

    // Without the account's own file, all of them would look locked.
    let mut list = earned
        .and_then(|earned| {
            let schema = read_binary(&stats.join(format!("UserGameStatsSchema_{app_id}.bin")))?;
            Some(from_schema(&schema, app_id, &earned))
        })
        .unwrap_or_default();
    let at: HashMap<String, usize> = list
        .iter()
        .enumerate()
        .map(|(i, a)| (a.id.clone(), i))
        .collect();
    let mut page_total = 0;
    let mut page_unlocked = 0;
    if let Some(page) = page {
        page_total = page.total;
        page_unlocked = page.unlocked;
        for a in page.list {
            match at.get(&a.id) {
                Some(i) => list[*i].merge(a),
                None => list.push(a),
            }
        }
    }

    // Steam's own counts first, since they're what its library page shows.
    let known = list.iter().filter(|a| a.unlocked).count();
    let unlocked = known
        .max(page_unlocked)
        .max(progress.map_or(0, |p| p.unlocked));
    // Either can be from before the game gained some, so the larger is newer.
    let counted = page_total.max(progress.map_or(0, |p| p.total));
    let total = [counted, list.len()]
        .into_iter()
        .find(|n| *n > 0)?
        .max(unlocked);
    Some(Achievements {
        app_id,
        unlocked,
        total,
        list,
    })
}

/// Unlocked and total for every game Steam has counted for the signed-in
/// account, leaving out games without achievements.
pub fn progress(lib: &SteamLibrary) -> Vec<Progress> {
    current_account(lib.root())
        .map(|account| progress_of(lib.root(), account))
        .unwrap_or_default()
}

impl Achievement {
    /// Adds what Steam's library page knows about the same achievement: text
    /// in the user's language, rarity, and the unlock time it shows.
    fn merge(&mut self, page: Achievement) {
        for (mine, theirs) in [
            (&mut self.name, page.name),
            (&mut self.description, page.description),
        ] {
            if !theirs.is_empty() {
                *mine = theirs;
            }
        }
        self.hidden |= page.hidden;
        self.unlocked |= page.unlocked;
        if page.unlocked_at > 0 {
            self.unlocked_at = page.unlocked_at;
        }
        self.percent = page.percent.or(self.percent);
    }
}

fn library_cache(root: &Path, account: u32) -> PathBuf {
    root.join("userdata")
        .join(account.to_string())
        .join("config/librarycache")
}

fn read(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    std::fs::read(path).ok()
}

fn read_json(path: &Path) -> Option<Value> {
    // A file Steam is still writing doesn't parse; it's read again later.
    serde_json::from_slice(&read(path)?).ok()
}

fn read_binary(path: &Path) -> Option<Kv> {
    parse_binary_kv(&read(path)?)
}

fn count(v: Option<&Value>) -> usize {
    v.and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .unwrap_or(0)
}

/// `achievement_progress.json`: `{ "mapCache": [[<app>, { "appid", "unlocked",
/// "total", … }], …] }`.
fn progress_of(root: &Path, account: u32) -> Vec<Progress> {
    let path = library_cache(root, account).join("achievement_progress.json");
    let Some(file) = read_json(&path) else {
        return Vec::new();
    };
    let mut games = BTreeMap::new();
    for entry in file
        .get("mapCache")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(game) = entry.get(1) else { continue };
        let Some(app_id) = game
            .get("appid")
            .or_else(|| entry.get(0))
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
        else {
            continue;
        };
        let total = count(game.get("total"));
        if total > 0 {
            let unlocked = count(game.get("unlocked")).min(total);
            games.insert(
                app_id,
                Progress {
                    app_id,
                    unlocked,
                    total,
                },
            );
        }
    }
    games.into_values().collect()
}

struct Page {
    unlocked: usize,
    total: usize,
    list: Vec<Achievement>,
}

/// The `achievements` part of `<app>.json`: `[["achievements", { "data": {
/// "nAchieved", "nTotal", <lists of achievements> } }], …]`. The lists
/// overlap, and go by names that have changed before, so every list counts.
fn library_page(cache: &Path, app_id: u32) -> Option<Page> {
    let file = read_json(&cache.join(format!("{app_id}.json")))?;
    let data = file
        .as_array()?
        .iter()
        .find(|part| part.get(0).and_then(Value::as_str) == Some("achievements"))?
        .get(1)?
        .get("data")?
        .as_object()?;
    let mut list: Vec<Achievement> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for item in data.values().filter_map(Value::as_array).flatten() {
        let text = |key| {
            item.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        let id = text("strID");
        if id.is_empty() {
            continue;
        }
        let flag = |key| item.get(key).and_then(Value::as_bool).unwrap_or(false);
        let unlocked = flag("bAchieved");
        let a = Achievement {
            name: text("strName"),
            description: text("strDescription"),
            hidden: flag("bHidden"),
            unlocked,
            unlocked_at: item
                .get("rtUnlocked")
                .and_then(Value::as_u64)
                .filter(|_| unlocked)
                .unwrap_or(0),
            percent: item
                .get("flAchieved")
                .and_then(Value::as_f64)
                .filter(|p| *p > 0.0 && *p <= 100.0),
            id: id.clone(),
        };
        match at.get(&id) {
            Some(i) => list[*i].merge(a),
            None => {
                at.insert(id, list.len());
                list.push(a);
            }
        }
    }
    let (unlocked, total) = (count(data.get("nAchieved")), count(data.get("nTotal")));
    (total > 0 || !list.is_empty()).then_some(Page {
        unlocked,
        total,
        list,
    })
}

/// Every achievement in `<app>/stats/<n>/bits/<bit>`, with `earned` (the
/// account's `cache/<n>`: a bit field in `data`, times by bit in
/// `AchievementTimes`) saying which are unlocked.
fn from_schema(schema: &Kv, app_id: u32, earned: &Kv) -> Vec<Achievement> {
    let mut list = Vec::new();
    let app = app_id.to_string();
    let stats = schema.get(&app).unwrap_or(schema).get("stats");
    for (n, stat) in stats.into_iter().flat_map(Kv::entries) {
        let mine = earned.get("cache").unwrap_or(earned).get(n);
        let bits = mine.and_then(|m| m.u64("data")).unwrap_or(0);
        for (bit, a) in stat.get("bits").into_iter().flat_map(Kv::entries) {
            let Some(index) = bit.parse::<u32>().ok().filter(|b| *b < 32) else {
                continue;
            };
            let Some(id) = a.str("name").filter(|s| !s.is_empty()) else {
                continue;
            };
            let time = mine
                .and_then(|m| m.get("AchievementTimes")?.u64(bit))
                .unwrap_or(0);
            let unlocked = time > 0 || bits >> index & 1 == 1;
            // Withdrawn by the developer: only counts for those who have it.
            if !unlocked && a.str("archived").is_some_and(|v| v != "0") {
                continue;
            }
            let display = a.get("display");
            list.push((
                (n.parse::<u32>().unwrap_or(u32::MAX), index),
                Achievement {
                    id: id.to_owned(),
                    name: text_of(display, "name"),
                    description: text_of(display, "desc"),
                    hidden: display.and_then(|d| d.str("hidden")) == Some("1"),
                    unlocked,
                    unlocked_at: time,
                    percent: None,
                },
            ));
        }
    }
    list.sort_by_key(|(order, _)| *order);
    list.into_iter().map(|(_, a)| a).collect()
}

/// A plain string, or one per language with English preferred. (Steam's
/// library page has the user's language, and wins where it has the text.)
fn text_of(display: Option<&Kv>, key: &str) -> String {
    let Some(v) = display.and_then(|d| d.get(key)) else {
        return String::new();
    };
    let text = match v {
        Kv::Str(s) => Some(s.as_str()),
        Kv::Map(_) => v.str("english").or_else(|| {
            v.entries()
                .filter(|(k, _)| *k != "token")
                .find_map(|(k, _)| v.str(k))
        }),
    };
    text.unwrap_or_default().trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn write(path: PathBuf, bytes: impl AsRef<[u8]>) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    /// Binary KeyValues, as Steam writes them. Numbers are int32.
    fn binary(v: &Value) -> Vec<u8> {
        fn map(out: &mut Vec<u8>, m: &serde_json::Map<String, Value>) {
            for (k, v) in m {
                let mut entry = |tag: u8| {
                    out.push(tag);
                    out.extend(k.as_bytes());
                    out.push(0);
                };
                match v {
                    Value::Object(m) => {
                        entry(0);
                        map(out, m);
                    }
                    Value::String(s) => {
                        entry(1);
                        out.extend(s.as_bytes());
                        out.push(0);
                    }
                    n => {
                        entry(2);
                        out.extend((n.as_i64().unwrap() as i32).to_le_bytes());
                    }
                }
            }
            out.push(8);
        }
        let mut out = Vec::new();
        map(&mut out, v.as_object().unwrap());
        out
    }

    struct Fake {
        dir: tempfile::TempDir,
        lib: SteamLibrary,
    }

    impl Fake {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            for account in [11, 22] {
                write(
                    dir.path()
                        .join(format!("userdata/{account}/config/localconfig.vdf")),
                    "",
                );
            }
            write(
                dir.path().join("config/loginusers.vdf"),
                r#""users" { "76561197960265750" { "AccountName" "secretname" "MostRecent" "1" } }"#,
            );
            let lib = SteamLibrary::from_root(dir.path());
            Self { dir, lib }
        }
        fn cache(&self, account: u32, file: &str, v: &Value) {
            write(
                self.dir
                    .path()
                    .join(format!("userdata/{account}/config/librarycache/{file}")),
                v.to_string(),
            );
        }
        fn stats(&self, file: &str, v: &Value) {
            write(self.dir.path().join("appcache/stats").join(file), binary(v));
        }
        fn schema(&self) {
            let a = |id: &str, name: &str, hidden: &str| json!({ "name": id, "display": { "name": { "english": name, "german": "Deutsch", "token": "X" }, "desc": { "english": "Do it" }, "hidden": hidden } });
            self.stats(
                "UserGameStatsSchema_620.bin",
                &json!({ "620": { "stats": {
                    "2": { "type": "ACHIEVEMENTS", "bits": { "31": a("LAST", "Last bit", "0") } },
                    "1": { "type": "ACHIEVEMENTS", "bits": { "0": a("WAKE", "Wake Up Call", "0"), "1": a("SECRET", "Lunacy", "1"), "10": a("TIMED", "Timed", "0"), "2": { "name": "OLD", "archived": 1 } } },
                    "9": { "type": "INT", "name": "deaths" },
                } } }),
            );
        }
        fn earned(&self) {
            self.stats(
                "UserGameStats_22_620.bin",
                // Bit 31 makes the number negative; bit 10 has only a time.
                &json!({ "cache": { "crc": 5, "1": { "data": 1, "AchievementTimes": { "0": 1_600_000_000, "10": 1_650_000_000 } }, "2": { "data": i32::MIN } } }),
            );
        }
    }

    #[test]
    fn the_games_own_files_give_every_achievement() {
        let f = Fake::new();
        f.schema();
        assert_eq!(
            achievements(&f.lib, 620),
            None,
            "a list alone doesn't say what's unlocked"
        );
        // Someone else's on this PC: not the signed-in account's.
        f.stats("UserGameStats_11_620.bin", &json!({ "cache": {} }));
        assert_eq!(achievements(&f.lib, 620), None);
        f.earned();
        let a = achievements(&f.lib, 620).unwrap();
        assert_eq!((a.unlocked, a.total), (3, 4), "a withdrawn one isn't owed");
        let rows: Vec<_> = a
            .list
            .iter()
            .map(|a| {
                (
                    a.id.as_str(),
                    a.name.as_str(),
                    a.unlocked,
                    a.unlocked_at,
                    a.hidden,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("WAKE", "Wake Up Call", true, 1_600_000_000, false),
                ("SECRET", "Lunacy", false, 0, true),
                ("TIMED", "Timed", true, 1_650_000_000, false),
                ("LAST", "Last bit", true, 0, false),
            ]
        );
        assert!(a.list.iter().all(|a| a.percent.is_none()));
    }

    fn page() -> Value {
        let a = |id: &str, name: &str, done: bool, pct: f64| json!({ "strID": id, "strName": name, "strDescription": "", "bAchieved": done, "rtUnlocked": if done { 1_700_000_000 } else { 0 }, "bHidden": false, "flAchieved": pct });
        json!([
            ["badge", { "version": 2, "data": {} }],
            ["achievements", { "version": 2, "data": {
                "vecHighlight": [a("WAKE", "Weckruf", true, 88.5)],
                "vecUnachieved": [a("SECRET", "Wahnsinn", false, 12.25), a("NEW", "Neu", false, 250.0)],
                "vecSomethingNew": [a("WAKE", "Weckruf", true, 88.5), "odd", { "strID": 7 }],
                "nTotal": 5, "nAchieved": 3
            } }]
        ])
    }

    #[test]
    fn the_library_page_adds_language_rarity_and_its_own_counts() {
        let f = Fake::new();
        f.cache(22, "620.json", &page());
        let a = achievements(&f.lib, 620).unwrap();
        assert_eq!((a.unlocked, a.total, a.list.len()), (3, 5, 3));
        f.schema();
        f.earned();
        let a = achievements(&f.lib, 620).unwrap();
        assert_eq!((a.unlocked, a.total, a.list.len()), (3, 5, 5));
        let wake = &a.list[0];
        assert_eq!(
            (wake.name.as_str(), wake.description.as_str()),
            ("Weckruf", "Do it")
        );
        assert_eq!(
            (wake.unlocked_at, wake.percent),
            (1_700_000_000, Some(88.5))
        );
        assert!(a.list[1].hidden, "still a secret");
        assert_eq!(a.list[4].percent, None, "250% isn't a share");
        assert!(!serde_json::to_string(&a).unwrap().contains("secretname"));
    }

    #[test]
    fn progress_covers_every_game_and_fills_in() {
        let f = Fake::new();
        assert!(progress(&f.lib).is_empty());
        f.cache(
            22,
            "achievement_progress.json",
            &json!({ "nVersion": 2, "mapCache": [
                [620, { "appid": 620, "unlocked": 4, "total": 51, "percentage": 7.8, "all_unlocked": false, "vetted": true }],
                [440, { "unlocked": 9, "total": 5 }],
                [10, { "appid": 10, "unlocked": 0, "total": 0 }],
                [1], "odd", { "x": 1 }, [2, null]
            ] }),
        );
        let row = |app_id, unlocked, total| Progress {
            app_id,
            unlocked,
            total,
        };
        assert_eq!(progress(&f.lib), [row(440, 5, 5), row(620, 4, 51)]);
        let a = achievements(&f.lib, 620).unwrap();
        assert_eq!((a.unlocked, a.total, a.list.len()), (4, 51, 0));
        f.schema();
        let a = achievements(&f.lib, 620).unwrap();
        assert!(a.list.is_empty(), "which 4 isn't known");
        assert_eq!(achievements(&f.lib, 10), None, "no achievements");
        // A page from before the game gained more doesn't make it complete.
        f.cache(22, "620.json", &page());
        let a = achievements(&f.lib, 620).unwrap();
        assert_eq!((a.unlocked, a.total), (4, 51));
        // Nobody signed in: nothing to say.
        std::fs::remove_dir_all(f.dir.path().join("userdata")).unwrap();
        assert!(progress(&f.lib).is_empty() && achievements(&f.lib, 620).is_none());
    }

    #[test]
    fn the_outermost_level_may_be_left_open() {
        let mut open = binary(&json!({ "cache": { "1": { "data": 1 } } }));
        let closed = parse_binary_kv(&open);
        assert_eq!(open.pop(), Some(8));
        assert_eq!(parse_binary_kv(&open), closed);
        assert!(closed.is_some());
        open.pop();
        assert_eq!(parse_binary_kv(&open), None, "cut short");
        assert_eq!(parse_binary_kv(b""), None);
    }

    #[test]
    fn damaged_files_are_left_out() {
        let f = Fake::new();
        f.schema();
        f.earned();
        let whole = achievements(&f.lib, 620);
        for bad in [
            "",
            "[",
            "{}",
            "[]",
            "[[\"achievements\"]]",
            "[[\"achievements\",{\"data\":[]}]]",
        ] {
            write(
                f.dir
                    .path()
                    .join("userdata/22/config/librarycache/620.json"),
                bad,
            );
            write(
                f.dir
                    .path()
                    .join("userdata/22/config/librarycache/achievement_progress.json"),
                bad,
            );
            assert_eq!(achievements(&f.lib, 620), whole, "{bad}");
        }
        // Cut anywhere, or with any byte flipped: never a panic.
        for file in ["UserGameStatsSchema_620.bin", "UserGameStats_22_620.bin"] {
            let path = f.dir.path().join("appcache/stats").join(file);
            let good = std::fs::read(&path).unwrap();
            for n in 0..good.len() {
                std::fs::write(&path, &good[..n]).unwrap();
                let _ = achievements(&f.lib, 620);
                let mut bad = good.clone();
                bad[n] ^= 0xff;
                std::fs::write(&path, &bad).unwrap();
                let _ = achievements(&f.lib, 620);
            }
            std::fs::write(&path, &good).unwrap();
        }
    }
}
