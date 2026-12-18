//! Unofficial Trade Republic access. Read only: no order, savings plan or transfer exists here.

pub mod auth;
pub mod delta;
pub mod device;
pub mod export;
pub mod models;
#[cfg(test)]
mod read_only;
pub mod topics;
pub mod ws;

use crate::db::{repo, Db};
use crate::error::AppError;

pub const HOST: &str = "https://api.traderepublic.com";
pub const WS_URL: &str = "wss://api.traderepublic.com";
pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/146.0.0.0 Safari/537.36";
pub const APP_VERSION: &str = "2.2631.13";
pub const WEB_PLATFORM: &str = "web-pro";
pub const SESSION_REFRESH_SECS: u64 = 290;
pub const WS_PROTOCOL_MAIN: u32 = 31;
pub const WS_PROTOCOL_HISTORY: u32 = 34;

/// How the application identifies itself. The `settings` table can override each value,
/// so that a version rejected by Trade Republic can be fixed without rebuilding.
#[derive(Debug, Clone)]
pub struct Profile {
    pub app_version: String,
    pub platform: String,
    pub user_agent: String,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            app_version: APP_VERSION.into(),
            platform: WEB_PLATFORM.into(),
            user_agent: USER_AGENT.into(),
        }
    }
}

impl Profile {
    pub async fn load(db: &Db) -> Result<Self, AppError> {
        db.call(|conn| {
            let mut profile = Profile::default();
            for (key, field) in [
                ("tr.app_version", &mut profile.app_version),
                ("tr.platform", &mut profile.platform),
                ("tr.user_agent", &mut profile.user_agent),
            ] {
                if let Some(value) = repo::setting_get(conn, key)? {
                    *field = value;
                }
            }
            Ok(profile)
        })
        .await
    }
}
