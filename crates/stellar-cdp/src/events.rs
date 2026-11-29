//! CDP events.
//!
//! Every event arrives as a [`RawEvent`]. The handful Stellar reacts to can
//! be decoded into [`Event`]; anything else stays raw and is simply ignored by
//! consumers — an unfamiliar event from a newer CEF build is never an error.

use serde::Deserialize;
use serde_json::Value;

use crate::types::{SessionId, TargetId, TargetInfo};

/// An event exactly as received.
#[derive(Debug, Clone)]
pub struct RawEvent {
    pub method: String,
    /// Set when the event belongs to a flattened session rather than the browser.
    pub session_id: Option<SessionId>,
    pub params: Value,
}

/// The subset of events Stellar understands.
#[derive(Debug, Clone)]
pub enum Event {
    TargetCreated(TargetInfo),
    TargetInfoChanged(TargetInfo),
    TargetDestroyed(TargetId),
    TargetCrashed(TargetId),
    AttachedToTarget {
        session_id: SessionId,
        target: TargetInfo,
    },
    DetachedFromTarget {
        session_id: SessionId,
        target_id: Option<TargetId>,
    },
    /// A frame committed a navigation (full document load).
    FrameNavigated {
        frame_id: String,
        parent_id: Option<String>,
        url: String,
    },
    /// Same-document navigation (history API / fragment) — SPA route changes.
    NavigatedWithinDocument {
        frame_id: String,
        url: String,
    },
    DomContentEventFired,
    LoadEventFired,
    ExecutionContextCreated {
        id: i64,
        name: String,
        origin: String,
        frame_id: Option<String>,
        is_default: bool,
    },
    ExecutionContextsCleared,
    BindingCalled {
        name: String,
        payload: String,
        execution_context_id: i64,
    },
    /// The inspected target asked us to go away (e.g. closed, or another client took over).
    InspectorDetached {
        reason: String,
    },
    /// A request matching a `Fetch.enable` pattern is waiting for an answer.
    RequestPaused {
        request_id: String,
        url: String,
        method: String,
        /// Request headers, names as sent (case varies).
        headers: Vec<(String, String)>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TargetInfoParams {
    target_info: TargetInfo,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TargetIdParams {
    target_id: TargetId,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Attached {
    session_id: SessionId,
    target_info: TargetInfo,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Detached {
    session_id: SessionId,
    #[serde(default)]
    target_id: Option<TargetId>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FrameNav {
    frame: FrameInner,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FrameInner {
    id: String,
    #[serde(default)]
    parent_id: Option<String>,
    #[serde(default)]
    url: String,
    #[serde(default)]
    url_fragment: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WithinDoc {
    frame_id: String,
    url: String,
}
#[derive(Deserialize)]
struct CtxCreated {
    context: CtxInner,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CtxInner {
    id: i64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    origin: String,
    #[serde(default)]
    aux_data: Option<AuxData>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuxData {
    #[serde(default)]
    frame_id: Option<String>,
    #[serde(default)]
    is_default: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Binding {
    name: String,
    payload: String,
    execution_context_id: i64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Paused {
    request_id: String,
    request: PausedRequest,
}
#[derive(Deserialize)]
struct PausedRequest {
    url: String,
    #[serde(default)]
    method: String,
    #[serde(default)]
    headers: serde_json::Map<String, Value>,
}
#[derive(Deserialize)]
struct InspDetached {
    #[serde(default)]
    reason: String,
}

impl RawEvent {
    /// Decode into a known [`Event`]. `None` for unmodelled methods *and* for
    /// modelled methods whose params do not match (logged at debug level),
    /// because a protocol drift in one event must not take the client down.
    pub fn decode(&self) -> Option<Event> {
        fn p<T: for<'de> Deserialize<'de>>(e: &RawEvent) -> Option<T> {
            match serde_json::from_value(e.params.clone()) {
                Ok(v) => Some(v),
                Err(err) => {
                    tracing::debug!(method = %e.method, %err, "could not decode event params");
                    None
                }
            }
        }
        Some(match self.method.as_str() {
            "Target.targetCreated" => {
                Event::TargetCreated(p::<TargetInfoParams>(self)?.target_info)
            }
            "Target.targetInfoChanged" => {
                Event::TargetInfoChanged(p::<TargetInfoParams>(self)?.target_info)
            }
            "Target.targetDestroyed" => {
                Event::TargetDestroyed(p::<TargetIdParams>(self)?.target_id)
            }
            "Target.targetCrashed" => Event::TargetCrashed(p::<TargetIdParams>(self)?.target_id),
            "Target.attachedToTarget" => {
                let a = p::<Attached>(self)?;
                Event::AttachedToTarget {
                    session_id: a.session_id,
                    target: a.target_info,
                }
            }
            "Target.detachedFromTarget" => {
                let d = p::<Detached>(self)?;
                Event::DetachedFromTarget {
                    session_id: d.session_id,
                    target_id: d.target_id,
                }
            }
            "Page.frameNavigated" => {
                let f = p::<FrameNav>(self)?.frame;
                let url = match f.url_fragment {
                    Some(frag) if !frag.is_empty() => format!("{}{}", f.url, frag),
                    _ => f.url,
                };
                Event::FrameNavigated {
                    frame_id: f.id,
                    parent_id: f.parent_id,
                    url,
                }
            }
            "Page.navigatedWithinDocument" => {
                let w = p::<WithinDoc>(self)?;
                Event::NavigatedWithinDocument {
                    frame_id: w.frame_id,
                    url: w.url,
                }
            }
            "Page.domContentEventFired" => Event::DomContentEventFired,
            "Page.loadEventFired" => Event::LoadEventFired,
            "Runtime.executionContextCreated" => {
                let c = p::<CtxCreated>(self)?.context;
                let aux = c.aux_data.unwrap_or(AuxData {
                    frame_id: None,
                    is_default: false,
                });
                Event::ExecutionContextCreated {
                    id: c.id,
                    name: c.name,
                    origin: c.origin,
                    frame_id: aux.frame_id,
                    is_default: aux.is_default,
                }
            }
            "Runtime.executionContextsCleared" => Event::ExecutionContextsCleared,
            "Runtime.bindingCalled" => {
                let b = p::<Binding>(self)?;
                Event::BindingCalled {
                    name: b.name,
                    payload: b.payload,
                    execution_context_id: b.execution_context_id,
                }
            }
            "Inspector.detached" => Event::InspectorDetached {
                reason: p::<InspDetached>(self)?.reason,
            },
            "Fetch.requestPaused" => {
                let r = p::<Paused>(self)?;
                Event::RequestPaused {
                    request_id: r.request_id,
                    url: r.request.url,
                    method: r.request.method,
                    headers: r
                        .request
                        .headers
                        .into_iter()
                        .filter_map(|(k, v)| v.as_str().map(|v| (k, v.to_owned())))
                        .collect(),
                }
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn raw(method: &str, params: Value) -> RawEvent {
        RawEvent {
            method: method.into(),
            session_id: None,
            params,
        }
    }

    #[test]
    fn decodes_a_paused_request() {
        let e = raw(
            "Fetch.requestPaused",
            json!({"requestId":"interception-1","frameId":"F","resourceType":"Stylesheet",
                   "request":{"url":"https://millennium.host/v1/themes/Aika/main.css","method":"GET",
                              "headers":{"If-None-Match":"\"abc\"","Accept":"text/css"}}}),
        );
        let Some(Event::RequestPaused {
            request_id,
            url,
            method,
            headers,
        }) = e.decode()
        else {
            panic!("not decoded");
        };
        assert_eq!(request_id, "interception-1");
        assert_eq!(url, "https://millennium.host/v1/themes/Aika/main.css");
        assert_eq!(method, "GET");
        assert!(headers.contains(&("If-None-Match".into(), "\"abc\"".into())));
    }

    #[test]
    fn decodes_target_lifecycle() {
        let e = raw(
            "Target.targetCreated",
            json!({"targetInfo":{"targetId":"T","type":"page","title":"Steam","url":"u","attached":false}}),
        );
        assert!(matches!(e.decode(), Some(Event::TargetCreated(t)) if t.title == "Steam"));
        let e = raw("Target.targetDestroyed", json!({"targetId":"T"}));
        assert!(matches!(e.decode(), Some(Event::TargetDestroyed(id)) if id.as_str() == "T"));
    }

    #[test]
    fn decodes_navigation_with_fragment() {
        let e = raw(
            "Page.frameNavigated",
            json!({"frame":{"id":"F","url":"https://x/","urlFragment":"#/a","loaderId":"L","securityOrigin":"","mimeType":"text/html"},"type":"Navigation"}),
        );
        assert!(
            matches!(e.decode(), Some(Event::FrameNavigated { url, parent_id: None, .. }) if url == "https://x/#/a")
        );
    }

    #[test]
    fn decodes_context_created() {
        let e = raw(
            "Runtime.executionContextCreated",
            json!({"context":{"id":7,"origin":"o","name":"stellar:x","uniqueId":"u","auxData":{"isDefault":false,"type":"isolated","frameId":"F"}}}),
        );
        assert!(matches!(
            e.decode(),
            Some(Event::ExecutionContextCreated {
                id: 7,
                is_default: false,
                frame_id: Some(_),
                ..
            })
        ));
    }

    #[test]
    fn unknown_and_malformed_are_none() {
        assert!(
            raw("Network.requestWillBeSent", json!({}))
                .decode()
                .is_none()
        );
        assert!(
            raw("Target.targetCreated", json!({"nope":1}))
                .decode()
                .is_none()
        );
    }
}
