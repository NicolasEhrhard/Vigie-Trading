//! Events sent from the core to the screen.

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

use crate::alerts::Triggered;
use crate::sync::{Done, Event};
use crate::tr::auth::AuthStatus;
use crate::tray;

pub const AI_RUNNING: &str = "ai-running";
pub const ASSISTANT_STEP: &str = "assistant-step";
pub const ALERT_TRIGGERED: &str = "alert-triggered";
pub const CANDLES_UPDATED: &str = "candles-updated";
pub const DISCREET_CHANGED: &str = "discret-changed";
pub const ERRORS_CHANGED: &str = "errors-changed";
pub const EVENTS_UPDATED: &str = "events-updated";
pub const NEWS_UPDATED: &str = "news-updated";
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

pub fn synchronisation(app: &AppHandle, event: Event) {
    match event {
        Event::Done(what) => {
            tray::portfolio_changed(app);
            emit(app, SYNC_DONE, SyncDone { what });
        }
        Event::Prices(prices) => emit(app, PRICES, prices),
        Event::Alert(alert) => alert_triggered(app, alert),
        Event::EventsUpdated(isin) => events_updated(app, isin),
    }
}

/// Shows the Windows notification and tells the screen.
fn alert_triggered(app: &AppHandle, alert: Triggered) {
    let shown = app
        .notification()
        .builder()
        .title(&alert.name)
        .body(alert.message())
        .show();
    if let Err(error) = shown {
        tracing::warn!(%error, "could not show a notification");
    }
    emit(app, ALERT_TRIGGERED, alert);
}

fn emit<T: Serialize + Clone>(app: &AppHandle, event: &str, payload: T) {
    if let Err(error) = app.emit(event, payload) {
        tracing::warn!(%error, event, "could not emit an event");
    }
}
