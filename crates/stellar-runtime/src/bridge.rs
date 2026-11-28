//! The host side of the plugin channel.
//!
//! A call arrives as `Runtime.bindingCalled` on a binding whose *name* is
//! unique to one plugin and visible only in that plugin's world — so the
//! caller's identity comes from the binding name, never from the payload.
//! Every operation is checked against the plugin's declared permissions
//! here, in Rust, regardless of what the in-page SDK allowed.

use serde::Deserialize;
use serde_json::{Value, json};
use stellar_manifest::Permission;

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
}

/// Handle one call from plugin `id` (short id) with `permissions`.
pub(crate) fn handle(
    id: &str,
    permissions: &[Permission],
    payload: &str,
    storage: &mut PluginStorage,
) -> Outcome {
    let call: Call = match serde_json::from_str(payload) {
        Ok(c) => c,
        Err(_) => {
            return Outcome {
                reply: None,
                log: None,
            };
        }
    };
    if payload.len() > 2 * 1024 * 1024 {
        return Outcome {
            reply: Some((call.id, Err("payload too large".into()))),
            log: None,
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
            return Outcome { reply, log };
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
        other => Err(format!("unknown host operation \"{other}\"")),
    };
    Outcome {
        reply: Some((call.id, result)),
        log: None,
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
        );
        let (id, res) = out.reply.unwrap();
        assert_eq!(id, 1);
        assert!(res.unwrap_err().contains("\"storage\" permission"));

        let out = handle(
            "x",
            &[Permission::Storage],
            r#"{"id":2,"op":"storage.set","args":{"key":"k","value":[1,2]}}"#,
            &mut st,
        );
        assert!(out.reply.unwrap().1.is_ok());
        let out = handle(
            "x",
            &[Permission::Storage],
            r#"{"id":3,"op":"storage.get","args":{"key":"k"}}"#,
            &mut st,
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
        );
        assert!(out.reply.is_none());
        assert_eq!(
            out.log.unwrap(),
            PluginLog {
                level: "warn".into(),
                message: "hi".into()
            }
        );
        let out = handle("x", &[], r#"{"id":4,"op":"fs.read","args":{}}"#, &mut st);
        assert!(
            out.reply
                .unwrap()
                .1
                .unwrap_err()
                .contains("unknown host operation")
        );
        assert!(handle("x", &[], "not json", &mut st).reply.is_none());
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
