//! macOS asks for a permission per item of the keychain, and again after each update of an
//! application not signed with an Apple certificate. All the secrets are therefore kept in a
//! single item, read once per launch.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use super::{cookie_entry, API_KEY, COOKIE_COUNT, PHONE, PIN};
use crate::error::AppError;

const BUNDLE: &str = "secrets";

type Values = BTreeMap<String, String>;

pub trait Vault {
    fn get(&self, name: &str) -> Result<Option<String>, AppError>;
    fn set(&self, name: &str, value: &str) -> Result<(), AppError>;
    /// Returns whether the item existed.
    fn delete(&self, name: &str) -> Result<bool, AppError>;
}

/// Several secrets in one item of a vault.
pub struct Bundled<V> {
    vault: V,
    /// `None` until the item has been read: a refused permission is asked again.
    cache: Mutex<Option<Values>>,
}

impl<V: Vault> Bundled<V> {
    pub const fn new(vault: V) -> Self {
        Self {
            vault,
            cache: Mutex::new(None),
        }
    }

    pub fn read(&self, name: &str) -> Result<Option<String>, AppError> {
        self.with_values(|values| Ok(values.get(name).cloned()))
    }

    pub fn write(&self, name: &str, value: &str) -> Result<(), AppError> {
        self.with_values(|values| {
            if values.get(name).is_some_and(|old| old == value) {
                return Ok(());
            }
            let mut changed = values.clone();
            changed.insert(name.to_string(), value.to_string());
            self.store(&changed)?;
            *values = changed;
            Ok(())
        })
    }

    /// Returns whether the secret existed.
    pub fn remove(&self, name: &str) -> Result<bool, AppError> {
        self.with_values(|values| {
            // An item of the former layout that could not be deleted must not outlive a logout.
            let _ = self.vault.delete(name);
            if !values.contains_key(name) {
                return Ok(false);
            }
            let mut changed = values.clone();
            changed.remove(name);
            self.store(&changed)?;
            *values = changed;
            Ok(true)
        })
    }

    fn with_values<T>(
        &self,
        action: impl FnOnce(&mut Values) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        let values = match cache.take() {
            Some(values) => values,
            None => self.load()?,
        };
        action(cache.insert(values))
    }

    fn load(&self) -> Result<Values, AppError> {
        let Some(text) = self.vault.get(BUNDLE)? else {
            return self.migrate();
        };
        // An unreadable item is replaced at the next save: the codes are typed again.
        Ok(serde_json::from_str(&text).unwrap_or_else(|_| {
            tracing::warn!("the saved secrets are unreadable");
            Values::new()
        }))
    }

    fn store(&self, values: &Values) -> Result<(), AppError> {
        let text = serde_json::to_string(values)
            .map_err(|_| AppError::Secret("could not serialize the secrets".into()))?;
        self.vault.set(BUNDLE, &text)
    }

    /// Gathers the items of the former layout, one per secret. They are deleted only once the
    /// single item is saved, so a refused permission loses nothing.
    fn migrate(&self) -> Result<Values, AppError> {
        let mut values = Values::new();
        for name in [PHONE, PIN, API_KEY, COOKIE_COUNT] {
            if let Some(value) = self.vault.get(name)? {
                values.insert(name.to_string(), value);
            }
        }
        let count: usize = values
            .get(COOKIE_COUNT)
            .and_then(|count| count.parse().ok())
            .unwrap_or(0);
        for index in 0..count {
            let name = cookie_entry(index);
            if let Some(value) = self.vault.get(&name)? {
                values.insert(name, value);
            }
        }
        // Saved even when empty: the former items are never read again.
        self.store(&values)?;
        for name in [PHONE, PIN, API_KEY, COOKIE_COUNT] {
            self.discard(name);
        }
        let mut index = 0;
        while self.discard(&cookie_entry(index)) || index < count {
            index += 1;
        }
        Ok(values)
    }

    fn discard(&self, name: &str) -> bool {
        self.vault.delete(name).unwrap_or_else(|error| {
            tracing::warn!(%error, "could not delete a former secret");
            false
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    #[derive(Default)]
    struct Fake {
        items: RefCell<Values>,
        reads: Cell<usize>,
        refused: Cell<bool>,
    }

    impl Vault for &Fake {
        fn get(&self, name: &str) -> Result<Option<String>, AppError> {
            let value = self.items.borrow().get(name).cloned();
            // Only an existing item asks for a permission.
            if value.is_some() {
                if self.refused.get() {
                    return Err(AppError::Secret("refused".into()));
                }
                self.reads.set(self.reads.get() + 1);
            }
            Ok(value)
        }

        fn set(&self, name: &str, value: &str) -> Result<(), AppError> {
            self.items.borrow_mut().insert(name.into(), value.into());
            Ok(())
        }

        fn delete(&self, name: &str) -> Result<bool, AppError> {
            Ok(self.items.borrow_mut().remove(name).is_some())
        }
    }

    fn former_layout() -> Fake {
        let fake = Fake::default();
        for (name, value) in [
            (PHONE, "phone"),
            (PIN, "pin"),
            (API_KEY, "key"),
            (COOKIE_COUNT, "2"),
            ("tr.cookies.0", "first"),
            ("tr.cookies.1", "second"),
            // Left behind by an interrupted save.
            ("tr.cookies.2", "stray"),
        ] {
            (&fake).set(name, value).unwrap();
        }
        fake
    }

    fn names(fake: &Fake) -> Vec<String> {
        fake.items.borrow().keys().cloned().collect()
    }

    #[test]
    fn gathers_the_former_items_into_one() {
        let fake = former_layout();
        let secrets = Bundled::new(&fake);
        assert_eq!(secrets.read(PIN).unwrap().as_deref(), Some("pin"));
        assert_eq!(
            secrets.read("tr.cookies.1").unwrap().as_deref(),
            Some("second")
        );
        assert_eq!(names(&fake), [BUNDLE]);
    }

    #[test]
    fn reads_the_single_item_once() {
        let fake = former_layout();
        Bundled::new(&fake).read(PIN).unwrap();
        fake.reads.set(0);
        let secrets = Bundled::new(&fake);
        for name in [PHONE, PIN, API_KEY, COOKIE_COUNT, "tr.cookies.0"] {
            assert!(secrets.read(name).unwrap().is_some());
        }
        assert_eq!(fake.reads.get(), 1);
    }

    #[test]
    fn loses_nothing_when_the_permission_is_refused() {
        let fake = former_layout();
        let before = names(&fake);
        let secrets = Bundled::new(&fake);
        fake.refused.set(true);
        assert!(secrets.read(PIN).is_err());
        assert!(secrets.write(PIN, "other").is_err());
        assert_eq!(names(&fake), before);
        fake.refused.set(false);
        assert_eq!(secrets.read(PIN).unwrap().as_deref(), Some("pin"));
    }

    #[test]
    fn saves_and_removes_in_the_single_item() {
        let fake = Fake::default();
        let secrets = Bundled::new(&fake);
        secrets.write(PIN, "pin").unwrap();
        secrets.write(API_KEY, "key").unwrap();
        assert!(secrets.remove(PIN).unwrap());
        assert!(!secrets.remove(PIN).unwrap());
        let reloaded = Bundled::new(&fake);
        assert_eq!(reloaded.read(PIN).unwrap(), None);
        assert_eq!(reloaded.read(API_KEY).unwrap().as_deref(), Some("key"));
        assert_eq!(names(&fake), [BUNDLE]);
    }
}
