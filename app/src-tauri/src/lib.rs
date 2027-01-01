pub mod ai;
pub mod alerts;
pub mod bourso;
pub mod broker;
pub mod commands;
pub mod db;
pub mod domain;
pub mod error;
pub mod events;
pub mod ig;
pub mod linxea;
pub mod market;
pub mod print;
pub mod secrets;
pub mod startup;
pub mod state;
pub mod sync;
pub mod tr;
pub mod tray;
pub mod update;
pub mod views;
pub mod workbook;
pub mod xtb;

#[cfg(test)]
mod photographie;

use std::error::Error;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use chrono::{NaiveDate, Timelike, Utc};
use chrono_tz::Europe::Paris;
use tauri::{App, AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::broadcast::error::RecvError;
use tokio::time::{interval_at, Instant};
use tracing_subscriber::EnvFilter;

use crate::state::AppState;

const CLOCK_TURN: Duration = Duration::from_secs(60);
const LOG_DIR: &str = "logs";

pub fn run() {
    let _ = rustls::crypto::ring::default_provider().install_default();

    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(update::PendingUpdate::default())
        .manage(tray::Tray::default())
        .setup(|app| {
            let data_dir = app.path().data_dir()?.join(state::APP_DIR_NAME);
            // Development builds only: try a version on a copy, never on the real database.
            #[cfg(debug_assertions)]
            let data_dir = std::env::var_os("VIGIE_DATA_DIR").map_or(data_dir, Into::into);
            if let Err(error) = start(app, &data_dir) {
                // The window is already there, empty: it would stay behind the box.
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
                startup::report(error.as_ref(), Some(&data_dir.join(LOG_DIR)));
                // An error returned from here only panics, which shows nothing.
                std::process::exit(1);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::auth_status,
            commands::auth_login,
            commands::auth_submit_code,
            commands::connection_logout,
            commands::ig_login,
            views::banque::bank_known,
            views::banque::bank_view,
            views::banque::bank_spending,
            views::banque::bank_categorise,
            views::banque::bank_login,
            views::banque::bank_confirm,
            views::banque::bank_cancel,
            views::banque::bank_accounts,
            views::banque::bank_choose,
            commands::watchlist_get,
            commands::watchlist_add,
            commands::watchlist_remove,
            commands::search,
            commands::instrument_get,
            commands::chart_choose_source,
            commands::chart_refresh_sources,
            commands::chart_data,
            commands::chart_other_source,
            commands::indicator_catalog,
            commands::portfolio_summary,
            commands::day_curve,
            commands::day_sparks,
            commands::position_detail,
            commands::alerts_list,
            commands::alert_add,
            commands::alert_remove,
            commands::alert_log,
            commands::settings_get,
            commands::settings_set,
            commands::errors_recent,
            views::actualites::news_feed,
            views::stress::exposure_get,
            views::outlook::outlook_get,
            views::dollar::dollar_effect,
            views::briefing::briefing_get,
            views::briefing::briefing_mark_read,
            views::attentes::expectations_get,
            views::attentes::expectations_add,
            views::attentes::guidance_add,
            views::attentes::guidance_remove,
            views::attentes::expectations_archive,
            views::attentes::expectations_archive_state,
            views::attentes::expectations_import,
            views::attentes::expectations_delete,
            views::bilan::bilan_get,
            views::bilan::benchmark_curve,
            views::comparaison::compare_data,
            views::evenements::chart_events,
            views::evenements::agenda,
            views::evenements::why_moving,
            views::fiche::instrument_sheet,
            views::fiche::technical_sheet,
            views::fiche::news_list,
            views::fiche::open_link,
            views::fiscalite::tax_year,
            views::fiscalite::tax_simulate,
            views::fiscalite::tax_export,
            views::fiscalite::open_folder,
            views::frais::fees_projection,
            views::frais::fund_equivalents,
            views::frais::fund_equivalent_save,
            views::frais::fund_equivalent_delete,
            views::connexions::connections_list,
            views::connexions::catalogue_list,
            views::imports::import_preview,
            views::imports::import_titles,
            views::imports::import_check,
            views::imports::import_commit,
            views::imports::import_remove,
            views::imports::insurance_preview,
            views::imports::insurance_commit,
            views::connexions::connection_sync,
            views::connexions::connection_reconnect,
            views::insurance::insurance_view,
            views::insurance::insurance_sparks,
            views::leverage::leverage_view,
            views::leverage_chart::leverage_chart_data,
            views::brokers_day::leverage_periods,
            views::leverage_history::leverage_history,
            views::leverage_history::leverage_curve,
            views::leverage_margin::leverage_margin,
            views::leverage_margin::leverage_limit_save,
            views::leverage_margin::leverage_defence_save,
            views::leverage_trial::leverage_forecast,
            views::leverage_trial::leverage_moves,
            views::leverage_trial::leverage_workshop,
            views::leverage_trial::leverage_lighten,
            views::leverage_trial::leverage_crisis_save,
            views::leverage_trial::leverage_search,
            views::leverage_trial::leverage_market_read,
            views::brokers_day::brokers_day,
            views::connexions::connections_sync_all,
            views::projection::projection_run,
            views::projection::past_rates,
            views::repartition::allocation_target,
            views::repartition::allocation_target_save,
            views::screener::screener_get,
            views::screener::screener_update,
            print::print_page,
            update::update_check,
            update::update_install,
            update::app_version,
            views::claude::ai_status,
            views::claude::ai_set_access,
            views::claude::ai_set_key,
            views::claude::ai_remove_key,
            views::claude::ai_set_options,
            views::claude::ai_consent,
            views::claude::ai_test,
            views::claude::ai_running,
            views::claude::ai_analyze_instrument,
            views::claude::ai_analyses_list,
            views::claude::ai_analysis_get,
            views::claude::ai_brief_today,
            views::claude::ai_brief_run,
            views::claude::assistant_send,
            views::claude::assistant_reset,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|error| {
            startup::report(&error, None);
            std::process::exit(1);
        });
}

fn start(app: &mut App, data_dir: &Path) -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all(data_dir)?;
    init_logging(&data_dir.join(LOG_DIR))?;
    let for_errors = app.handle().clone();
    let for_sync = app.handle().clone();
    let app_state = AppState::new(
        data_dir,
        move || events::errors_changed(&for_errors),
        Arc::new(move |event| events::synchronisation(&for_sync, event)),
    )?;
    app.manage(app_state);
    tray::start(app.handle());
    // Registered before the first notification, which would otherwise report nothing.
    let for_clicks = app.handle().clone();
    app.notification()
        .on_action(move |performed| events::notification_clicked(&for_clicks, performed))?;
    // Before the connection, whose first candles must be heard.
    start_alert_checks(app.handle().clone());
    start_connection(app.handle().clone());
    start_other_connections(app.handle().clone());
    start_market_quotes(app.handle());
    start_chart_updates(app.handle().clone());
    tracing::info!("application started");
    Ok(())
}

/// Connects in the background so that the screen shows at once.
fn start_connection(app: AppHandle) {
    let session = Arc::clone(&app.state::<AppState>().session);
    // Set before the screen asks for the status, so it does not flash the login view.
    let resume = session.prepare_resume();
    let mut status = session.subscribe_status();

    tauri::async_runtime::spawn(async move {
        loop {
            let current = status.borrow_and_update().clone();
            app.state::<AppState>().follow_connection(current.state);
            events::status(&app, current);
            events::connections_changed(&app);
            if status.changed().await.is_err() {
                break;
            }
        }
    });
    tauri::async_runtime::spawn(Arc::clone(&session).keep_alive());
    if let Some(attempt) = resume {
        tauri::async_runtime::spawn(async move { session.resume(attempt).await });
    }
}

/// Connects again, in the background, the brokers whose identifiers the vault holds.
fn start_other_connections(app: AppHandle) {
    let ig = Arc::clone(&app.state::<AppState>().ig);
    tauri::async_runtime::spawn(async move { ig.resume().await });
    let bourso = Arc::clone(&app.state::<AppState>().bourso);
    tauri::async_runtime::spawn(async move { bourso.resume().await });
}

/// Whether the main window can be seen now.
fn window_visible(app: &AppHandle) -> impl Fn() -> bool + Send + 'static {
    let app = app.clone();
    move || {
        app.get_webview_window("main").is_some_and(|window| {
            window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(true)
        })
    }
}

/// Prices what is held at the brokers that give no price, whatever is connected (PLAN-11 D6).
fn start_market_quotes(app: &AppHandle) {
    let quotes = app.state::<AppState>().market_quotes();
    tauri::async_runtime::spawn(sync::quotes::run(quotes, window_visible(app)));
}

fn start_chart_updates(app: AppHandle) {
    let (market, displayed) = {
        let state = app.state::<AppState>();
        (Arc::clone(&state.market), state.displayed.subscribe())
    };
    let visible = window_visible(&app);
    tauri::async_runtime::spawn(market::candles::keep_updated(
        market,
        displayed,
        visible,
        move |series| events::candles_updated(&app, series.isin.clone(), series.unit.clone()),
    ));
}

/// Judges the alerts that do not follow a price: on the daily candles at launch and after each
/// completion, and on the dates of the results once a day from 8 in the morning in Paris. The
/// five years of the PEA are looked at at the same time.
fn start_alert_checks(app: AppHandle) {
    let mut daily = app.state::<AppState>().market.daily_updates();
    let for_closes = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut series = None;
        loop {
            let state = for_closes.state::<AppState>();
            let (today, now) = alerts::today_and_now();
            let found = alerts::check_closes(&state.db, series, today, now).await;
            state.tell_alerts(found).await;
            series = match daily.recv().await {
                Ok(updated) => Some(updated),
                // Some were missed: everything is judged again.
                Err(RecvError::Lagged(_)) => None,
                Err(RecvError::Closed) => break,
            };
        }
    });
    tauri::async_runtime::spawn(async move {
        let mut done = None;
        // The first turn leaves time to connect, so that the dates can be read again.
        let mut turns = interval_at(Instant::now() + CLOCK_TURN / 2, CLOCK_TURN);
        loop {
            turns.tick().await;
            let now = Utc::now().with_timezone(&Paris);
            if !alerts::morning_due(now.hour(), now.date_naive(), done) {
                continue;
            }
            done = Some(now.date_naive());
            check_pea_five_years(&app, now.date_naive()).await;
            check_results_soon(&app).await;
        }
    });
}

async fn check_pea_five_years(app: &AppHandle, today: NaiveDate) {
    match views::fiscalite::five_years_due(&app.state::<AppState>().db, today).await {
        Ok(true) => events::pea_five_years(app),
        Ok(false) => {}
        Err(error) => tracing::warn!(%error, "could not read the date of the PEA"),
    }
}

async fn check_results_soon(app: &AppHandle) {
    let state = app.state::<AppState>();
    let isins = match alerts::earnings_isins(&state.db).await {
        Ok(isins) => isins,
        Err(error) => {
            state.tell_alerts(Err(error)).await;
            return;
        }
    };
    for isin in isins {
        views::evenements::update_dates(&state, &isin).await;
        let (today, now) = alerts::today_and_now();
        let found = alerts::check_earnings(&state.db, &isin, today, now).await;
        state.tell_alerts(found).await;
    }
}

fn init_logging(directory: &Path) -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all(directory)?;
    let appender = tracing_appender::rolling::daily(directory, "mon-suivi.log");
    // Fixed level: verbose network logs would contain session cookies.
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::new("info"))
        .with_ansi(false)
        .with_writer(appender)
        .try_init()
        .map_err(|error| error.to_string())?;
    Ok(())
}
