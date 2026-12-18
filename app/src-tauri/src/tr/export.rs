//! Official CSV export of the operations: asking for it and waiting for the file (§ 6.1).
//! Reading the file is the job of the connector (`broker::trade_republic`).

use std::time::Duration;

use chrono::NaiveDate;
use serde_json::json;
use tokio::time::sleep;

use crate::error::AppError;
use crate::tr::auth::TrSession;
use crate::tr::models::{self, ExportJob};
use crate::tr::topics;

const TOPIC: &str = "export";
const STATUS_INTERVAL: Duration = Duration::from_secs(2);
const STATUS_CHECKS: usize = 150;

/// Asks for the export between two days and waits for the file.
pub async fn download(
    session: &TrSession,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<String, AppError> {
    // The web calls have already recorded their failures.
    let failed = |message: String| AppError::Tr {
        topic: TOPIC.into(),
        message,
    };
    let body = json!({ "from": from.to_string(), "to": to.to_string() });
    let answer = topics::export_request(session, &body)
        .await
        .map_err(|error| failed(error.code()))?;
    let job: ExportJob = models::read(answer)?;
    for _ in 0..STATUS_CHECKS {
        sleep(STATUS_INTERVAL).await;
        let answer = topics::export_status(session, &job.job_id)
            .await
            .map_err(|error| failed(error.code()))?;
        let status: ExportJob = models::read(answer)?;
        match status.status.as_str() {
            "COMPLETED" => {
                return topics::export_download(session, &job.job_id)
                    .await
                    .map_err(|error| failed(error.code()));
            }
            "PENDING" | "RUNNING" | "PROCESSING" => {}
            other => return Err(AppError::Invalid(format!("Export en échec : {other}"))),
        }
    }
    Err(AppError::Invalid("Export non terminé à temps".into()))
}
