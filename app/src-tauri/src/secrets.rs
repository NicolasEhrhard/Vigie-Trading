//! Secrets live in the Windows Credential Manager, or the keychain of macOS, and nowhere else.

use cookie_store::serde::json;
use cookie_store::CookieStore;
use keyring::Entry;

use crate::error::AppError;

#[cfg(any(target_os = "macos", test))]
mod bundle;

const SERVICE: &str = "mon-suivi";
/// The vault of the trials: a copy of the data (`VIGIE_DATA_DIR`) never reads the real secrets.
#[cfg(any(debug_assertions, test))]
const TRIAL_SERVICE: &str = "mon-suivi-essai";
pub(crate) const PHONE: &str = "tr.phone";
pub(crate) const PIN: &str = "tr.pin";
#[cfg(any(target_os = "macos", test))]
pub(crate) const COOKIE_COUNT: &str = "tr.cookies.count";
pub(crate) const API_KEY: &str = "anthropic.api_key";
/// What IG keeps (PLAN-9 D3): the key of its API, the identifier, the password, and whether the
/// account is the demonstration one or the real one.
pub(crate) const IG_API_KEY: &str = "ig.apikey";
pub(crate) const IG_USERNAME: &str = "ig.username";
pub(crate) const IG_PASSWORD: &str = "ig.password";
pub(crate) const IG_ENVIRONMENT: &str = "ig.env";
/// The number of the account to read, when IG refuses the one it opens on.
pub(crate) const IG_ACCOUNT: &str = "ig.account";
const IG_KEYS: [&str; 5] = [
    IG_API_KEY,
    IG_USERNAME,
    IG_PASSWORD,
    IG_ENVIRONMENT,
    IG_ACCOUNT,
];
/// What BoursoBank keeps (PLAN-19 D5): the client number and the session, never the password.
pub(crate) const BOURSO_NUMBER: &str = "bourso.number";
const BOURSO_COOKIES: &str = "bourso.cookies";
const TR_COOKIES: &str = "tr.cookies";
/// Every key of Anthropic starts with this.
pub const API_KEY_PREFIX: &str = "sk-ant-";
// A Windows credential entry has a limited size.
const COOKIE_CHUNK_CHARS: usize = 1000;

/// Deliberately not `Debug`, so it cannot end up in a log.
pub struct Credentials {
    pub phone: String,
    pub pin: String,
}

pub fn save_credentials(phone: &str, pin: &str) -> Result<(), AppError> {
    write(PHONE, phone)?;
    write(PIN, pin)
}

pub fn load_credentials() -> Result<Option<Credentials>, AppError> {
    match (read(PHONE)?, read(PIN)?) {
        (Some(phone), Some(pin)) => Ok(Some(Credentials { phone, pin })),
        _ => Ok(None),
    }
}

/// An empty store erases the saved cookies.
pub fn save_cookies(store: &CookieStore) -> Result<(), AppError> {
    save_cookies_under(TR_COOKIES, store)
}

fn save_cookies_under(name: &str, store: &CookieStore) -> Result<(), AppError> {
    delete_cookies(name)?;
    if store.iter_any().next().is_none() {
        return Ok(());
    }
    let mut buffer = Vec::new();
    json::save_incl_expired_and_nonpersistent(store, &mut buffer)
        .map_err(|_| AppError::Secret("could not serialize the cookies".into()))?;
    let text = String::from_utf8(buffer)
        .map_err(|_| AppError::Secret("could not serialize the cookies".into()))?;
    let chunks = split_chunks(&text, COOKIE_CHUNK_CHARS);
    for (index, chunk) in chunks.iter().enumerate() {
        write(&chunk_entry(name, index), chunk)?;
    }
    // Written last: an interrupted save reads as "no cookies".
    write(&count_entry(name), &chunks.len().to_string())
}

pub fn load_cookies() -> Result<Option<CookieStore>, AppError> {
    load_cookies_under(TR_COOKIES)
}

fn load_cookies_under(name: &str) -> Result<Option<CookieStore>, AppError> {
    let Some(count) = cookie_count(name)? else {
        return Ok(None);
    };
    let mut chunks = Vec::with_capacity(count);
    for index in 0..count {
        let Some(chunk) = read(&chunk_entry(name, index))? else {
            return Ok(None);
        };
        chunks.push(chunk);
    }
    let text = chunks.concat();
    let store = json::load(text.as_bytes())
        .map_err(|_| AppError::Secret("the saved cookies are unreadable".into()))?;
    Ok(Some(store))
}

/// Erases the Trade Republic secrets. The API key of Anthropic is not one of them: logging out
/// of Trade Republic must not erase it.
pub fn clear_all() -> Result<(), AppError> {
    remove(PHONE)?;
    remove(PIN)?;
    delete_cookies(TR_COOKIES)
}

/// The identifiers of IG in the vault. Logging out of IG erases these and no other secret.
pub struct IgVault;

impl crate::ig::link::Vault for IgVault {
    fn save(
        &self,
        credentials: &crate::ig::Credentials,
        environment: crate::ig::Environment,
    ) -> Result<(), AppError> {
        write(IG_API_KEY, &credentials.api_key)?;
        write(IG_USERNAME, &credentials.identifier)?;
        write(IG_PASSWORD, &credentials.password)?;
        match &credentials.account {
            Some(account) => write(IG_ACCOUNT, account)?,
            None => {
                remove(IG_ACCOUNT)?;
            }
        }
        write(IG_ENVIRONMENT, environment.as_secret())
    }

    fn load(&self) -> Result<Option<(crate::ig::Credentials, crate::ig::Environment)>, AppError> {
        let (Some(api_key), Some(identifier), Some(password), Some(environment)) = (
            read(IG_API_KEY)?,
            read(IG_USERNAME)?,
            read(IG_PASSWORD)?,
            read(IG_ENVIRONMENT)?,
        ) else {
            return Ok(None);
        };
        let account = read(IG_ACCOUNT)?;
        Ok(
            crate::ig::Environment::of_secret(&environment).map(|environment| {
                (
                    crate::ig::Credentials {
                        api_key,
                        identifier,
                        password,
                        account,
                    },
                    environment,
                )
            }),
        )
    }

    fn clear(&self) -> Result<(), AppError> {
        for key in IG_KEYS {
            remove(key)?;
        }
        Ok(())
    }
}

/// The session of BoursoBank and its client number. Forgetting them erases these and no other.
pub struct BoursoVault;

impl crate::bourso::link::Vault for BoursoVault {
    fn save(&self, saved: &crate::bourso::link::Saved) -> Result<(), AppError> {
        write(BOURSO_NUMBER, &saved.number)?;
        match &saved.cookies {
            Some(cookies) => save_cookies_under(BOURSO_COOKIES, cookies),
            None => delete_cookies(BOURSO_COOKIES),
        }
    }

    fn load(&self) -> Result<Option<crate::bourso::link::Saved>, AppError> {
        let Some(number) = read(BOURSO_NUMBER)? else {
            return Ok(None);
        };
        Ok(Some(crate::bourso::link::Saved {
            number,
            cookies: load_cookies_under(BOURSO_COOKIES)?,
        }))
    }

    fn clear(&self) -> Result<(), AppError> {
        remove(BOURSO_NUMBER)?;
        delete_cookies(BOURSO_COOKIES)
    }
}

/// Saves the API key of Anthropic. It is never written anywhere else.
pub fn save_api_key(key: &str) -> Result<(), AppError> {
    write(API_KEY, key)
}

pub fn load_api_key() -> Result<Option<String>, AppError> {
    read(API_KEY)
}

pub fn delete_api_key() -> Result<(), AppError> {
    remove(API_KEY).map(|_| ())
}

/// The last 4 characters of a key: the only part of it that may reach the screen.
pub fn key_hint(key: &str) -> String {
    let characters: Vec<char> = key.chars().collect();
    characters[characters.len().saturating_sub(4)..]
        .iter()
        .collect()
}

fn split_chunks(text: &str, size: usize) -> Vec<String> {
    let characters: Vec<char> = text.chars().collect();
    characters
        .chunks(size)
        .map(|chunk| chunk.iter().collect())
        .collect()
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn cookie_entry(index: usize) -> String {
    chunk_entry(TR_COOKIES, index)
}

fn chunk_entry(name: &str, index: usize) -> String {
    format!("{name}.{index}")
}

fn count_entry(name: &str) -> String {
    format!("{name}.count")
}

fn cookie_count(name: &str) -> Result<Option<usize>, AppError> {
    Ok(read(&count_entry(name))?.and_then(|count| count.parse().ok()))
}

fn delete_cookies(name: &str) -> Result<(), AppError> {
    let count = cookie_count(name)?.unwrap_or(0);
    remove(&count_entry(name))?;
    let mut index = 0;
    // Also removes chunks left behind by an interrupted save.
    while remove(&chunk_entry(name, index))? || index < count {
        index += 1;
    }
    Ok(())
}

/// Development builds only: with `VIGIE_DATA_DIR`, the secrets are those of the trials, or those
/// of one trial alone when `VIGIE_ESSAI_COFFRE` names it: a new name is an empty vault. The
/// published version ignores both, and keeps the real vault.
fn service() -> String {
    #[cfg(debug_assertions)]
    {
        service_for(
            std::env::var_os("VIGIE_DATA_DIR").is_some(),
            std::env::var("VIGIE_ESSAI_COFFRE").ok().as_deref(),
        )
    }
    #[cfg(not(debug_assertions))]
    {
        SERVICE.to_owned()
    }
}

#[cfg(any(debug_assertions, test))]
fn service_for(trial: bool, name: Option<&str>) -> String {
    match name {
        _ if !trial => SERVICE.to_owned(),
        Some(name) if !name.is_empty() => format!("{TRIAL_SERVICE}-{name}"),
        _ => TRIAL_SERVICE.to_owned(),
    }
}

fn entry(name: &str) -> Result<Entry, AppError> {
    Entry::new(&service(), name).map_err(secret_error)
}

fn read_item(name: &str) -> Result<Option<String>, AppError> {
    match entry(name)?.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(error) => Err(secret_error(error)),
    }
}

fn write_item(name: &str, value: &str) -> Result<(), AppError> {
    entry(name)?.set_password(value).map_err(secret_error)
}

/// Returns whether the entry existed.
fn remove_item(name: &str) -> Result<bool, AppError> {
    match entry(name)?.delete_credential() {
        Ok(()) => Ok(true),
        Err(keyring::Error::NoEntry) => Ok(false),
        Err(error) => Err(secret_error(error)),
    }
}

// Windows: one entry per secret.
#[cfg(not(target_os = "macos"))]
use self::{read_item as read, remove_item as remove, write_item as write};

// macOS: all the secrets in a single entry (see `bundle`).
#[cfg(target_os = "macos")]
struct Keychain;

#[cfg(target_os = "macos")]
impl bundle::Vault for Keychain {
    fn get(&self, name: &str) -> Result<Option<String>, AppError> {
        read_item(name)
    }

    fn set(&self, name: &str, value: &str) -> Result<(), AppError> {
        write_item(name, value)
    }

    fn delete(&self, name: &str) -> Result<bool, AppError> {
        remove_item(name)
    }
}

#[cfg(target_os = "macos")]
static SECRETS: bundle::Bundled<Keychain> = bundle::Bundled::new(Keychain);

#[cfg(target_os = "macos")]
fn read(name: &str) -> Result<Option<String>, AppError> {
    SECRETS.read(name)
}

#[cfg(target_os = "macos")]
fn write(name: &str, value: &str) -> Result<(), AppError> {
    SECRETS.write(name, value)
}

/// Returns whether the secret existed.
#[cfg(target_os = "macos")]
fn remove(name: &str) -> Result<bool, AppError> {
    SECRETS.remove(name)
}

fn secret_error(error: keyring::Error) -> AppError {
    AppError::Secret(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_into_chunks_of_1000_characters_and_joins_back() {
        let text: String = "abé€;".chars().cycle().take(2500).collect();
        let chunks = split_chunks(&text, COOKIE_CHUNK_CHARS);
        let lengths: Vec<usize> = chunks.iter().map(|c| c.chars().count()).collect();
        assert_eq!(lengths, [1000, 1000, 500]);
        assert_eq!(chunks.concat(), text);
    }

    #[test]
    fn a_copy_of_the_data_has_its_own_vault() {
        // Neither reads nor writes any vault.
        assert_eq!(service_for(true, None), "mon-suivi-essai");
        assert_eq!(service_for(false, None), "mon-suivi");
        // A trial with a name shares nothing with the others; the real data keeps the real vault.
        assert_eq!(service_for(true, Some("neuf")), "mon-suivi-essai-neuf");
        assert_eq!(service_for(true, Some("")), "mon-suivi-essai");
        assert_eq!(service_for(false, Some("neuf")), "mon-suivi");
        assert_ne!(TRIAL_SERVICE, SERVICE);
    }

    #[test]
    fn the_keys_of_ig_follow_the_rule_and_are_not_those_of_the_others() {
        use crate::broker::{catalogue::IG_CONNECTION, secret_key, secret_owner};
        for key in IG_KEYS {
            assert_eq!(secret_owner(key), Some(IG_CONNECTION), "{key}");
        }
        assert_eq!(IG_API_KEY, secret_key(IG_CONNECTION, "apikey"));
        assert_eq!(IG_ENVIRONMENT, secret_key(IG_CONNECTION, "env"));
        for key in IG_KEYS {
            assert!(![PHONE, PIN, COOKIE_COUNT, API_KEY].contains(&key));
            assert!(!key.starts_with("tr."));
        }
    }

    #[test]
    fn the_keys_of_bourso_follow_the_rule_and_the_old_ones_did_not_move() {
        use crate::broker::{catalogue::BOURSOBANK_CONNECTION, secret_key, secret_owner};
        assert_eq!(BOURSO_NUMBER, secret_key(BOURSOBANK_CONNECTION, "number"));
        for key in [chunk_entry(BOURSO_COOKIES, 3), count_entry(BOURSO_COOKIES)] {
            assert_eq!(secret_owner(&key), Some(BOURSOBANK_CONNECTION), "{key}");
        }
        // The session of Trade Republic kept by the versions before is still found.
        assert_eq!(count_entry(TR_COOKIES), COOKIE_COUNT);
        assert_eq!(cookie_entry(0), "tr.cookies.0");
    }

    #[test]
    fn hints_with_the_last_four_characters_only() {
        assert_eq!(key_hint("abcdefgh"), "efgh");
        assert_eq!(key_hint("abc"), "abc");
        assert_eq!(key_hint(""), "");
    }

    #[test]
    fn splits_exact_multiples_without_an_empty_chunk() {
        let text = "x".repeat(2000);
        assert_eq!(split_chunks(&text, COOKIE_CHUNK_CHARS).len(), 2);
        assert!(split_chunks("", COOKIE_CHUNK_CHARS).is_empty());
    }
}
