//! When games were bought, for plugins with the `library` permission
//! (`stellar.steam.purchase()` and `stellar.steam.recentPurchases()`).
//!
//! No file of Steam's that Stellar can read has this: it's in the memory of
//! its library window, which sorts games by it. So Stellar asks that
//! window with one fixed script (`purchases.js`), which only reads. The
//! plugin chooses nothing but the game's number, a request goes to nobody,
//! and what comes back is dates and minutes: no price, payment or receipt.
//!
//! Fragility: the names it reads are Steam's own and may change with any
//! update. Then the answer is null ("don't know") and nothing is shown. The
//! page's scripts share the window, so the answer is checked field by field
//! here and never used for anything but display.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How far back "recent" goes. Steam's refund window is 14 days; the rest is
/// slack for a game that came out after it was bought.
const RECENT_DAYS: u32 = 30;
/// The most games in one answer.
const MOST: usize = 200;

/// One game, as plugins see it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Purchase {
    pub app_id: u32,
    pub name: String,
    /// Steam's type of app: 1 is a game, 2 a program.
    #[serde(skip_serializing)]
    kind: u32,
    /// Unix seconds: when it joined the account, whether bought or not.
    pub purchased_at: u64,
    /// Unix seconds, 0 when Steam has no date.
    pub released_at: u64,
    /// Bought before release and not playable yet.
    pub unreleased: bool,
    pub playtime_minutes: u64,
    pub running: bool,
    /// It costs nothing; `None` when Steam hasn't said yet.
    pub free: Option<bool>,
    /// From someone else's library, through family sharing.
    #[serde(skip_serializing)]
    shared: bool,
    #[serde(skip_serializing)]
    owned: bool,
}

/// What to evaluate in Steam's window; `app_id` for one game.
pub(crate) fn expression(app_id: Option<u32>) -> String {
    include_str!("purchases.js")
        .replace("__STELLAR_APP_ID__", &app_id.unwrap_or(0).to_string())
        .replace("__STELLAR_DAYS__", &RECENT_DAYS.to_string())
        .replace("__STELLAR_MOST__", &MOST.to_string())
}

/// Steam's answer as plugins get it: one game or null, or a list. Only games
/// and programs of the account's own, with a date.
pub(crate) fn read(answer: Value, app_id: Option<u32>) -> Value {
    let Value::Array(items) = answer else {
        return Value::Null;
    };
    let mut games: Vec<Purchase> = items
        .into_iter()
        .take(MOST)
        .filter_map(|v| serde_json::from_value::<Purchase>(v).ok())
        .filter(|p| p.owned && !p.shared && matches!(p.kind, 1 | 2) && p.purchased_at > 0)
        .filter(|p| app_id.is_none_or(|id| id == p.app_id))
        .collect();
    let out = match app_id {
        Some(_) => serde_json::to_value(games.pop()),
        None => serde_json::to_value(games),
    };
    out.unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn game(over: Value) -> Value {
        let mut v = json!({
            "appId": 10, "name": "Ember", "kind": 1, "purchasedAt": 1_700_000_000u64,
            "releasedAt": 0, "unreleased": false, "playtimeMinutes": 48, "running": false,
            "free": false, "shared": false, "owned": true,
        });
        for (k, x) in over.as_object().unwrap() {
            v[k] = x.clone();
        }
        v
    }

    #[test]
    fn the_script_is_fixed_but_for_the_number() {
        let one = expression(Some(730));
        assert!(one.contains("const only = 730;") && !one.contains("__STELLAR"));
        assert!(expression(None).contains("const only = 0;"));
    }

    #[test]
    fn answers_with_the_accounts_own_games_only() {
        assert_eq!(
            read(json!([game(json!({}))]), Some(10)),
            json!({
                "appId": 10, "name": "Ember", "purchasedAt": 1_700_000_000u64, "releasedAt": 0,
                "unreleased": false, "playtimeMinutes": 48, "running": false, "free": false,
            })
        );
        for not_mine in [
            json!({ "shared": true }),
            json!({ "owned": false }),
            json!({ "kind": 8 }),
            json!({ "purchasedAt": 0 }),
            json!({ "appId": 11 }),
        ] {
            assert_eq!(
                read(json!([game(not_mine.clone())]), Some(10)),
                Value::Null,
                "{not_mine}"
            );
        }
        let list = json!([
            game(json!({ "free": null })),
            game(json!({ "shared": true }))
        ]);
        assert_eq!(read(list, None).as_array().unwrap().len(), 1);
    }

    #[test]
    fn anything_else_is_dont_know() {
        assert_eq!(read(Value::Null, None), Value::Null);
        assert_eq!(read(json!("nope"), Some(10)), Value::Null);
        assert_eq!(
            read(json!([game(json!({ "purchasedAt": "x" })), 5]), None),
            json!([])
        );
    }
}
