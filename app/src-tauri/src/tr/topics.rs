//! The only requests this application sends to Trade Republic, besides the login.
//! Nothing here can place an order, change a savings plan or move money.

use reqwest::Method;
use serde_json::{json, Value};

use crate::error::AppError;
use crate::tr::auth::{CallError, TrSession};
use crate::tr::ws::{Channel, Subscription};

const EXPORT_PATH: &str = "/api/v1/portfolio-analytics/transactions/export";

pub async fn account_pairs(channel: &Channel) -> Result<Value, AppError> {
    channel.request(json!({ "type": "accountPairs" })).await
}

pub async fn compact_portfolio_by_type(
    channel: &Channel,
    securities_account: &str,
) -> Result<Value, AppError> {
    channel
        .request(json!({ "type": "compactPortfolioByType", "secAccNo": securities_account }))
        .await
}

pub async fn instrument(channel: &Channel, isin: &str) -> Result<Value, AppError> {
    channel
        .request(json!({ "type": "instrument", "id": isin }))
        .await
}

pub async fn stock_details(channel: &Channel, isin: &str) -> Result<Value, AppError> {
    channel
        .request(json!({ "type": "stockDetails", "id": isin }))
        .await
}

/// What a fund is made of: its weights by country among others.
pub async fn etf_details(channel: &Channel, isin: &str) -> Result<Value, AppError> {
    channel
        .request(json!({ "type": "etfDetails", "id": isin }))
        .await
}

pub async fn neon_news(channel: &Channel, isin: &str) -> Result<Value, AppError> {
    channel
        .request(json!({ "type": "neonNews", "isin": isin }))
        .await
}

pub async fn instrument_suitability(channel: &Channel, isin: &str) -> Result<Value, AppError> {
    channel
        .request(json!({ "type": "instrumentSuitability", "instrumentId": isin }))
        .await
}

pub fn ticker(channel: &Channel, isin: &str, exchange: &str) -> Subscription {
    channel.subscribe(json!({ "type": "ticker", "id": format!("{isin}.{exchange}") }))
}

pub async fn neon_search(channel: &Channel, query: &str) -> Result<Value, AppError> {
    channel
        .request(json!({
            "type": "neonSearch",
            "data": { "q": query, "page": 1, "pageSize": 20, "filter": [] }
        }))
        .await
}

pub async fn neon_search_tags(channel: &Channel) -> Result<Value, AppError> {
    channel.request(json!({ "type": "neonSearchTags" })).await
}

pub async fn watchlist(channel: &Channel) -> Result<Value, AppError> {
    channel.request(json!({ "type": "watchlist" })).await
}

pub async fn add_to_watchlist(channel: &Channel, isin: &str) -> Result<Value, AppError> {
    channel
        .request(json!({ "type": "addToWatchlist", "instrumentId": isin }))
        .await
}

pub async fn remove_from_watchlist(channel: &Channel, isin: &str) -> Result<Value, AppError> {
    channel
        .request(json!({ "type": "removeFromWatchlist", "instrumentId": isin }))
        .await
}

/// `history` must be the history channel.
pub async fn aggregate_history_light(
    history: &Channel,
    isin: &str,
    exchange: &str,
) -> Result<Value, AppError> {
    history
        .request(json!({
            "type": "aggregateHistoryLight",
            "range": "1y",
            "id": format!("{isin}.{exchange}")
        }))
        .await
}

/// Prices of the current day, one every ten minutes. `history` must be the history channel.
pub async fn aggregate_history_day(
    history: &Channel,
    isin: &str,
    exchange: &str,
) -> Result<Value, AppError> {
    history
        .request(json!({
            "type": "aggregateHistoryLight",
            "range": "1d",
            "id": format!("{isin}.{exchange}")
        }))
        .await
}

pub async fn timeline_transactions(
    channel: &Channel,
    after: Option<&str>,
) -> Result<Value, AppError> {
    channel
        .request(json!({ "type": "timelineTransactions", "after": after }))
        .await
}

pub async fn timeline_detail_v2(channel: &Channel, id: &str) -> Result<Value, AppError> {
    channel
        .request(json!({ "type": "timelineDetailV2", "id": id }))
        .await
}

pub async fn account(session: &TrSession) -> Result<Value, CallError> {
    session
        .web_json("account", Method::GET, "/api/v2/auth/account", None)
        .await
}

pub async fn relationships(session: &TrSession) -> Result<Value, CallError> {
    session
        .web_json(
            "relationships",
            Method::GET,
            "/api/v1/customer/relationships/detailed",
            None,
        )
        .await
}

pub async fn export_request(session: &TrSession, body: &Value) -> Result<Value, CallError> {
    let path = format!("{EXPORT_PATH}/request");
    session
        .web_json("export", Method::POST, &path, Some(body))
        .await
}

pub async fn export_status(session: &TrSession, job_id: &str) -> Result<Value, CallError> {
    let path = format!("{EXPORT_PATH}/status?jobId={}", urlencoding::encode(job_id));
    session.web_json("export", Method::GET, &path, None).await
}

/// The answer is a CSV file.
pub async fn export_download(session: &TrSession, job_id: &str) -> Result<String, CallError> {
    let path = format!(
        "{EXPORT_PATH}/download?jobId={}",
        urlencoding::encode(job_id)
    );
    session.web_text("export", Method::GET, &path, None).await
}
