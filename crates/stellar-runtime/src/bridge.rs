//! The host side of the plugin channel.
//!
//! A call arrives as `Runtime.bindingCalled` on a binding whose *name* is
//! unique to one plugin and visible only in that plugin's world — so the
//! caller's identity comes from the binding name, never from the payload.
//! Every operation is checked against the plugin's declared permissions
//! here, in Rust, regardless of what the in-page SDK allowed.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};
use stellar_manifest::Permission;

use crate::achievements;
use crate::games;
use crate::library::{self, SteamLibrary};
use crate::net;
use crate::storage::PluginStorage;

#[derive(Debug, Deserialize)]
struct Call {
    id: u64,
    op: String,
    #[serde(default)]
    args: Value,
}

/// A log line from a plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PluginLog {
    pub level: String,
    pub message: String,
}

pub(crate) struct Outcome {
    /// `(call id, result)` to send back; `None` for fire-and-forget calls.
    pub reply: Option<(u64, Result<Value, String>)>,
    pub log: Option<PluginLog>,
    /// Slow work for the host to do off its loop, then answer call `id` with.
    pub job: Option<(u64, Job)>,
}

/// Work that has passed the permission check but would hold up the host.
#[derive(Debug)]
pub(crate) enum Job {
    /// A checked network request.
    Http(net::GetRequest),
    /// The games list: many small files and one large one.
    Games(Option<PathBuf>),
    /// One game's achievements, or with no game, every game's progress.
    Achievements(Option<PathBuf>, Option<u32>),
    /// When one game, or every recent one, was bought. Asked of Steam's own
    /// window, so the host does this one itself.
    Purchases(Option<u32>),
}

impl Job {
    /// Blocking; `http` replaces the network.
    pub(crate) fn run(self, http: Option<&net::HttpOverride>) -> Result<Value, String> {
        match self {
            Self::Http(req) => net::get(&req, http),
            Self::Games(root) => {
                let Some(lib) = steam_library(root.as_deref()) else {
                    return Ok(Value::Null);
                };
                serde_json::to_value(games::games(&lib)).map_err(|e| e.to_string())
            }
            Self::Achievements(root, app_id) => {
                let Some(lib) = steam_library(root.as_deref()) else {
                    return Ok(Value::Null);
                };
                match app_id {
                    Some(id) => serde_json::to_value(achievements::achievements(&lib, id)),
                    None => serde_json::to_value(achievements::progress(&lib)),
                }
                .map_err(|e| e.to_string())
            }
            Self::Purchases(_) => Ok(Value::Null),
        }
    }
}

fn steam_library(root: Option<&Path>) -> Option<SteamLibrary> {
    match root {
        Some(root) => Some(SteamLibrary::from_root(root)),
        None => library::cached(),
    }
}

/// Handle one call from plugin `id` (short id) with `permissions`.
pub(crate) fn handle(
    id: &str,
    permissions: &[Permission],
    payload: &str,
    storage: &mut PluginStorage,
    steam_root: Option<&Path>,
) -> Outcome {
    let call: Call = match serde_json::from_str(payload) {
        Ok(c) => c,
        Err(_) => {
            return Outcome {
                reply: None,
                log: None,
                job: None,
            };
        }
    };
    if payload.len() > 2 * 1024 * 1024 {
        return Outcome {
            reply: Some((call.id, Err("payload too large".into()))),
            log: None,
            job: None,
        };
    }
    let need = |p: Permission| {
        if permissions.contains(&p) {
            Ok(())
        } else {
            Err(format!("\"{}\" requires the \"{p}\" permission", call.op))
        }
    };
    let key = || {
        call.args
            .get("key")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };

    let result: Result<Value, String> = match call.op.as_str() {
        "log" => {
            let level = match call.args.get("level").and_then(Value::as_str) {
                Some(l @ ("info" | "warn" | "error")) => l.to_owned(),
                _ => "info".to_owned(),
            };
            let mut message = call
                .args
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if message.len() > 2000 {
                let cut = (0..=2000)
                    .rev()
                    .find(|i| message.is_char_boundary(*i))
                    .unwrap_or(0);
                message.truncate(cut);
                message.push('…');
            }
            let log = Some(PluginLog { level, message });
            let reply = (call.id != 0).then_some((call.id, Ok(Value::Null)));
            return Outcome {
                reply,
                log,
                job: None,
            };
        }
        "storage.get" => need(Permission::Storage).map(|()| storage.get(id, &key())),
        "storage.keys" => need(Permission::Storage).map(|()| json!(storage.keys(id))),
        "storage.set" => need(Permission::Storage).and_then(|()| {
            let value = call.args.get("value").cloned().unwrap_or(Value::Null);
            storage
                .set(id, &key(), value)
                .map(|()| Value::Null)
                .map_err(|e| e.to_string())
        }),
        "storage.remove" => need(Permission::Storage).and_then(|()| {
            storage
                .remove(id, &key())
                .map(|()| Value::Null)
                .map_err(|e| e.to_string())
        }),
        op @ ("steam.appSize" | "steam.openInstallFolder") => need(Permission::Library)
            .and_then(|()| steam_op(op, &call.args, steam_library(steam_root).as_ref())),
        "steam.games" => match need(Permission::Library) {
            Ok(()) => {
                return Outcome {
                    reply: None,
                    log: None,
                    job: Some((call.id, Job::Games(steam_root.map(Path::to_owned)))),
                };
            }
            Err(e) => Err(e),
        },
        op @ ("steam.achievements" | "steam.achievementProgress") => {
            let app_id = need(Permission::Library).and_then(|()| {
                (op == "steam.achievements")
                    .then(|| app_id(op, &call.args))
                    .transpose()
            });
            match app_id {
                Ok(id) => {
                    let job = Job::Achievements(steam_root.map(Path::to_owned), id);
                    return Outcome {
                        reply: None,
                        log: None,
                        job: Some((call.id, job)),
                    };
                }
                Err(e) => Err(e),
            }
        }
        op @ ("steam.purchase" | "steam.recentPurchases") => {
            let app_id = need(Permission::Library).and_then(|()| {
                (op == "steam.purchase")
                    .then(|| app_id(op, &call.args))
                    .transpose()
            });
            match app_id {
                Ok(id) => {
                    return Outcome {
                        reply: None,
                        log: None,
                        job: Some((call.id, Job::Purchases(id))),
                    };
                }
                Err(e) => Err(e),
            }
        }
        "net.get" => match need(Permission::Network).and_then(|()| net::parse(&call.args)) {
            Ok(req) => {
                return Outcome {
                    reply: None,
                    log: None,
                    job: Some((call.id, Job::Http(req))),
                };
            }
            Err(e) => Err(e),
        },
        other => Err(format!("unknown host operation \"{other}\"")),
    };
    Outcome {
        reply: Some((call.id, result)),
        log: None,
        job: None,
    }
}

/// The `appId` a call names: a positive number, or one as text.
fn app_id(op: &str, args: &Value) -> Result<u32, String> {
    match args.get("appId") {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    }
    .and_then(|n| u32::try_from(n).ok())
    .filter(|n| *n > 0)
    .ok_or_else(|| format!("\"{op}\" needs a numeric appId"))
}

/// The read-only library operations, against `lib` (`None` when Steam's
/// library folders couldn't be found on this machine).
fn steam_op(op: &str, args: &Value, lib: Option<&SteamLibrary>) -> Result<Value, String> {
    let app_id = app_id(op, args)?;
    let Some(lib) = lib else {
        return Ok(Value::Null);
    };
    match op {
        "steam.appSize" => Ok(lib
            .app_size(app_id)
            .map(|size| serde_json::to_value(size).unwrap_or(Value::Null))
            .unwrap_or(Value::Null)),
        _ => match lib.install_dir(app_id) {
            Some(dir) => library::open_folder(&dir)
                .map(|()| Value::Bool(true))
                .map_err(|e| format!("could not open the folder: {e}")),
            None => Ok(Value::Bool(false)),
        },
    }
}

/// JS that resolves the pending promise in the calling context.
pub(crate) fn reply_js(id: u64, result: &Result<Value, String>) -> String {
    let (ok, value) = match result {
        Ok(v) => (true, v.clone()),
        Err(e) => (false, Value::String(e.clone())),
    };
    format!("globalThis.__stellarResolve && globalThis.__stellarResolve({id}, {ok}, {value})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_requires_permission_on_the_host_side() {
        let dir = tempfile::tempdir().unwrap();
        let mut st = PluginStorage::new(dir.path());
        let out = handle(
            "x",
            &[],
            r#"{"id":1,"op":"storage.set","args":{"key":"k","value":1}}"#,
            &mut st,
            None,
        );
        let (id, res) = out.reply.unwrap();
        assert_eq!(id, 1);
        assert!(res.unwrap_err().contains("\"storage\" permission"));

        let out = handle(
            "x",
            &[Permission::Storage],
            r#"{"id":2,"op":"storage.set","args":{"key":"k","value":[1,2]}}"#,
            &mut st,
            None,
        );
        assert!(out.reply.unwrap().1.is_ok());
        let out = handle(
            "x",
            &[Permission::Storage],
            r#"{"id":3,"op":"storage.get","args":{"key":"k"}}"#,
            &mut st,
            None,
        );
        assert_eq!(out.reply.unwrap().1.unwrap(), json!([1, 2]));
    }

    #[test]
    fn logs_unknown_ops_and_garbage() {
        let dir = tempfile::tempdir().unwrap();
        let mut st = PluginStorage::new(dir.path());
        let out = handle(
            "x",
            &[],
            r#"{"id":0,"op":"log","args":{"level":"warn","message":"hi"}}"#,
            &mut st,
            None,
        );
        assert!(out.reply.is_none());
        assert_eq!(
            out.log.unwrap(),
            PluginLog {
                level: "warn".into(),
                message: "hi".into()
            }
        );
        let out = handle(
            "x",
            &[],
            r#"{"id":4,"op":"fs.read","args":{}}"#,
            &mut st,
            None,
        );
        assert!(
            out.reply
                .unwrap()
                .1
                .unwrap_err()
                .contains("unknown host operation")
        );
        assert!(handle("x", &[], "not json", &mut st, None).reply.is_none());
    }

    #[test]
    fn library_requires_permission_and_a_real_app_id() {
        let dir = tempfile::tempdir().unwrap();
        let mut st = PluginStorage::new(dir.path());
        let out = handle(
            "x",
            &[Permission::DomWrite],
            r#"{"id":1,"op":"steam.appSize","args":{"appId":620}}"#,
            &mut st,
            None,
        );
        assert!(
            out.reply
                .unwrap()
                .1
                .unwrap_err()
                .contains("\"library\" permission")
        );

        for bad in [
            json!({}),
            json!({"appId": "../620"}),
            json!({"appId": -1}),
            json!({"appId": 0}),
        ] {
            assert!(steam_op("steam.appSize", &bad, None).is_err(), "{bad}");
        }
        // Steam not found: an answer, not an error.
        assert_eq!(
            steam_op("steam.appSize", &json!({"appId": "620"}), None),
            Ok(Value::Null)
        );
    }

    #[test]
    fn library_reports_sizes_from_steams_files() {
        let root = tempfile::tempdir().unwrap();
        let apps = root.path().join("steamapps");
        std::fs::create_dir_all(apps.join("common/Portal 2")).unwrap();
        std::fs::write(
            apps.join("appmanifest_620.acf"),
            r#""AppState" { "appid" "620" "name" "Portal 2" "installdir" "Portal 2" "SizeOnDisk" "1000" }"#,
        )
        .unwrap();
        let lib = SteamLibrary::from_root(root.path());
        let size = steam_op("steam.appSize", &json!({"appId": 620}), Some(&lib)).unwrap();
        assert_eq!(size["name"], "Portal 2");
        assert_eq!(size["totalBytes"], 1000);
        assert_eq!(
            steam_op("steam.appSize", &json!({"appId": 400}), Some(&lib)),
            Ok(Value::Null)
        );
        assert_eq!(
            steam_op(
                "steam.openInstallFolder",
                &json!({"appId": 400}),
                Some(&lib)
            ),
            Ok(Value::Bool(false))
        );
    }

    #[test]
    fn the_games_list_needs_the_permission_and_is_made_off_the_loop() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("steamapps")).unwrap();
        std::fs::write(
            root.path().join("steamapps/appmanifest_620.acf"),
            r#""AppState" { "name" "Portal 2" "StateFlags" "4" }"#,
        )
        .unwrap();
        let mut st = PluginStorage::new(root.path());
        let call = r#"{"id":9,"op":"steam.games"}"#;
        let steam = Some(root.path());
        let out = handle("x", &[Permission::Storage], call, &mut st, steam);
        assert!(out.job.is_none());
        assert!(out.reply.unwrap().1.unwrap_err().contains("\"library\""));

        let out = handle("x", &[Permission::Library], call, &mut st, steam);
        assert!(out.reply.is_none(), "answered later");
        let (id, job) = out.job.unwrap();
        assert_eq!(id, 9);
        let v = job.run(None).unwrap();
        assert_eq!(
            v["games"],
            json!([{ "appId": 620, "name": "Portal 2", "installed": true,
                     "playtimeMinutes": 0, "recentMinutes": 0, "lastPlayed": 0, "cover": null }])
        );
    }

    #[test]
    fn achievements_need_the_permission_and_a_real_app_id() {
        let dir = tempfile::tempdir().unwrap();
        let mut st = PluginStorage::new(dir.path());
        let mut call = |op: &str, args: Value, perms: &[Permission]| {
            let payload = json!({ "id": 1, "op": op, "args": args }).to_string();
            handle("x", perms, &payload, &mut st, None)
        };
        for op in [
            "steam.achievements",
            "steam.achievementProgress",
            "steam.purchase",
            "steam.recentPurchases",
        ] {
            let out = call(op, json!({ "appId": 620 }), &[Permission::DomWrite]);
            assert!(out.job.is_none());
            let err = out.reply.unwrap().1.unwrap_err();
            assert!(err.contains("\"library\" permission"), "{err}");
        }
        let out = call("steam.achievements", json!({}), &[Permission::Library]);
        assert!(out.reply.unwrap().1.is_err());
        let out = call(
            "steam.achievements",
            json!({ "appId": "620" }),
            &[Permission::Library],
        );
        assert!(matches!(
            out.job,
            Some((1, Job::Achievements(None, Some(620))))
        ));
        let out = call(
            "steam.achievementProgress",
            json!({}),
            &[Permission::Library],
        );
        assert!(matches!(out.job, Some((1, Job::Achievements(None, None)))));
    }

    #[test]
    fn network_requests_need_the_permission_and_go_to_the_host() {
        let dir = tempfile::tempdir().unwrap();
        let mut st = PluginStorage::new(dir.path());
        let call = r#"{"id":5,"op":"net.get","args":{"url":"https://example.com/x"}}"#;
        let out = handle("x", &[Permission::DomWrite], call, &mut st, None);
        assert!(out.job.is_none());
        assert!(
            out.reply
                .unwrap()
                .1
                .unwrap_err()
                .contains("\"network\" permission")
        );

        let out = handle("x", &[Permission::Network], call, &mut st, None);
        assert!(out.reply.is_none(), "answered later, off the host loop");
        let Some((id, Job::Http(req))) = out.job else {
            panic!("a network job");
        };
        assert_eq!((id, req.host.as_str()), (5, "example.com"));

        let bad = r#"{"id":6,"op":"net.get","args":{"url":"https://localhost:8080/json"}}"#;
        let out = handle("x", &[Permission::Network], bad, &mut st, None);
        assert!(out.job.is_none());
        assert!(out.reply.unwrap().1.is_err());
    }

    #[test]
    fn reply_js_is_well_formed() {
        assert_eq!(
            reply_js(7, &Ok(json!({"a":"b"}))),
            r#"globalThis.__stellarResolve && globalThis.__stellarResolve(7, true, {"a":"b"})"#
        );
        assert!(reply_js(8, &Err("no \"x\"".into())).ends_with(r#"(8, false, "no \"x\"")"#));
    }
}
