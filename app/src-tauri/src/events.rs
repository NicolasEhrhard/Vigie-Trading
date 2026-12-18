//! Events sent from the core to the screen.

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::{ActionPerformed, NotificationExt};

use crate::alerts::Triggered;
use crate::sync::{Done, Event};
use crate::tr::auth::AuthStatus;
use crate::tray;

pub const AI_RUNNING: &str = "ai-running";
pub const ASSISTANT_STEP: &str = "assistant-step";
pub const ALERT_TRIGGERED: &str = "alert-triggered";
pub const CANDLES_UPDATED: &str = "candles-updated";
pub const CONNECTIONS_CHANGED: &str = "connections-changed";
pub const DISCREET_CHANGED: &str = "discret-changed";
pub const ERRORS_CHANGED: &str = "errors-changed";
pub const EVENTS_UPDATED: &str = "events-updated";
pub const NEWS_UPDATED: &str = "news-updated";
/// A notification was clicked: the day panel opens on its line.
pub const OPEN_DAY: &str = "open-day";
pub const PRICES: &str = "prices";
pub const SHEET_UPDATED: &str = "sheet-updated";
pub const STATUS: &str = "status";
pub const SYNC_DONE: &str = "sync-done";

#[derive(Clone, Serialize)]
struct AiRunning {
    feature: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    isin: Option<String>,
    running: bool,
}

#[derive(Clone, Serialize)]
struct AssistantStep {
    label: String,
}

#[derive(Clone, Serialize)]
struct CandlesUpdated {
    isin: String,
    unit: String,
}

#[derive(Clone, Serialize)]
struct DiscreetChanged {
    on: bool,
}

#[derive(Clone, Serialize)]
struct EventsUpdated {
    isin: String,
}

#[derive(Clone, Serialize)]
struct OpenDay {
    isin: String,
}

/// Name, in a notification, of the instrument whose day moved.
const DAY_MOVE_KEY: &str = "dayMove";

#[derive(Clone, Serialize)]
struct NewsUpdated {
    /// ISIN of the instrument, or key of the market theme.
    key: String,
}

#[derive(Clone, Serialize)]
struct SheetUpdated {
    isin: String,
}

#[derive(Clone, Serialize)]
struct SyncDone {
    what: Done,
}

/// A request to Claude starts or ends.
pub fn ai_running(app: &AppHandle, feature: &'static str, isin: Option<String>, running: bool) {
    emit(
        app,
        AI_RUNNING,
        AiRunning {
            feature,
            isin,
            running,
        },
    );
}

/// The assistant read something or searched the web.
pub fn assistant_step(app: &AppHandle, label: String) {
    emit(app, ASSISTANT_STEP, AssistantStep { label });
}

pub fn candles_updated(app: &AppHandle, isin: String, unit: String) {
    emit(app, CANDLES_UPDATED, CandlesUpdated { isin, unit });
}

/// The box of the menu of the tray was clicked.
pub fn discreet_changed(app: &AppHandle, on: bool) {
    emit(app, DISCREET_CHANGED, DiscreetChanged { on });
}

pub fn errors_changed(app: &AppHandle) {
    emit(app, ERRORS_CHANGED, ());
}

/// What is known of the results and dividends of an instrument changed.
pub fn events_updated(app: &AppHandle, isin: String) {
    emit(app, EVENTS_UPDATED, EventsUpdated { isin });
}

/// A search of headlines ended.
pub fn news_updated(app: &AppHandle, key: String) {
    emit(app, NEWS_UPDATED, NewsUpdated { key });
}

pub fn sheet_updated(app: &AppHandle, isin: String) {
    emit(app, SHEET_UPDATED, SheetUpdated { isin });
}

pub fn status(app: &AppHandle, status: AuthStatus) {
    emit(app, STATUS, status);
}

/// The state of a connection changed (PLAN-8 D4): the screen reads the connections again.
pub fn connections_changed(app: &AppHandle) {
    emit(app, CONNECTIONS_CHANGED, ());
}

pub fn synchronisation(app: &AppHandle, event: Event) {
    match event {
        Event::Done(what) => {
            tray::portfolio_changed(app);
            emit(app, SYNC_DONE, SyncDone { what });
        }
        Event::Prices(prices) => emit(app, PRICES, prices),
        Event::Alert(alert) => alert_triggered(app, alert),
        Event::EventsUpdated(isin) => events_updated(app, isin),
        Event::ConnectionsChanged => connections_changed(app),
    }
}

/// Shows the Windows notification and tells the screen.
fn alert_triggered(app: &AppHandle, alert: Triggered) {
    let mut builder = app
        .notification()
        .builder()
        .title(&alert.name)
        .body(&alert.message);
    if let Some(isin) = alert.isin.as_ref().filter(|_| alert.kind == "DAY_MOVE") {
        builder = builder.extra(DAY_MOVE_KEY, isin);
    }
    let shown = builder.show();
    if let Err(error) = shown {
        tracing::warn!(%error, "could not show a notification");
    }
    emit(app, ALERT_TRIGGERED, alert);
}

const PEA_FIVE_YEARS: &str = "Ton PEA a cinq ans aujourd'hui. Ses gains ne supportent plus que \
                              les prélèvements sociaux.";

/// Shows the Windows notification of the five years of the PEA.
pub fn pea_five_years(app: &AppHandle) {
    let shown = app
        .notification()
        .builder()
        .title("Vigie")
        .body(PEA_FIVE_YEARS)
        .show();
    if let Err(error) = shown {
        tracing::warn!(%error, "could not show a notification");
    }
}

/// The instrument of a clicked « the price moved today » notification.
fn day_move_clicked(performed: &ActionPerformed) -> Option<&str> {
    if performed.action_id() != "tap" {
        return None;
    }
    performed
        .notification()?
        .extra()
        .get(DAY_MOVE_KEY)?
        .as_str()
}

/// A click on a notification brings the window back on the day panel (§ 5.5).
pub fn notification_clicked(app: &AppHandle, performed: &ActionPerformed) {
    if let Some(isin) = day_move_clicked(performed) {
        tray::open_window(app);
        let isin = isin.to_owned();
        emit(app, OPEN_DAY, OpenDay { isin });
    }
}

fn emit<T: Serialize + Clone>(app: &AppHandle, event: &str, payload: T) {
    if let Err(error) = app.emit(event, payload) {
        tracing::warn!(%error, event, "could not emit an event");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tauri_plugin_notification::NotificationData;

    #[test]
    fn a_click_on_a_day_move_notification_names_its_instrument() {
        // The way the plugin reports it: what was sent, written again with the action.
        let sent: NotificationData =
            serde_json::from_value(json!({"id": 1, "extra": {"dayMove": "FR0000120271"}})).unwrap();
        let report = |action: &str, sent: &NotificationData| -> ActionPerformed {
            serde_json::from_value(
                json!({"actionId": action, "inputValue": null, "notification": sent}),
            )
            .unwrap()
        };
        assert_eq!(
            day_move_clicked(&report("tap", &sent)),
            Some("FR0000120271")
        );
        assert_eq!(day_move_clicked(&report("dismiss", &sent)), None);
        let other: NotificationData = serde_json::from_value(json!({"id": 2})).unwrap();
        assert_eq!(day_move_clicked(&report("tap", &other)), None);
    }
}
