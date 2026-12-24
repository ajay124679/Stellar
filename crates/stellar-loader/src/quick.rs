//! Quick CSS: the user's own tweaks, on top of whichever theme is on (or
//! none). Two plain files in Stellar's folder, edited in the panel or in any
//! editor:
//!
//! ```text
//! <home>/quick.css       Steam's own windows
//! <home>/quick-web.css   Steam's Store and Community pages
//! ```
//!
//! They're the user's files, so they are only ever written by the panel's
//! editor, whole and atomically, and nothing is added to them. In Steam they
//! are the last stylesheet of each window, after the theme's, and stay so.

use std::path::PathBuf;

use serde::Serialize;
use stellar_core::{Injection, InjectionSet, TargetMatcher, World};

use crate::classes::{self, ClassMap};
use crate::paths::Paths;

/// Largest Quick CSS file accepted. Far beyond hand-written tweaks; a whole
/// theme belongs in `themes/`.
pub const MAX_QUICK_CSS: usize = 256 * 1024;

/// Which pages a Quick CSS file styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum QuickArea {
    Steam,
    Web,
}

impl QuickArea {
    pub const ALL: [QuickArea; 2] = [Self::Steam, Self::Web];

    pub fn file(self, paths: &Paths) -> PathBuf {
        paths.home.join(match self {
            Self::Steam => "quick.css",
            Self::Web => "quick-web.css",
        })
    }

    /// Set ids start with [`stellar_core::LAST_STYLES`], which keeps them
    /// after every other stylesheet.
    pub fn set_id(self) -> &'static str {
        match self {
            Self::Steam => "stellar:quick",
            Self::Web => "stellar:quick-web",
        }
    }
}

impl std::str::FromStr for QuickArea {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "steam" => Ok(Self::Steam),
            "web" => Ok(Self::Web),
            _ => Err(format!("no Quick CSS for \"{s}\"")),
        }
    }
}

/// Both files' contents.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuickCss {
    pub steam: String,
    pub web: String,
    /// Why a file that's there couldn't be read. Its text above is empty then,
    /// and it isn't written over until it can be read.
    unread: [Option<String>; 2],
}

impl QuickCss {
    /// Read both files; a missing one is empty. The message says what's
    /// wrong with one that can't be used (the other still is).
    pub fn load(paths: &Paths) -> (Self, Option<String>) {
        let mut unread = [None, None];
        let mut read = |area: QuickArea| {
            let file = area.file(paths);
            let r = match std::fs::metadata(&file) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return String::new(),
                Ok(m) if m.len() > MAX_QUICK_CSS as u64 => Err("it is over 256 KB".to_owned()),
                _ => std::fs::read_to_string(&file).map_err(|e| e.to_string()),
            };
            r.unwrap_or_else(|e| {
                unread[area as usize] = Some(format!(
                    "{} is left alone: {e}. Quick CSS has to be plain UTF-8 text",
                    file.display()
                ));
                String::new()
            })
        };
        let (steam, web) = (read(QuickArea::Steam), read(QuickArea::Web));
        // Windows editors may start a file with a byte-order mark.
        let trim = |s: String| s.trim_start_matches('\u{feff}').to_owned();
        let problem = unread.iter().flatten().next().cloned();
        (
            Self {
                steam: trim(steam),
                web: trim(web),
                unread,
            },
            problem,
        )
    }

    /// Why this area's file can't be used, if it can't.
    pub fn problem(&self, area: QuickArea) -> Option<&str> {
        self.unread[area as usize].as_deref()
    }

    pub fn get(&self, area: QuickArea) -> &str {
        match area {
            QuickArea::Steam => &self.steam,
            QuickArea::Web => &self.web,
        }
    }

    /// Write one file (atomically) and keep its new content.
    pub fn save(&mut self, paths: &Paths, area: QuickArea, css: &str) -> Result<(), String> {
        if let Some(why) = self.problem(area) {
            return Err(why.to_owned());
        }
        if css.len() > MAX_QUICK_CSS {
            return Err("Quick CSS can be 256 KB at most; make it a theme instead".into());
        }
        if css.contains('\0') {
            return Err("that isn't text".into());
        }
        let file = area.file(paths);
        let tmp = file.with_extension("css.tmp");
        std::fs::write(&tmp, css)
            .and_then(|()| std::fs::rename(&tmp, &file))
            .map_err(|e| format!("couldn't save {}: {e}", file.display()))?;
        match area {
            QuickArea::Steam => self.steam = css.to_owned(),
            QuickArea::Web => self.web = css.to_owned(),
        }
        Ok(())
    }

    /// What goes into Steam. `classes` lets the CSS use Steam's readable
    /// class names (`.BottomBar`), as themes do.
    pub fn compile(&self, classes: Option<&ClassMap>) -> Vec<InjectionSet> {
        let mut sets = Vec::new();
        if !self.steam.trim().is_empty() {
            let mut set = InjectionSet::css(
                QuickArea::Steam.set_id(),
                crate::compile::client_windows(),
                self.steam.clone(),
            );
            let mut used = std::collections::BTreeSet::new();
            classes::collect_class_names(&self.steam, &mut used);
            let map = classes.map(|c| c.restricted(&used)).unwrap_or_default();
            if !map.is_empty() {
                let world = World::Isolated("stellar".into());
                set.items.insert(
                    0,
                    Injection::script("classes", classes::alias_js("quick", &map), world.clone()),
                );
                set.teardown = Some((world, classes::unalias_js("quick")));
            }
            sets.push(set);
        }
        if !self.web.trim().is_empty() {
            sets.push(InjectionSet::css(
                QuickArea::Web.set_id(),
                TargetMatcher::AnyOf(vec![
                    TargetMatcher::UrlContains("https://store.steampowered.com/".into()),
                    TargetMatcher::UrlContains("https://steamcommunity.com/".into()),
                ]),
                self.web.clone(),
            ));
        }
        sets
    }

    /// Whether the CSS uses class names that need Steam's class tables.
    pub fn wants_classes(&self) -> bool {
        self.steam.contains('.')
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stellar_core::PageKind;

    #[test]
    fn saves_and_loads_the_users_files_as_they_are() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path());
        let (mut q, problem) = QuickCss::load(&paths);
        assert_eq!((q.clone(), problem), (QuickCss::default(), None));
        assert!(q.compile(None).is_empty(), "nothing to inject");

        let css = "/* mine */\nbody { color: red }\n";
        q.save(&paths, QuickArea::Steam, css).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("quick.css")).unwrap(),
            css
        );
        assert_eq!(QuickCss::load(&paths).0, q);
        assert!(!dir.path().join("quick.css.tmp").exists());

        let big = "a".repeat(MAX_QUICK_CSS + 1);
        assert!(q.save(&paths, QuickArea::Web, &big).is_err());
        std::fs::write(dir.path().join("quick-web.css"), big).unwrap();
        let (q, problem) = QuickCss::load(&paths);
        assert_eq!(q.web, "");
        assert_eq!(q.steam, css, "the other file still counts");
        assert!(problem.unwrap().contains("256 KB"));

        // Saved by an editor in another encoding: never written over.
        let old: &[u8] = b"\xff\xfeb\0o\0";
        std::fs::write(dir.path().join("quick.css"), old).unwrap();
        let (mut q, _) = QuickCss::load(&paths);
        assert!(q.problem(QuickArea::Steam).unwrap().contains("UTF-8"));
        assert!(q.save(&paths, QuickArea::Steam, "a{}").is_err());
        assert_eq!(std::fs::read(dir.path().join("quick.css")).unwrap(), old);
    }

    #[test]
    fn each_file_styles_its_own_pages() {
        let q = QuickCss {
            steam: "\u{20}.BottomBar { color: red }".into(),
            web: "body { color: blue }".into(),
            ..QuickCss::default()
        };
        let mut map = ClassMap::default();
        map.add_source(
            r#"x.exports={BottomBar:"_3Z7VQ1IMk4E3HsHvrkLNgo",Other:"_2KPA3I9eXE9r251_-GX_iv"}"#,
        );
        let sets = q.compile(Some(&map));
        let ids: Vec<&str> = sets.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["stellar:quick", "stellar:quick-web"]);
        assert!(ids.iter().all(|i| i.starts_with(stellar_core::LAST_STYLES)));

        let on = |i: usize, kind, url: &str| sets[i].matcher.matches(kind, "", url);
        assert!(on(0, PageKind::MainWindow, "about:blank"));
        assert!(!on(0, PageKind::Web, "https://store.steampowered.com/"));
        assert!(!on(0, PageKind::Overlay, ""));
        assert!(!on(0, PageKind::SharedContext, ""));
        assert!(on(
            1,
            PageKind::Web,
            "https://store.steampowered.com/app/10/"
        ));
        assert!(on(1, PageKind::Web, "https://steamcommunity.com/id/x"));
        assert!(!on(1, PageKind::Web, "https://example.com/"));

        // Only the names it uses are added to Steam's elements.
        let Injection::Script { source, .. } = &sets[0].items[0] else {
            panic!("expected the class names first");
        };
        assert!(source.contains("BottomBar") && !source.contains("Other"));
        assert!(sets[0].teardown.is_some());
        assert_eq!(q.compile(None)[0].items.len(), 1);
    }
}
