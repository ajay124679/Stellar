//! Read-only access to Steam's local library files, for plugins with the
//! `library` permission.
//!
//! Everything comes from files Steam itself keeps on disk:
//!
//! * `steamapps/libraryfolders.vdf`: where each library folder is;
//! * `steamapps/appmanifest_<id>.acf`: an installed game's name, folder and
//!   size, with its depots (DLC depots carry a `dlcappid`);
//! * `steamapps/workshop/appworkshop_<id>.acf`: Workshop content size;
//! * `steamapps/shadercache/<id>/`: the game's shader cache, measured.
//!
//! Nothing here writes, and nothing talks to Steam or Valve's servers.
//! Plugins get sizes, a drive and a folder *name*, never full paths, since
//! paths can contain the user's name.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;

/// Steam's KeyValues text format (`.vdf`, `.acf`), parsed into a tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kv {
    Str(String),
    Map(BTreeMap<String, Kv>),
}

impl Kv {
    /// Case-insensitive child lookup (Steam isn't consistent about case).
    pub fn get(&self, key: &str) -> Option<&Kv> {
        match self {
            Kv::Map(m) => m
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Kv::Str(_) => None,
        }
    }

    pub fn str(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Kv::Str(s) => Some(s),
            Kv::Map(_) => None,
        }
    }

    pub fn u64(&self, key: &str) -> Option<u64> {
        self.str(key)?.trim().parse().ok()
    }

    pub fn entries(&self) -> impl Iterator<Item = (&String, &Kv)> {
        let map = match self {
            Kv::Map(m) => Some(m),
            Kv::Str(_) => None,
        };
        map.into_iter().flatten()
    }
}

/// The largest KeyValues file read. Lossy decoding can grow it a little.
const MAX_KV: usize = 16 * 1024 * 1024;

/// Parse KeyValues text. Unknown or malformed input gives `None`; the
/// files are Steam's, but a plugin must never be able to crash the host
/// through them, so depth and size are bounded.
pub fn parse_kv(text: &str) -> Option<Kv> {
    if text.len() > 2 * MAX_KV {
        return None;
    }
    let mut tokens = Tokens {
        chars: text.chars().peekable(),
    };
    let mut root = BTreeMap::new();
    parse_map(&mut tokens, &mut root, 0, true)?;
    Some(Kv::Map(root))
}

struct Tokens<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

enum Token {
    Str(String),
    Open,
    Close,
}

impl Tokens<'_> {
    fn next(&mut self) -> Option<Option<Token>> {
        loop {
            match self.chars.peek().copied() {
                None => return Some(None),
                Some(c) if c.is_whitespace() => {
                    self.chars.next();
                }
                Some('/') => {
                    // `// comment` to end of line.
                    self.chars.next();
                    if self.chars.next() != Some('/') {
                        return None;
                    }
                    for c in self.chars.by_ref() {
                        if c == '\n' {
                            break;
                        }
                    }
                }
                Some('{') => {
                    self.chars.next();
                    return Some(Some(Token::Open));
                }
                Some('}') => {
                    self.chars.next();
                    return Some(Some(Token::Close));
                }
                Some('"') => {
                    self.chars.next();
                    let mut s = String::new();
                    loop {
                        match self.chars.next()? {
                            '"' => break,
                            '\\' => match self.chars.next()? {
                                'n' => s.push('\n'),
                                't' => s.push('\t'),
                                other => s.push(other),
                            },
                            c => s.push(c),
                        }
                    }
                    return Some(Some(Token::Str(s)));
                }
                Some(_) => {
                    // Unquoted token (rare, but legal).
                    let mut s = String::new();
                    while let Some(&c) = self.chars.peek() {
                        if c.is_whitespace() || c == '{' || c == '}' || c == '"' {
                            break;
                        }
                        s.push(c);
                        self.chars.next();
                    }
                    return Some(Some(Token::Str(s)));
                }
            }
        }
    }
}

fn parse_map(
    t: &mut Tokens<'_>,
    into: &mut BTreeMap<String, Kv>,
    depth: usize,
    top: bool,
) -> Option<()> {
    if depth > 32 {
        return None;
    }
    loop {
        let key = match t.next()? {
            None if top => return Some(()),
            None => return None,
            Some(Token::Close) if !top => return Some(()),
            Some(Token::Str(k)) => k,
            Some(_) => return None,
        };
        let value = match t.next()?? {
            Token::Str(v) => Kv::Str(v),
            Token::Open => {
                let mut m = BTreeMap::new();
                parse_map(t, &mut m, depth + 1, false)?;
                Kv::Map(m)
            }
            Token::Close => return None,
        };
        into.insert(key, value);
    }
}

/// Parse binary KeyValues (`appcache/stats/*.bin`) into the same tree, with
/// every number as text. Whole files only: one cut short gives `None`.
pub(crate) fn parse_binary_kv(data: &[u8]) -> Option<Kv> {
    fn map(data: &[u8], at: &mut usize, depth: usize) -> Option<BTreeMap<String, Kv>> {
        if depth > 32 {
            return None;
        }
        let bytes = |at: &mut usize, n: usize| {
            let b = data.get(*at..at.checked_add(n)?)?;
            *at += n;
            Some(b)
        };
        let text = |at: &mut usize| {
            let n = data.get(*at..)?.iter().position(|b| *b == 0)?;
            let s = String::from_utf8_lossy(&data[*at..*at + n]).into_owned();
            *at += n + 1;
            Some(s)
        };
        let mut into = BTreeMap::new();
        loop {
            // Not every file closes its outermost level.
            if depth == 0 && *at == data.len() && !into.is_empty() {
                return Some(into);
            }
            let tag = bytes(at, 1)?[0];
            if tag == 0x08 || tag == 0x0b {
                return Some(into);
            }
            let key = text(at)?;
            let value = match tag {
                0x00 => Kv::Map(map(data, at, depth + 1)?),
                0x01 => Kv::Str(text(at)?),
                // An int32, given unsigned: these hold bit fields and times.
                0x02 | 0x04 | 0x06 => {
                    Kv::Str(u32::from_le_bytes(bytes(at, 4)?.try_into().ok()?).to_string())
                }
                0x03 => Kv::Str(f32::from_le_bytes(bytes(at, 4)?.try_into().ok()?).to_string()),
                0x07 | 0x0a => {
                    Kv::Str(u64::from_le_bytes(bytes(at, 8)?.try_into().ok()?).to_string())
                }
                _ => return None,
            };
            into.insert(key, value);
        }
    }
    map(data, &mut 0, 0).map(Kv::Map)
}

/// Like [`read_kv`] for `localconfig.vdf`, which is larger and can hold text
/// that isn't valid UTF-8 (friends' old names).
pub(crate) fn read_kv_lossy(path: &Path) -> Option<Kv> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_KV as u64 {
        return None;
    }
    parse_kv(&String::from_utf8_lossy(&std::fs::read(path).ok()?))
}

pub(crate) fn read_kv(path: &Path) -> Option<Kv> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 4 * 1024 * 1024 {
        return None;
    }
    parse_kv(&std::fs::read_to_string(path).ok()?)
}

/// What the `library` permission reveals about one installed game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSize {
    pub app_id: u32,
    pub name: String,
    /// The game's folder name inside `steamapps/common`, not a full path.
    pub folder: String,
    /// `C:` style on Windows; otherwise the library's position, "1", "2", …
    pub drive: String,
    /// Everything below, as Steam counts it plus what Steam doesn't count.
    pub total_bytes: u64,
    pub game_bytes: u64,
    pub dlc_bytes: u64,
    pub workshop_bytes: u64,
    pub shader_cache_bytes: u64,
}

/// Steam's library folders, found from its install root.
#[derive(Debug, Clone)]
pub struct SteamLibrary {
    /// Steam's own folder.
    root: PathBuf,
    /// Each library's `steamapps` folder, in Steam's order.
    steamapps: Vec<PathBuf>,
}

impl SteamLibrary {
    /// Libraries listed by `<root>/steamapps/libraryfolders.vdf`, or just
    /// the root's own `steamapps` when that file is missing.
    pub fn from_root(root: &Path) -> Self {
        let main = root.join("steamapps");
        let mut steamapps = Vec::new();
        if let Some(kv) = read_kv(&main.join("libraryfolders.vdf"))
            && let Some(folders) = kv
                .get("libraryfolders")
                .or_else(|| kv.get("LibraryFolders"))
        {
            let mut listed: Vec<(u32, PathBuf)> = folders
                .entries()
                .filter_map(|(k, v)| {
                    let index = k.parse::<u32>().ok()?;
                    // Current format: { "path" "…" }; old format: "1" "D:\\Games".
                    let path = match v {
                        Kv::Map(_) => v.str("path")?.to_owned(),
                        Kv::Str(s) => s.clone(),
                    };
                    Some((index, PathBuf::from(path).join("steamapps")))
                })
                .collect();
            listed.sort_by_key(|(i, _)| *i);
            steamapps.extend(listed.into_iter().map(|(_, p)| p));
        }
        if !steamapps.iter().any(|p| same_dir(p, &main)) {
            steamapps.insert(0, main);
        }
        steamapps.retain(|p| p.is_dir());
        Self {
            root: root.to_owned(),
            steamapps,
        }
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn steamapps(&self) -> &[PathBuf] {
        &self.steamapps
    }

    /// Find Steam on this machine: where it's running from, where Windows
    /// recorded it, or its usual install locations.
    pub fn discover() -> Option<Self> {
        candidate_roots()
            .into_iter()
            .find(|r| r.join("steamapps").is_dir())
            .map(|r| Self::from_root(&r))
    }

    fn manifest(&self, app_id: u32) -> Option<(usize, PathBuf, Kv)> {
        self.steamapps.iter().enumerate().find_map(|(i, dir)| {
            let path = dir.join(format!("appmanifest_{app_id}.acf"));
            read_kv(&path).map(|kv| (i, dir.clone(), kv))
        })
    }

    /// Size on disk for an installed game, or `None` if it isn't installed.
    pub fn app_size(&self, app_id: u32) -> Option<AppSize> {
        let (index, steamapps, kv) = self.manifest(app_id)?;
        let state = kv.get("AppState")?;
        let folder = state.str("installdir").unwrap_or_default().to_owned();
        let size_on_disk = state.u64("SizeOnDisk").unwrap_or(0);
        let dlc_bytes: u64 = state
            .get("InstalledDepots")
            .map(|depots| {
                depots
                    .entries()
                    .filter(|(_, d)| d.get("dlcappid").is_some())
                    .filter_map(|(_, d)| d.u64("size"))
                    .sum()
            })
            .unwrap_or(0);
        let workshop_bytes = read_kv(
            &steamapps
                .join("workshop")
                .join(format!("appworkshop_{app_id}.acf")),
        )
        .and_then(|w| w.get("AppWorkshop")?.u64("SizeOnDisk"))
        .unwrap_or(0);
        let shader_cache_bytes = dir_size(&steamapps.join("shadercache").join(app_id.to_string()));
        let game_bytes = size_on_disk.saturating_sub(dlc_bytes);
        Some(AppSize {
            app_id,
            name: state.str("name").unwrap_or_default().to_owned(),
            folder,
            drive: drive_of(&steamapps).unwrap_or_else(|| (index + 1).to_string()),
            total_bytes: size_on_disk + workshop_bytes + shader_cache_bytes,
            game_bytes,
            dlc_bytes,
            workshop_bytes,
            shader_cache_bytes,
        })
    }

    /// The game's install folder, for opening it on the host. Only ever a
    /// folder inside a Steam library's `steamapps/common`.
    pub fn install_dir(&self, app_id: u32) -> Option<PathBuf> {
        let (_, steamapps, kv) = self.manifest(app_id)?;
        let folder = kv.get("AppState")?.str("installdir")?;
        // installdir is a single folder name; refuse anything that walks out.
        if folder.is_empty() || folder.contains(['/', '\\']) || folder == "." || folder == ".." {
            return None;
        }
        let dir = steamapps.join("common").join(folder);
        dir.is_dir().then_some(dir)
    }
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// `C:` for a Windows path, `None` elsewhere.
fn drive_of(path: &Path) -> Option<String> {
    let s = path.to_string_lossy();
    let mut chars = s.chars();
    match (chars.next(), chars.next()) {
        (Some(letter), Some(':')) if letter.is_ascii_alphabetic() => {
            Some(format!("{}:", letter.to_ascii_uppercase()))
        }
        _ => None,
    }
}

/// Total size of the files under `dir`, without following links, stopping
/// after a bounded number of entries so a huge folder can't stall the host.
fn dir_size(dir: &Path) -> u64 {
    const MAX_ENTRIES: usize = 50_000;
    let mut total = 0u64;
    let mut seen = 0usize;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                return total;
            }
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file() {
                total += entry.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    total
}

/// Steam's `steamui` folder (its client UI bundles): under `explicit` if
/// given, else the first Steam install found that has one.
pub fn steamui_dir(explicit: Option<&Path>) -> Option<PathBuf> {
    let has = |root: &Path| {
        let d = root.join("steamui");
        d.is_dir().then_some(d)
    };
    match explicit {
        Some(root) => has(root),
        None => candidate_roots().iter().find_map(|r| has(r)),
    }
}

fn candidate_roots() -> Vec<PathBuf> {
    use stellar_core::discovery::{self, DiscoveryConfig, SystemProcesses};
    let mut roots = Vec::new();
    if let Some(r) = discovery::installed_steam_root() {
        roots.push(r);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "windows") {
        for var in ["ProgramFiles(x86)", "ProgramFiles"] {
            if let Some(p) = std::env::var_os(var) {
                roots.push(PathBuf::from(p).join("Steam"));
            }
        }
    } else if cfg!(target_os = "macos") {
        if let Some(h) = &home {
            roots.push(h.join("Library/Application Support/Steam"));
        }
    } else if let Some(h) = &home {
        roots.push(h.join(".local/share/Steam"));
        roots.push(h.join(".steam/steam"));
        roots.push(h.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"));
    }
    // Last, where a running Steam says it lives (costs a process scan).
    if !roots.iter().any(|r| r.join("steamapps").is_dir())
        && let Some(r) = discovery::scan(&SystemProcesses, &DiscoveryConfig::default()).steam_root
    {
        roots.push(r);
    }
    roots
}

/// The machine's Steam library, looked up at most once a minute so a plugin
/// asking about every game page doesn't rescan the disk each time.
pub fn cached() -> Option<SteamLibrary> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static CACHE: Mutex<Option<(Instant, Option<SteamLibrary>)>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    match &*cache {
        Some((at, lib)) if at.elapsed() < Duration::from_secs(60) => lib.clone(),
        _ => {
            let lib = SteamLibrary::discover();
            *cache = Some((Instant::now(), lib.clone()));
            lib
        }
    }
}

/// Open a folder in the system file manager.
pub fn open_folder(dir: &Path) -> std::io::Result<()> {
    let (program, args): (&str, Vec<&std::ffi::OsStr>) = if cfg!(target_os = "windows") {
        ("explorer", vec![dir.as_os_str()])
    } else if cfg!(target_os = "macos") {
        ("open", vec![dir.as_os_str()])
    } else {
        ("xdg-open", vec![dir.as_os_str()])
    };
    std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        // Reap the launcher when it exits so it doesn't linger as a zombie.
        .map(|mut child| {
            std::thread::spawn(move || child.wait());
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn parses_keyvalues_with_escapes_comments_and_nesting() {
        let kv = parse_kv(
            "// written by Steam\n\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"label\"\t\t\"say \\\"hi\\\"\"\n\t}\n}\n",
        )
        .unwrap();
        let lib = kv.get("LIBRARYFOLDERS").unwrap().get("0").unwrap();
        assert_eq!(lib.str("path"), Some(r"C:\Program Files (x86)\Steam"));
        assert_eq!(lib.str("label"), Some("say \"hi\""));
        assert!(parse_kv("\"a\" { \"b\" ").is_none(), "unterminated");
        assert!(parse_kv("\"a\" }").is_none(), "stray brace");
        let deep = "\"a\" {".repeat(40) + &"}".repeat(40);
        assert!(parse_kv(&deep).is_none(), "depth is bounded");
    }

    /// A fake Steam with two libraries; the game is in the second one.
    fn fake_steam() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Steam");
        let lib2 = dir.path().join("Games");
        write(
            &root.join("steamapps/libraryfolders.vdf"),
            &format!(
                "\"libraryfolders\"\n{{\n \"0\" {{ \"path\" \"{}\" }}\n \"1\" {{ \"path\" \"{}\" }}\n}}\n",
                root.display().to_string().replace('\\', "\\\\"),
                lib2.display().to_string().replace('\\', "\\\\")
            ),
        );
        write(
            &lib2.join("steamapps/appmanifest_620.acf"),
            "\"AppState\"\n{\n \"appid\" \"620\"\n \"name\" \"Portal 2\"\n \"installdir\" \"Portal 2\"\n \"SizeOnDisk\" \"13000\"\n \"InstalledDepots\"\n {\n  \"621\" { \"manifest\" \"1\" \"size\" \"10000\" }\n  \"630\" { \"manifest\" \"2\" \"size\" \"3000\" \"dlcappid\" \"630\" }\n }\n}\n",
        );
        std::fs::create_dir_all(lib2.join("steamapps/common/Portal 2")).unwrap();
        write(
            &lib2.join("steamapps/workshop/appworkshop_620.acf"),
            "\"AppWorkshop\" { \"appid\" \"620\" \"SizeOnDisk\" \"500\" }",
        );
        write(
            &lib2.join("steamapps/shadercache/620/a/cache.bin"),
            &"x".repeat(40),
        );
        write(
            &lib2.join("steamapps/shadercache/620/b.bin"),
            &"y".repeat(2),
        );
        (dir, root)
    }

    #[test]
    fn sizes_an_installed_game_across_libraries() {
        let (_d, root) = fake_steam();
        let lib = SteamLibrary::from_root(&root);
        let size = lib.app_size(620).unwrap();
        assert_eq!(size.name, "Portal 2");
        assert_eq!(size.folder, "Portal 2");
        assert_eq!(size.game_bytes, 10_000);
        assert_eq!(size.dlc_bytes, 3_000);
        assert_eq!(size.workshop_bytes, 500);
        assert_eq!(size.shader_cache_bytes, 42);
        assert_eq!(size.total_bytes, 13_000 + 500 + 42);
        if !cfg!(windows) {
            assert_eq!(size.drive, "2", "second library");
        }
        assert!(lib.install_dir(620).unwrap().ends_with("common/Portal 2"));
        assert!(lib.app_size(999).is_none(), "not installed");
    }

    #[test]
    fn install_dir_never_leaves_the_library() {
        let (_d, root) = fake_steam();
        write(
            &root.join("steamapps/appmanifest_1.acf"),
            "\"AppState\" { \"installdir\" \"..\" \"SizeOnDisk\" \"1\" }",
        );
        write(
            &root.join("steamapps/appmanifest_2.acf"),
            "\"AppState\" { \"installdir\" \"../../etc\" \"SizeOnDisk\" \"1\" }",
        );
        let lib = SteamLibrary::from_root(&root);
        assert!(lib.install_dir(1).is_none());
        assert!(lib.install_dir(2).is_none());
    }

    #[test]
    fn drive_letters() {
        assert_eq!(
            drive_of(Path::new(r"d:\SteamLibrary\steamapps")).as_deref(),
            Some("D:")
        );
        assert_eq!(drive_of(Path::new("/home/me/.steam")), None);
    }
}
