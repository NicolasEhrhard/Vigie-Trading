//! Headers sent on login and session calls only.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use chrono::{DateTime, Offset, Utc};
use chrono_tz::Europe::Paris;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT_LANGUAGE, USER_AGENT};
use serde_json::{json, Value};
use sha2::{Digest, Sha512};

use crate::error::AppError;
use crate::tr::Profile;

pub fn login_headers(profile: &Profile) -> Result<HeaderMap, AppError> {
    let device = STANDARD.encode(current_device_info().to_string());
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, header_value(&profile.user_agent)?);
    headers.insert(
        HeaderName::from_static("x-tr-device-info"),
        header_value(&device)?,
    );
    headers.insert(
        HeaderName::from_static("x-tr-app-version"),
        header_value(&profile.app_version)?,
    );
    headers.insert(
        HeaderName::from_static("x-tr-platform"),
        header_value(&profile.platform)?,
    );
    headers.insert(ACCEPT_LANGUAGE, HeaderValue::from_static("fr"));
    Ok(headers)
}

fn header_value(value: &str) -> Result<HeaderValue, AppError> {
    HeaderValue::from_str(value).map_err(|_| AppError::Invalid(format!("invalid header: {value}")))
}

fn current_device_info() -> Value {
    let host_name = gethostname::gethostname().to_string_lossy().into_owned();
    let cores = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1);
    device_info(&host_name, paris_timezone_offset(Utc::now()), cores)
}

fn device_info(host_name: &str, timezone_offset: i32, cores: usize) -> Value {
    json!({
        "stableDeviceId": stable_device_id(host_name),
        "browser": "Chrome",
        "browserVersion": "146.0.0.0",
        "os": "Windows",
        "osVersion": "10",
        "timezone": "Europe/Paris",
        "timezoneOffset": timezone_offset,
        "screen": "1920x1080x24",
        "preferredLanguages": ["fr-FR", "fr"],
        "numberOfCores": cores,
    })
}

fn stable_device_id(host_name: &str) -> String {
    let seed = format!("{host_name}|mon-suivi|x86_64|Windows");
    Sha512::digest(seed.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Minutes, with the sign used by JavaScript: -60 in winter, -120 in summer.
fn paris_timezone_offset(now: DateTime<Utc>) -> i32 {
    -(now.with_timezone(&Paris).offset().fix().local_minus_utc() / 60)
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn device_info_has_exactly_the_ten_keys() {
        let info = device_info("PC", -60, 8);
        let mut keys: Vec<&str> = info
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "browser",
                "browserVersion",
                "numberOfCores",
                "os",
                "osVersion",
                "preferredLanguages",
                "screen",
                "stableDeviceId",
                "timezone",
                "timezoneOffset",
            ]
        );
    }

    #[test]
    fn device_id_is_a_stable_lowercase_sha512() {
        let id = stable_device_id("PC");
        assert_eq!(id.len(), 128);
        assert!(id.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')));
        assert_eq!(id, stable_device_id("PC"));
        assert_ne!(id, stable_device_id("OTHER"));
    }

    #[test]
    fn timezone_offset_follows_paris() {
        let winter = Utc.with_ymd_and_hms(2026, 1, 15, 12, 0, 0).unwrap();
        let summer = Utc.with_ymd_and_hms(2026, 7, 15, 12, 0, 0).unwrap();
        assert_eq!(paris_timezone_offset(winter), -60);
        assert_eq!(paris_timezone_offset(summer), -120);
    }
}
