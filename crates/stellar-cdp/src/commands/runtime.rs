use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Empty, command};

#[derive(Debug, Clone, Default, Serialize)]
pub struct Enable {}
command!(Enable, "Runtime.enable", Empty);

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Evaluate {
    pub expression: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub return_by_value: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub await_promise: Option<bool>,
    /// Do not trigger "pause on exceptions" or console side effects in DevTools.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub silent: Option<bool>,
}

impl Evaluate {
    /// Evaluate and return the result by value — the common case.
    pub fn value(expression: impl Into<String>) -> Self {
        Self {
            expression: expression.into(),
            return_by_value: Some(true),
            silent: Some(true),
            ..Self::default()
        }
    }

    pub fn in_context(mut self, id: i64) -> Self {
        self.context_id = Some(id);
        self
    }

    pub fn awaiting(mut self) -> Self {
        self.await_promise = Some(true);
        self
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluateResponse {
    pub result: RemoteObject,
    #[serde(default)]
    pub exception_details: Option<ExceptionDetails>,
}

impl EvaluateResponse {
    /// The by-value result, or the page exception as an error string.
    pub fn into_value(self) -> Result<Value, String> {
        if let Some(ex) = self.exception_details {
            return Err(ex.describe());
        }
        Ok(self.result.value.unwrap_or(Value::Null))
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteObject {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExceptionDetails {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub exception: Option<RemoteObject>,
    #[serde(default)]
    pub line_number: i64,
    #[serde(default)]
    pub column_number: i64,
}

impl ExceptionDetails {
    pub fn describe(&self) -> String {
        let detail = self
            .exception
            .as_ref()
            .and_then(|e| e.description.clone())
            .unwrap_or_default();
        if detail.is_empty() {
            format!(
                "{} at {}:{}",
                self.text, self.line_number, self.column_number
            )
        } else {
            detail
        }
    }
}
command!(Evaluate, "Runtime.evaluate", EvaluateResponse);

/// Expose `window[name](payload: string)` which emits `Runtime.bindingCalled`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddBinding {
    pub name: String,
    /// Restrict the binding to execution contexts (worlds) with this name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub execution_context_name: Option<String>,
}
command!(AddBinding, "Runtime.addBinding", Empty);

#[derive(Debug, Clone, Serialize)]
pub struct RemoveBinding {
    pub name: String,
}
command!(RemoveBinding, "Runtime.removeBinding", Empty);
