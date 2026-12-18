//! The icon of the notification area (§ 5.2 of PLAN-4): the gain of the day under the mouse, a
//! short menu, and the window kept there when the user asks for it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chrono::{DateTime, Utc};
use chrono_tz::Europe::Paris;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Window, WindowEvent, Wry};
use tauri_plugin_notification::NotificationExt;

use crate::alerts;
use crate::commands::{read_entries, summarise, today, Entry};
use crate::db::{connections, repo};
use crate::events;
use crate::state::{AppState, ConnectionState};
use crate::sync::PriceBoard;

/// Closing the window hides it instead of quitting.
const KEEP_KEY: &str = "tray.keep";
/// Copy of the discreet mode of the screen.
const DISCREET_KEY: &str = "ui.discret";
/// The notification of the first hiding has been shown.
const NOTICE_KEY: &str = "tray.notice_shown";

const ID: &str = "vigie";
const WINDOW: &str = "main";
const OPEN: &str = "ouvrir";
const DISCREET: &str = "discret";
const QUIT: &str = "quitter";
const REFRESH: Duration = Duration::from_secs(5);
/// Windows cuts a longer tooltip.
const TOOLTIP_UNITS: usize = 127;
const NOTICE: &str = "Vigie continue de veiller dans la zone de notification.";

#[derive(Default)]
pub struct Tray {
    keep: AtomicBool,
    /// The entries kept in memory must be read again.
    stale: AtomicBool,
    discreet: Mutex<Option<CheckMenuItem<Wry>>>,
}

impl Tray {
    fn discreet(&self) -> MutexGuard<'_, Option<CheckMenuItem<Wry>>> {
        self.discreet.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn check_discreet(&self, on: bool) {
        if let Some(item) = self.discreet().as_ref() {
            if let Err(error) = item.set_checked(on) {
                tracing::warn!(%error, "could not check the menu of the tray");
            }
        }
    }
}

/// Creates the icon and keeps its text up to date. `Tray` and `AppState` must be managed.
pub fn start(app: &AppHandle) {
    // Without an icon the application still works, and closing its window quits it.
    if let Err(error) = create(app) {
        tracing::warn!(%error, "could not create the tray icon");
        return;
    }
    tauri::async_runtime::spawn(follow(app.clone()));
}

fn create(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, OPEN, "Ouvrir Vigie", true, None::<&str>)?;
    let discreet =
        CheckMenuItem::with_id(app, DISCREET, "Mode discret", true, false, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, QUIT, "Quitter Vigie", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &discreet, &separator, &quit])?;

    let mut builder = TrayIconBuilder::with_id(ID)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            OPEN => open_window(app),
            DISCREET => toggle_discreet(app.clone()),
            QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                open_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    *app.state::<Tray>().discreet() = Some(discreet);
    Ok(())
}

pub(crate) fn open_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window(WINDOW) else {
        return;
    };
    let shown = window
        .show()
        .and_then(|()| window.unminimize())
        .and_then(|()| window.set_focus());
    if let Err(error) = shown {
        tracing::warn!(%error, "could not show the window");
    }
}

/// The box of the menu: the setting changes, then the screen follows.
fn toggle_discreet(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let toggled = app
            .state::<AppState>()
            .db
            .call(|conn| {
                let on = repo::setting_get(conn, DISCREET_KEY)?.as_deref() != Some("1");
                repo::setting_set(conn, DISCREET_KEY, if on { "1" } else { "0" })?;
                Ok(on)
            })
            .await;
        match toggled {
            Ok(on) => {
                app.state::<Tray>().check_discreet(on);
                events::discreet_changed(&app, on);
            }
            Err(error) => tracing::warn!(%error, "could not change the discreet mode"),
        }
    });
}

/// The screen wrote a setting.
pub fn setting_changed(app: &AppHandle, key: &str, value: &str) {
    let Some(tray) = app.try_state::<Tray>() else {
        return;
    };
    match key {
        KEEP_KEY => tray.keep.store(value == "1", Ordering::Relaxed),
        DISCREET_KEY => tray.check_discreet(value == "1"),
        _ => {}
    }
}

/// A synchronisation ended: the entries are read again at the next turn.
pub fn portfolio_changed(app: &AppHandle) {
    if let Some(tray) = app.try_state::<Tray>() {
        tray.stale.store(true, Ordering::Relaxed);
    }
}

/// Hides the window instead of closing it, when the setting asks for it.
pub fn window_event(window: &Window, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    let app = window.app_handle();
    // A hidden window without an icon could not be brought back.
    let keep = app
        .try_state::<Tray>()
        .is_some_and(|tray| tray.keep.load(Ordering::Relaxed))
        && app.tray_by_id(ID).is_some();
    if window.label() != WINDOW || !keep {
        return;
    }
    match window.hide() {
        Ok(()) => {
            api.prevent_close();
            tell_once(app.clone());
        }
        Err(error) => tracing::warn!(%error, "could not hide the window"),
    }
}

fn tell_once(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let first = app
            .state::<AppState>()
            .db
            .call(|conn| {
                let first = repo::setting_get(conn, NOTICE_KEY)?.is_none();
                repo::setting_set(conn, NOTICE_KEY, "1")?;
                Ok(first)
            })
            .await;
        if !matches!(first, Ok(true)) {
            return;
        }
        let shown = app
            .notification()
            .builder()
            .title("Vigie")
            .body(NOTICE)
            .show();
        if let Err(error) = shown {
            tracing::warn!(%error, "could not show a notification");
        }
    });
}

/// Writes the tooltip every few seconds, only when its text changes. The entries are read again
/// after a synchronisation only, not at each price.
async fn follow(app: AppHandle) {
    let keep = app
        .state::<AppState>()
        .db
        .call(|conn| repo::setting_get(conn, KEEP_KEY))
        .await;
    if let Ok(keep) = keep {
        app.state::<Tray>()
            .keep
            .store(keep.as_deref() == Some("1"), Ordering::Relaxed);
    }

    let mut entries: Option<Vec<Entry>> = None;
    let mut written: Option<Texts> = None;
    let mut turns = tokio::time::interval(REFRESH);
    loop {
        turns.tick().await;
        let state = app.state::<AppState>();
        let tray = app.state::<Tray>();
        if tray.stale.swap(false, Ordering::Relaxed) || entries.is_none() {
            match state.db.call(read_entries).await {
                Ok(read) => entries = Some(read),
                Err(error) => {
                    tracing::warn!(%error, "could not read the portfolio for the tray");
                    tray.stale.store(true, Ordering::Relaxed);
                }
            }
        }
        let discreet = state
            .db
            .call(|conn| repo::setting_get(conn, DISCREET_KEY))
            .await
            // When the setting cannot be read, no amount is shown.
            .map_or(true, |value| value.as_deref() == Some("1"));
        tray.check_discreet(discreet);
        let connected =
            state.session.subscribe_status().borrow().state == ConnectionState::Connected;
        // Nothing is connected: the tooltip says how old the figures Vigie holds are.
        let as_of = if connected {
            None
        } else {
            state
                .db
                .call(|conn| Ok(last_data(&connections::list(conn)?)))
                .await
                .unwrap_or(None)
        };
        let day = entries
            .as_deref()
            .and_then(|entries| gain_of_the_day(entries, &state.prices));
        if connected {
            check_portfolio(&state, entries.as_deref(), day).await;
        }
        let texts = texts(discreet, connected, as_of, day);
        if written.as_ref() == Some(&texts) {
            continue;
        }
        let Some(icon) = app.tray_by_id(ID) else {
            continue;
        };
        let mut result = icon.set_tooltip(Some(&texts.tooltip));
        // The menu bar of the Mac has room for the text next to the icon.
        if cfg!(target_os = "macos") {
            result = result.and_then(|()| icon.set_title(texts.title.as_deref()));
        }
        match result {
            Ok(()) => written = Some(texts),
            Err(error) => tracing::warn!(%error, "could not write the tray icon"),
        }
    }
}

/// The figures of the square of the top bar, all accounts together.
#[derive(Debug, Clone, Copy)]
struct Day {
    gain: f64,
    pct: Option<f64>,
}

/// `None` while no price has arrived for anything held.
fn gain_of_the_day(entries: &[Entry], prices: &PriceBoard) -> Option<Day> {
    let held: Vec<&Entry> = entries.iter().filter(|entry| entry.qty > 0.0).collect();
    let waiting = !held.is_empty() && held.iter().all(|entry| prices.get(&entry.isin).is_none());
    if entries.is_empty() || waiting {
        return None;
    }
    let summary = summarise(entries, prices, today(), Utc::now().timestamp());
    Some(Day {
        gain: summary.today.gain,
        pct: summary.today.pct,
    })
}

/// The alert of the whole portfolio, judged only once a price of today has arrived: before the
/// opening, the figure still tells the day before.
async fn check_portfolio(state: &AppState, entries: Option<&[Entry]>, day: Option<Day>) {
    let (Some(entries), Some(pct)) = (entries, day.and_then(|day| day.pct)) else {
        return;
    };
    let today = today();
    let current = entries
        .iter()
        .filter(|entry| entry.qty > 0.0)
        .filter_map(|entry| state.prices.get(&entry.isin)?.day)
        .any(|day| day == today);
    if !current {
        return;
    }
    let found = alerts::check_portfolio(&state.db, pct, today, Utc::now().timestamp()).await;
    state.tell_alerts(found).await;
}

#[derive(Debug, PartialEq, Eq)]
struct Texts {
    tooltip: String,
    /// Next to the icon on a Mac.
    title: Option<String>,
}

/// The latest moment that the data of any connection describe.
fn last_data(rows: &[connections::ConnectionRow]) -> Option<i64> {
    rows.iter().filter_map(|row| row.data_as_of).max()
}

/// What the tooltip says when nothing is connected (PLAN-8 § 5.3).
fn offline_text(as_of: Option<i64>) -> String {
    match as_of.and_then(|ts| DateTime::from_timestamp(ts, 0)) {
        Some(moment) => format!(
            "Données du {}",
            moment.with_timezone(&Paris).format("%d/%m à %H:%M")
        ),
        None => "Aucun courtier".to_owned(),
    }
}

fn texts(discreet: bool, connected: bool, as_of: Option<i64>, day: Option<Day>) -> Texts {
    let text = if discreet {
        "Mode discret".to_owned()
    } else if !connected {
        offline_text(as_of)
    } else if let Some(day) = day {
        let pct = day.pct.map_or_else(
            || "—".to_owned(),
            |pct| format!("{}{} %", sign(pct), number(pct)),
        );
        format!(
            "Aujourd'hui {}{} € ({pct})",
            sign(day.gain),
            number(day.gain)
        )
    } else {
        "En attente des cours".to_owned()
    };
    Texts {
        tooltip: cut(&format!("Vigie · {text}")),
        title: (!discreet).then_some(text),
    }
}

/// As `signe` of the screen.
fn sign(value: f64) -> &'static str {
    if value > 0.0 {
        "+"
    } else if value < 0.0 {
        "−"
    } else {
        ""
    }
}

/// The size of a number as the screen writes it in French: two decimals, a comma, and thousands
/// set apart by a narrow space.
fn number(value: f64) -> String {
    let cents = (value.abs() * 100.0).round() as u64;
    let digits = (cents / 100).to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('\u{202f}');
        }
        grouped.push(digit);
    }
    format!("{grouped},{:02}", cents % 100)
}

/// At most the length that Windows shows, counted as it counts.
fn cut(text: &str) -> String {
    let mut units = 0;
    text.chars()
        .take_while(|character| {
            units += character.len_utf16();
            units <= TOOLTIP_UNITS
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(gain: f64, pct: f64) -> Option<Day> {
        Some(Day {
            gain,
            pct: Some(pct),
        })
    }

    /// The 15 December 2026 at 18:02 in Paris.
    const SYNCED: i64 = 1_797_354_120;

    fn tooltip(discreet: bool, connected: bool, day: Option<Day>) -> String {
        texts(discreet, connected, Some(SYNCED), day).tooltip
    }

    #[test]
    fn the_tooltip_tells_a_gain_a_loss_and_nothing() {
        assert_eq!(
            tooltip(false, true, day(123.45, 0.82)),
            "Vigie · Aujourd'hui +123,45 € (+0,82 %)"
        );
        assert_eq!(
            tooltip(false, true, day(-1234.5, -2.4)),
            "Vigie · Aujourd'hui −1\u{202f}234,50 € (−2,40 %)"
        );
        assert_eq!(
            tooltip(false, true, day(0.0, 0.0)),
            "Vigie · Aujourd'hui 0,00 € (0,00 %)"
        );
        let unknown = Some(Day {
            gain: 5.0,
            pct: None,
        });
        assert_eq!(
            tooltip(false, true, unknown),
            "Vigie · Aujourd'hui +5,00 € (—)"
        );
    }

    #[test]
    fn the_tooltip_tells_why_there_is_no_figure() {
        assert_eq!(tooltip(false, true, None), "Vigie · En attente des cours");
        assert_eq!(
            tooltip(false, false, day(1.0, 1.0)),
            "Vigie · Données du 15/12 à 18:02"
        );
        // Without any data, nothing was ever connected.
        assert_eq!(
            texts(false, false, None, None).tooltip,
            "Vigie · Aucun courtier"
        );
        assert_eq!(tooltip(true, true, day(1.0, 1.0)), "Vigie · Mode discret");
        assert_eq!(tooltip(true, false, None), "Vigie · Mode discret");
    }

    #[test]
    fn the_date_of_the_figures_is_the_latest_of_all_connections() {
        let row = |data_as_of| connections::ConnectionRow {
            id: "x".to_owned(),
            broker: "FICTIF".to_owned(),
            label: "x".to_owned(),
            environment: "LIVE".to_owned(),
            colour: None,
            created_at: None,
            last_sync_at: data_as_of,
            data_as_of,
        };
        assert_eq!(last_data(&[]), None);
        assert_eq!(last_data(&[row(None)]), None);
        assert_eq!(
            last_data(&[row(Some(10)), row(None), row(Some(30))]),
            Some(30)
        );
        assert_eq!(offline_text(None), "Aucun courtier");
    }

    #[test]
    fn the_menu_bar_of_the_mac_has_the_text_alone_and_nothing_in_discreet_mode() {
        assert_eq!(
            texts(false, true, None, day(1.0, 0.5)).title.as_deref(),
            Some("Aujourd'hui +1,00 € (+0,50 %)")
        );
        assert_eq!(texts(true, true, None, day(1.0, 0.5)).title, None);
    }

    #[test]
    fn the_tooltip_never_exceeds_what_windows_shows() {
        let length = |text: String| text.encode_utf16().count();
        assert!(length(tooltip(false, true, day(-1e17, -1e17))) <= TOOLTIP_UNITS);
        assert!(length(tooltip(false, true, day(f64::MAX, f64::MAX))) <= TOOLTIP_UNITS);
        assert_eq!(cut(&"é".repeat(200)).chars().count(), TOOLTIP_UNITS);
    }
}
