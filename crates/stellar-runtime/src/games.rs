//! The games Steam knows on this machine, with names and playtime, for
//! plugins with the `library` permission (`stellar.steam.games()`).
//!
//! Read from files Steam keeps on disk, never from Steam or Valve's servers:
//!
//! * `steamapps/appmanifest_<id>.acf` in every library: what's installed;
//! * `userdata/<account>/config/localconfig.vdf`: minutes played in all and
//!   in the last two weeks, and when each game was last played;
//! * `config/loginusers.vdf`: which account signed in last;
//! * `appcache/appinfo.vdf`: names, and what is a game rather than a tool.
//!
//! `localconfig.vdf` holds much else (friends, settings). Only those three
//! numbers leave this module, and the account is reduced to an opaque key,
//! so a plugin can keep two people's history apart without learning who they
//! are.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::Serialize;

use crate::library::{Kv, SteamLibrary, read_kv, read_kv_lossy};

/// One game, as plugins see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub app_id: u32,
    pub name: String,
    pub installed: bool,
    pub playtime_minutes: u64,
    /// Steam's own rolling "last two weeks".
    pub recent_minutes: u64,
    /// Unix seconds, 0 when never played.
    pub last_played: u64,
    /// The game's portrait cover in Steam's image cache, as `<id>/…`. Steam's
    /// windows load it from `/assets/<cover>`.
    pub cover: Option<String>,
}

/// The answer to `stellar.steam.games()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Games {
    /// Tells accounts on this PC apart; not the account's ID.
    pub account: String,
    pub games: Vec<Game>,
}

/// SteamID64 of account 0 in the public universe.
const ID64_BASE: u64 = 76_561_197_960_265_728;

#[derive(Debug, Default, Clone, Copy)]
struct Played {
    total: u64,
    recent: u64,
    last: u64,
}

/// Every game that's installed or that Steam has a record of the signed-in
/// account playing, by name.
pub fn games(lib: &SteamLibrary) -> Games {
    let account = current_account(lib.root());
    let played = account
        .map(|a| playtimes(lib.root(), a))
        .unwrap_or_default();
    let installed = lib.installed();

    let ids: HashSet<u32> = installed.keys().chain(played.keys()).copied().collect();
    let info = app_info(&lib.root().join("appcache/appinfo.vdf"), &ids);

    let mut games: Vec<Game> = ids
        .into_iter()
        .filter_map(|id| {
            let known = info.get(&id);
            // Tools, runtimes, soundtracks and the like aren't games. With no
            // record of the kind, Steam's own runtimes go by name.
            if known.is_some_and(|i| !i.is_game()) {
                return None;
            }
            let name = known
                .map(|i| i.name.clone())
                .filter(|n| !n.is_empty())
                .or_else(|| installed.get(&id).cloned())
                .filter(|n| !n.is_empty() && (known.is_some() || !is_runtime(id, n)))?;
            let p = played.get(&id).copied().unwrap_or_default();
            Some(Game {
                app_id: id,
                name,
                installed: installed.contains_key(&id),
                playtime_minutes: p.total,
                recent_minutes: p.recent,
                last_played: p.last,
                cover: cover(lib.root(), id),
            })
        })
        .collect();
    games.sort_by_cached_key(|g| (g.name.to_lowercase(), g.app_id));
    Games {
        account: account.map(opaque).unwrap_or_default(),
        games,
    }
}

/// The account that signed in last, else the one whose settings changed last.
pub(crate) fn current_account(root: &Path) -> Option<u32> {
    let userdata = root.join("userdata");
    let config = |id: u32| userdata.join(id.to_string()).join("config/localconfig.vdf");
    let recent = read_kv(&root.join("config/loginusers.vdf"))
        .as_ref()
        .and_then(|kv| kv.get("users"))
        .and_then(|users| {
            users.entries().find_map(|(id64, user)| {
                (user.str("MostRecent") == Some("1"))
                    .then(|| id64.parse::<u64>().ok()?.checked_sub(ID64_BASE))
                    .flatten()
                    .and_then(|id| u32::try_from(id).ok())
            })
        });
    if let Some(id) = recent
        && config(id).is_file()
    {
        return Some(id);
    }
    std::fs::read_dir(&userdata)
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter(|id| *id != 0)
        .filter_map(|id| {
            let changed = std::fs::metadata(config(id)).ok()?.modified().ok()?;
            Some((changed, id))
        })
        .max()
        .map(|(_, id)| id)
}

fn playtimes(root: &Path, account: u32) -> HashMap<u32, Played> {
    let path = root
        .join("userdata")
        .join(account.to_string())
        .join("config/localconfig.vdf");
    let Some(kv) = read_kv_lossy(&path) else {
        return HashMap::new();
    };
    let apps = ["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"]
        .iter()
        .try_fold(&kv, |at, key| at.get(key));
    apps.into_iter()
        .flat_map(Kv::entries)
        .filter_map(|(id, app)| {
            let p = Played {
                total: app.u64("Playtime").unwrap_or(0),
                recent: app.u64("Playtime2wks").unwrap_or(0),
                last: app.u64("LastPlayed").unwrap_or(0),
            };
            // Steam also keeps cloud and settings entries here for things
            // never played.
            (p.total > 0 || p.last > 0).then_some((id.parse().ok()?, p))
        })
        .collect()
}

/// FNV-1a of the account number: stable, and not something to look a person
/// up by at a glance. Not a secret: it only has to tell accounts apart.
fn opaque(account: u32) -> String {
    let hash = format!("stellar-account:{account}")
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("{hash:016x}")
}

/// The cover Steam cached: `<id>/library_600x900.jpg`, or for newer games
/// one folder down, under a hash.
fn cover(root: &Path, id: u32) -> Option<String> {
    const FILES: [&str; 2] = ["library_600x900.jpg", "library_capsule.jpg"];
    let cache = root.join("appcache/librarycache");
    let dir = cache.join(id.to_string());
    let direct = FILES.iter().find(|f| dir.join(f).is_file());
    if let Some(f) = direct {
        return Some(format!("{id}/{f}"));
    }
    std::fs::read_dir(&dir).ok()?.flatten().find_map(|e| {
        let sub = e.file_name().into_string().ok()?;
        let f = FILES.iter().find(|f| e.path().join(f).is_file())?;
        // Into a web address: only the hashes Steam uses.
        sub.bytes()
            .all(|b| b.is_ascii_alphanumeric())
            .then(|| format!("{id}/{sub}/{f}"))
    })
}

/// Steam's redistributables, Proton and the Linux runtimes.
fn is_runtime(id: u32, name: &str) -> bool {
    id == 228_980
        || name.starts_with("Proton ")
        || name.starts_with("Steam Linux Runtime")
        || name.starts_with("Steamworks Common")
}

// ── appinfo.vdf ─────────────────────────────────────────────────────────

/// A name and kind from Steam's app cache.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct AppInfo {
    name: String,
    kind: String,
}

impl AppInfo {
    fn is_game(&self) -> bool {
        matches!(
            self.kind.to_ascii_lowercase().as_str(),
            "game" | "demo" | "beta" | "mod" | ""
        )
    }
}

type Stamp = (PathBuf, u64, Option<SystemTime>);
/// What the file said when it had that stamp; `None` for ids it didn't have.
type Seen = (Stamp, HashMap<u32, Option<AppInfo>>);

/// Names and kinds for `ids`. The file covers every app Steam ever looked
/// at, so what was asked for is remembered until the file changes.
fn app_info(path: &Path, ids: &HashSet<u32>) -> HashMap<u32, AppInfo> {
    static CACHE: Mutex<Option<Seen>> = Mutex::new(None);
    let Ok(meta) = std::fs::metadata(path) else {
        return HashMap::new();
    };
    let stamp = (path.to_owned(), meta.len(), meta.modified().ok());
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if cache.as_ref().is_none_or(|(s, _)| *s != stamp) {
        *cache = Some((stamp, HashMap::new()));
    }
    let Some((_, seen)) = cache.as_mut() else {
        return HashMap::new();
    };
    let missing: HashSet<u32> = ids
        .iter()
        .filter(|i| !seen.contains_key(i))
        .copied()
        .collect();
    if !missing.is_empty() {
        let mut found = read_app_info(path, &missing).unwrap_or_else(|| {
            tracing::warn!("could not read Steam's app names (appinfo.vdf); using install names");
            HashMap::new()
        });
        seen.extend(missing.into_iter().map(|id| (id, found.remove(&id))));
    }
    ids.iter()
        .filter_map(|id| Some((*id, seen.get(id)?.clone()?)))
        .collect()
}

/// Bytes after an entry's own id and size, before its data: state, updated,
/// token, two SHA-1s, change number.
const ENTRY_HEADER: u64 = 60;
const MAX_ENTRY: u64 = 16 * 1024 * 1024;
const MAX_STRINGS: u64 = 64 * 1024 * 1024;

/// How an entry names its keys.
enum Keys {
    /// Written out (v40).
    Inline,
    /// Numbers into a table at the end of the file (v41): the ones we want.
    Table {
        appinfo: u32,
        common: u32,
        name: u32,
        kind: u32,
    },
}

/// Walk Steam's binary app cache, reading only the entries wanted. `None` for
/// a version this doesn't know or a file that doesn't add up.
fn read_app_info(path: &Path, wanted: &HashSet<u32>) -> Option<HashMap<u32, AppInfo>> {
    let file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let mut r = BufReader::with_capacity(64 * 1024, file);
    let (keys, end) = match read_u32(&mut r)? {
        0x0756_4428 => {
            read_u32(&mut r)?;
            (Keys::Inline, len)
        }
        0x0756_4429 => {
            read_u32(&mut r)?;
            let table = read_u64(&mut r)?;
            let start = r.stream_position().ok()?;
            let keys = read_keys(&mut r, table, len)?;
            r.seek(SeekFrom::Start(start)).ok()?;
            (keys, table)
        }
        _ => return None,
    };
    let mut out = HashMap::new();
    let mut at = r.stream_position().ok()?;
    while at + 8 <= end && out.len() < wanted.len() {
        let id = read_u32(&mut r)?;
        if id == 0 {
            break;
        }
        let size = u64::from(read_u32(&mut r)?);
        at += 8 + size;
        if size < ENTRY_HEADER || at > end {
            return None;
        }
        if wanted.contains(&id) && size <= MAX_ENTRY {
            let mut data = vec![0; usize::try_from(size).ok()?];
            r.read_exact(&mut data).ok()?;
            // One entry that can't be read doesn't spoil the rest.
            if let Some(info) = common_of(data.get(ENTRY_HEADER as usize..)?, &keys) {
                out.insert(id, info);
            }
        } else {
            r.seek_relative(i64::try_from(size).ok()?).ok()?;
        }
    }
    Some(out)
}

fn read_u32(r: &mut impl Read) -> Option<u32> {
    let mut b = [0; 4];
    r.read_exact(&mut b).ok()?;
    Some(u32::from_le_bytes(b))
}

fn read_u64(r: &mut impl Read) -> Option<u64> {
    let mut b = [0; 8];
    r.read_exact(&mut b).ok()?;
    Some(u64::from_le_bytes(b))
}

fn read_keys(r: &mut (impl Read + Seek), table: u64, len: u64) -> Option<Keys> {
    if table + 4 > len || len - table > MAX_STRINGS {
        return None;
    }
    r.seek(SeekFrom::Start(table)).ok()?;
    read_u32(r)?; // how many strings follow
    let mut bytes = Vec::new();
    r.read_to_end(&mut bytes).ok()?;
    let find = |want: &str| {
        bytes
            .split(|b| *b == 0)
            .position(|s| s == want.as_bytes())
            .and_then(|i| u32::try_from(i).ok())
    };
    Some(Keys::Table {
        appinfo: find("appinfo")?,
        common: find("common")?,
        name: find("name")?,
        kind: find("type")?,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Key {
    AppInfo,
    Common,
    Name,
    Kind,
    Other,
}

/// `appinfo/common/{name,type}` from one entry's binary KeyValues.
fn common_of(data: &[u8], keys: &Keys) -> Option<AppInfo> {
    let mut at = 0usize;
    let cstr = |at: &mut usize| -> Option<&[u8]> {
        let rest = data.get(*at..)?;
        let n = rest.iter().position(|b| *b == 0)?;
        *at += n + 1;
        Some(&rest[..n])
    };
    let mut path: Vec<Key> = Vec::new();
    let mut info = AppInfo::default();
    while let Some(&tag) = data.get(at) {
        at += 1;
        if tag == 0x08 || tag == 0x0b {
            // Leaving `common` ends the search; so does the last brace.
            if path.pop() == Some(Key::Common) && path == [Key::AppInfo] {
                break;
            }
            if path.is_empty() {
                break;
            }
            continue;
        }
        let key = match keys {
            Keys::Inline => match cstr(&mut at)? {
                b"appinfo" => Key::AppInfo,
                b"common" => Key::Common,
                b"name" => Key::Name,
                b"type" => Key::Kind,
                _ => Key::Other,
            },
            Keys::Table {
                appinfo,
                common,
                name,
                kind,
            } => {
                let k = u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?);
                at += 4;
                match k {
                    k if k == *appinfo => Key::AppInfo,
                    k if k == *common => Key::Common,
                    k if k == *name => Key::Name,
                    k if k == *kind => Key::Kind,
                    _ => Key::Other,
                }
            }
        };
        match tag {
            0x00 => {
                if path.len() >= 64 {
                    return None;
                }
                path.push(key);
            }
            0x01 => {
                let value = cstr(&mut at)?;
                if path == [Key::AppInfo, Key::Common] {
                    let text = String::from_utf8_lossy(value).trim().to_owned();
                    match key {
                        Key::Name => info.name = text,
                        Key::Kind => info.kind = text,
                        _ => {}
                    }
                }
            }
            0x02 | 0x03 | 0x04 | 0x06 => at += 4,
            0x07 | 0x0a => at += 8,
            _ => return None,
        }
    }
    (!info.name.is_empty()).then_some(info)
}

impl SteamLibrary {
    /// Installed apps by id, with the name in their manifest.
    fn installed(&self) -> BTreeMap<u32, String> {
        self.steamapps()
            .iter()
            .filter_map(|dir| std::fs::read_dir(dir).ok())
            .flatten()
            .flatten()
            .filter_map(|e| {
                let file = e.file_name();
                let id: u32 = file
                    .to_str()?
                    .strip_prefix("appmanifest_")?
                    .strip_suffix(".acf")?
                    .parse()
                    .ok()?;
                let kv = read_kv(&e.path())?;
                let state = kv.get("AppState")?;
                // Bit 2: fully installed. An update adds bits, never drops it.
                let installed = state.u64("StateFlags").is_none_or(|f| f & 4 != 0);
                installed.then(|| (id, state.str("name").unwrap_or_default().to_owned()))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, bytes: impl AsRef<[u8]>) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    /// An appinfo.vdf in Steam's layout, v40 (inline keys) or v41 (table).
    fn appinfo(v41: bool, apps: &[(u32, &str, &str)]) -> Vec<u8> {
        let table = [
            "appid", "appinfo", "common", "name", "type", "depots", "size",
        ];
        let key = |out: &mut Vec<u8>, k: &str| {
            if v41 {
                let i = table.iter().position(|t| *t == k).unwrap() as u32;
                out.extend(i.to_le_bytes());
            } else {
                out.extend(k.as_bytes());
                out.push(0);
            }
        };
        let mut body = Vec::new();
        for (id, name, kind) in apps {
            let mut d = vec![0x00];
            key(&mut d, "appinfo");
            d.push(0x02);
            key(&mut d, "appid");
            d.extend(id.to_le_bytes());
            // A decoy "name" outside `common`, before it.
            d.push(0x00);
            key(&mut d, "depots");
            d.push(0x01);
            key(&mut d, "name");
            d.extend(b"decoy\0");
            d.push(0x07);
            key(&mut d, "size");
            d.extend(9u64.to_le_bytes());
            d.push(0x08);
            d.push(0x00);
            key(&mut d, "common");
            for (k, v) in [("name", name), ("type", kind)] {
                d.push(0x01);
                key(&mut d, k);
                d.extend(v.as_bytes());
                d.push(0);
            }
            d.extend([0x08, 0x08, 0x08]);
            body.extend(id.to_le_bytes());
            body.extend((60 + d.len() as u32).to_le_bytes());
            body.extend([0u8; 60]);
            body.extend(d);
        }
        body.extend(0u32.to_le_bytes());
        let mut out = Vec::new();
        out.extend(if v41 { 0x0756_4429u32 } else { 0x0756_4428 }.to_le_bytes());
        out.extend(1u32.to_le_bytes());
        if v41 {
            out.extend((16 + body.len() as u64).to_le_bytes());
        }
        out.extend(body);
        if v41 {
            out.extend((table.len() as u32).to_le_bytes());
            for t in table {
                out.extend(t.as_bytes());
                out.push(0);
            }
        }
        out
    }

    const APPS: [(u32, &str, &str); 5] = [
        (5, "Dedicated Server", "Tool"),
        (440, "Team Fortress 2", "game"),
        (620, "Portal 2", "Game"),
        (1493710, "Proton Experimental", "tool"),
        (2280, "Ultimate Doom", "game"),
    ];

    /// Two accounts, one library; the second account signed in last.
    fn fake_steam() -> (tempfile::TempDir, SteamLibrary) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (id, name, flags) in [
            (620, "Portal 2", 4),
            (1493710, "Proton Experimental", 4),
            (999, "Half Downloaded", 1026),
            (777, "Unlisted Game", 6),
        ] {
            write(
                &root.join(format!("steamapps/appmanifest_{id}.acf")),
                format!(
                    "\"AppState\" {{ \"appid\" \"{id}\" \"name\" \"{name}\" \"StateFlags\" \"{flags}\" }}"
                ),
            );
        }
        write(&root.join("appcache/appinfo.vdf"), appinfo(true, &APPS));
        write(
            &root.join("config/loginusers.vdf"),
            format!(
                "\"users\" {{ \"{}\" {{ \"AccountName\" \"secretname\" \"MostRecent\" \"0\" }} \"{}\" {{ \"AccountName\" \"b\" \"MostRecent\" \"1\" }} }}",
                ID64_BASE + 11,
                ID64_BASE + 22
            ),
        );
        for (account, minutes) in [(11, 5), (22, 120)] {
            write(
                &root.join(format!("userdata/{account}/config/localconfig.vdf")),
                [
                    b"\"UserLocalConfigStore\" { \"friends\" { \"1\" { \"name\" \"caf\xe9\" } } ".as_slice(),
                    format!(
                        "\"Software\" {{ \"Valve\" {{ \"Steam\" {{ \"apps\" {{ \
                         \"620\" {{ \"LastPlayed\" \"1700000000\" \"Playtime\" \"{minutes}\" \"Playtime2wks\" \"30\" \"cloud\" {{ \"x\" \"y\" }} }} \
                         \"440\" {{ \"LastPlayed\" \"1600000000\" \"Playtime\" \"60\" }} \
                         \"2280\" {{ \"cloud\" {{ \"last_sync_state\" \"synchronized\" }} }} \
                         \"5\" {{ \"LastPlayed\" \"1\" \"Playtime\" \"9\" }} \
                         \"4000000001\" {{ \"Playtime\" \"77\" }} \
                         }} }} }} }} }}"
                    )
                    .as_bytes(),
                ]
                .concat(),
            );
        }
        let lib = SteamLibrary::from_root(root);
        (dir, lib)
    }

    #[test]
    fn games_come_with_names_and_the_signed_in_accounts_playtime() {
        let (dir, lib) = fake_steam();
        for f in [
            "620/library_600x900.jpg",
            "440/ab12/library_capsule.jpg",
            "777/logo.png",
        ] {
            write(&dir.path().join("appcache/librarycache").join(f), b"");
        }
        let g = games(&lib);
        let game = |id, name: &str, installed, total, recent, last| Game {
            app_id: id,
            name: name.into(),
            installed,
            playtime_minutes: total,
            recent_minutes: recent,
            last_played: last,
            cover: (id != 777).then(|| {
                if id == 620 {
                    "620/library_600x900.jpg"
                } else {
                    "440/ab12/library_capsule.jpg"
                }
                .into()
            }),
        };
        // No tools, runtimes, unfinished downloads, nameless shortcuts or
        // things that only have a cloud entry.
        assert_eq!(
            g.games,
            vec![
                game(620, "Portal 2", true, 120, 30, 1_700_000_000),
                game(440, "Team Fortress 2", false, 60, 0, 1_600_000_000),
                game(777, "Unlisted Game", true, 0, 0, 0),
            ]
        );
        // The other account has a key of its own, and neither is an ID or name.
        let json = serde_json::to_string(&g).unwrap();
        assert_eq!(g.account, opaque(22));
        assert_ne!(opaque(11), opaque(22));
        for private in ["secretname", "caf", &(ID64_BASE + 22).to_string()] {
            assert!(!json.contains(private), "{private}");
        }
        // Without loginusers.vdf, the settings changed last decide.
        std::fs::remove_file(dir.path().join("config/loginusers.vdf")).unwrap();
        assert!([opaque(11), opaque(22)].contains(&games(&lib).account));
    }

    #[test]
    fn works_without_playtime_or_names() {
        let (dir, lib) = fake_steam();
        std::fs::remove_dir_all(dir.path().join("userdata")).unwrap();
        std::fs::write(dir.path().join("appcache/appinfo.vdf"), b"not a cache").unwrap();
        let g = games(&lib);
        assert_eq!(g.account, "");
        let names: Vec<_> = g.games.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Portal 2", "Unlisted Game"], "runtimes go by name");
    }

    #[test]
    fn reads_both_app_cache_versions_and_survives_damage() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("appinfo.vdf");
        let want: HashSet<u32> = [440, 620, 5, 12345].into();
        for v41 in [false, true] {
            let whole = appinfo(v41, &APPS);
            std::fs::write(&path, &whole).unwrap();
            let got = read_app_info(&path, &want).unwrap();
            assert_eq!(got.len(), 3, "12345 isn't there");
            assert_eq!(got[&620].name, "Portal 2");
            assert!(got[&620].is_game() && got[&440].is_game() && !got[&5].is_game());
            // Cut anywhere, or with any byte flipped: never a panic.
            for n in 0..whole.len() {
                std::fs::write(&path, &whole[..n]).unwrap();
                let _ = read_app_info(&path, &want);
                let mut bad = whole.clone();
                bad[n] ^= 0xff;
                std::fs::write(&path, &bad).unwrap();
                let _ = read_app_info(&path, &want);
            }
        }
    }

    /// `STELLAR_APPINFO=/path/to/appinfo.vdf cargo test real_app_cache -- --ignored`
    #[test]
    #[ignore = "needs a real appinfo.vdf"]
    fn real_app_cache() {
        let path = PathBuf::from(std::env::var("STELLAR_APPINFO").unwrap());
        let want: HashSet<u32> = (1..3_000_000).collect();
        let got = read_app_info(&path, &want).unwrap();
        println!("{got:#?}");
        assert!(!got.is_empty());
    }
}
