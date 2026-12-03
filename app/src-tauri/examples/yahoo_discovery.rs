//! Survey of what Yahoo Finance answers about results and funds (PLAN-4 § 4.1, lot 33).
//! Only public instruments are asked, and the token is never written.
//! `cargo run --example yahoo_discovery`.

use std::error::Error;
use std::path::PathBuf;
use std::time::Duration;

use chrono::{Months, Utc};
use mon_suivi_lib::tr::USER_AGENT;
use reqwest::header;
use serde_json::Value;

const CONSENT: &str = "https://fc.yahoo.com";
const CRUMB: &str = "https://query1.finance.yahoo.com/v1/test/getcrumb";
const SUMMARY: &str = "https://query2.finance.yahoo.com/v10/finance/quoteSummary";
const SERIES: &str =
    "https://query2.finance.yahoo.com/ws/fundamentals-timeseries/v1/finance/timeseries";
const STOCKS: [&str; 4] = ["TSLA", "TTE.PA", "AIR.PA", "TL0.DE"];
const FUNDS: [&str; 3] = ["EUNL.DE", "SXR8.DE", "CW8.PA"];
const STOCK_MODULES: &str = "earningsHistory,earnings,calendarEvents";
const FUND_MODULES: &str = "topHoldings,fundProfile";
const SERIES_TYPES: &str = "quarterlyDilutedEPS,quarterlyTotalRevenue";
const PAUSE: Duration = Duration::from_millis(300);

struct Survey {
    http: reqwest::Client,
    folder: PathBuf,
    crumb: Option<String>,
}

impl Survey {
    async fn get(&self, url: &str) -> Result<(u16, String), reqwest::Error> {
        tokio::time::sleep(PAUSE).await;
        let response = self
            .http
            .get(url)
            .header(header::USER_AGENT, USER_AGENT)
            .send()
            .await?;
        let status = response.status().as_u16();
        Ok((status, response.text().await?))
    }

    /// Asks `url` and writes the answer, when it is JSON, under `name`.
    async fn save(&self, name: &str, url: &str) -> Result<(), Box<dyn Error>> {
        let (status, mut body) = self.get(url).await?;
        if let Some(crumb) = &self.crumb {
            body = body.replace(crumb.as_str(), "<jeton>");
        }
        match serde_json::from_str::<Value>(&body) {
            Ok(json) => {
                let text = serde_json::to_string_pretty(&json)?;
                println!("{name}: HTTP {status}, {} octets", text.len());
                std::fs::write(self.folder.join(format!("{name}.json")), text + "\n")?;
            }
            Err(_) => println!("{name}: HTTP {status}, réponse qui n'est pas du JSON"),
        }
        Ok(())
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../docs/yahoo-samples");
    std::fs::create_dir_all(&folder)?;
    let mut survey = Survey {
        // Its own cookies, apart from those of Trade Republic.
        http: reqwest::Client::builder()
            .cookie_store(true)
            .timeout(Duration::from_secs(30))
            .build()?,
        folder,
        crumb: None,
    };

    let (status, _) = survey.get(CONSENT).await?;
    println!("cookie: HTTP {status}");
    let (status, body) = survey.get(CRUMB).await?;
    let obtained = status == 200 && !body.is_empty() && !body.contains(['<', ' ', '{']);
    println!(
        "jeton: HTTP {status}, {}",
        if obtained { "obtenu" } else { "refusé" }
    );
    survey.crumb = obtained.then_some(body);

    if let Some(crumb) = &survey.crumb {
        let crumb = urlencoding::encode(crumb).into_owned();
        let requests = STOCKS
            .iter()
            .map(|symbol| (symbol, STOCK_MODULES))
            .chain(FUNDS.iter().map(|symbol| (symbol, FUND_MODULES)));
        for (symbol, modules) in requests {
            let url = format!("{SUMMARY}/{symbol}?modules={modules}&crumb={crumb}");
            survey.save(&format!("quoteSummary-{symbol}"), &url).await?;
        }
    }

    let now = Utc::now();
    let start = now
        .checked_sub_months(Months::new(60))
        .ok_or("date hors limites")?;
    for symbol in ["TSLA", "TTE.PA"] {
        let url = format!(
            "{SERIES}/{symbol}?symbol={symbol}&type={SERIES_TYPES}&period1={}&period2={}",
            start.timestamp(),
            now.timestamp()
        );
        survey.save(&format!("timeseries-{symbol}"), &url).await?;
    }
    Ok(())
}
