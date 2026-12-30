//! A broker that does not exist, compiled in the tests only (PLAN-7 lot 87).
//!
//! It is the proof of the contract: declaring this connector took a variant in `broker/mod.rs`,
//! this file and a line of the catalogue, and nothing in `sync/`, `domain/` or `views/`. Its
//! data are written here and are all fictitious.

use chrono::NaiveDate;

use super::catalogue::Entry;
use super::model::{
    AccountKind, AccountsRead, BrokerAccount, BrokerOperation, BrokerPosition, Holdings,
    InstrumentRef, KnownAccount, Nature, OperationsRead,
};
use super::{AccessKind, Capabilities, Family};
use crate::domain::classify::{Flow, Kind};
use crate::error::AppError;

pub const FICTIF: &str = "FICTIF";
/// The identifier of its connection in the tests.
pub const CONNECTION: &str = "fic";
/// A cash account and a leveraged one.
pub const CASH_ACCOUNT: &str = "F-CASH";
pub const LEVERAGED_ACCOUNT: &str = "F-LEV";
pub const CASH_ISIN: &str = "XX00000000F1";
pub const LEVERAGED_ISIN: &str = "XX00000000F2";

pub const CAPABILITIES: Capabilities = Capabilities {
    access: AccessKind::FileImport,
    families: &[Family::Cash, Family::Leveraged],
    live_prices: false,
    tax_document: false,
    watchlist: false,
};

pub const ENTRY: Entry = Entry {
    code: FICTIF,
    name: "Courtier fictif",
    country: "FR",
    access: CAPABILITIES.access,
    families: CAPABILITIES.families,
    error_source: "FICTIF",
    colour: "#8844aa",
    close_out: None,
};

#[derive(Clone, Copy, Default)]
pub struct Fictif;

impl Fictif {
    pub async fn accounts(&self) -> Result<AccountsRead, AppError> {
        let account = |id: &str, family, label: &str| BrokerAccount {
            external_id: id.into(),
            kind: AccountKind::Cto,
            family,
            currency: "EUR".into(),
            label: label.into(),
        };
        Ok(AccountsRead {
            accounts: vec![
                account(CASH_ACCOUNT, Family::Cash, "Fictif comptant"),
                account(LEVERAGED_ACCOUNT, Family::Leveraged, "Fictif levier"),
            ],
            unknown: Vec::new(),
        })
    }

    pub async fn positions(&self, account: &KnownAccount) -> Result<Holdings, AppError> {
        let (isin, quantity) = match account.external_id.as_str() {
            CASH_ACCOUNT => (CASH_ISIN, 2.0),
            LEVERAGED_ACCOUNT => (LEVERAGED_ISIN, 5.0),
            _ => return Ok(Holdings::default()),
        };
        Ok(Holdings {
            covers: vec![account.external_id.clone()],
            positions: vec![BrokerPosition {
                account: account.external_id.clone(),
                quantity,
                instrument: instrument(isin, Some("Titre fictif")),
            }],
        })
    }

    pub async fn operations(
        &self,
        accounts: &[KnownAccount],
        _from: NaiveDate,
        _to: NaiveDate,
    ) -> Result<OperationsRead, AppError> {
        let wanted = |id: &str| accounts.iter().any(|account| account.external_id == id);
        let buy = |account: &str, isin: &str, quantity: f64| BrokerOperation {
            id: format!("{account}-buy"),
            account: account.into(),
            ts: 1_700_000_000,
            kind: Kind::Buy,
            flow: Flow::None,
            broker_type: "ACHAT".into(),
            instrument: Some(instrument(isin, None)),
            quantity: Some(quantity),
            price: Some(100.0),
            amount: quantity * 100.0,
            fee: 1.0,
            tax: 0.0,
            raw: "{}".into(),
        };
        let interest = BrokerOperation {
            id: format!("{CASH_ACCOUNT}-interest"),
            account: CASH_ACCOUNT.into(),
            ts: 1_700_100_000,
            kind: Kind::Ignore,
            flow: Flow::Interest,
            broker_type: "INTERETS".into(),
            instrument: None,
            quantity: None,
            price: None,
            amount: 1.5,
            fee: 0.0,
            tax: 0.5,
            raw: "{}".into(),
        };
        let mut read = OperationsRead::default();
        if wanted(CASH_ACCOUNT) {
            read.operations.push(buy(CASH_ACCOUNT, CASH_ISIN, 2.0));
            read.operations.push(interest);
        }
        if wanted(LEVERAGED_ACCOUNT) {
            read.operations
                .push(buy(LEVERAGED_ACCOUNT, LEVERAGED_ISIN, 5.0));
        }
        Ok(read)
    }
}

fn instrument(isin: &str, name: Option<&str>) -> InstrumentRef {
    InstrumentRef {
        isin: Some(isin.into()),
        code: isin.into(),
        name: name.unwrap_or_default().into(),
        nature: Nature::Stock,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::broker::{account_id, catalogue, Access, Connector};
    use crate::db::{connections, repo, Db};
    use crate::sync::{store_holdings, store_operations};

    const NOW: i64 = 1_797_339_600;

    #[test]
    fn is_declared_in_the_catalogue_and_found_by_its_code() {
        let entry = catalogue::find(FICTIF).unwrap();
        assert_eq!(entry.name, "Courtier fictif");
        assert!(catalogue::error_source_known(entry.error_source));
        let connector = Connector::of_broker(FICTIF).unwrap();
        assert_eq!(connector, Connector::Fictif);
        assert_eq!(connector.broker(), FICTIF);
        assert_eq!(
            connector.capabilities().families,
            [Family::Cash, Family::Leveraged]
        );
    }

    /// Reads the fictitious broker through the contract and writes it as the synchronisation
    /// does, then reads what the calculations read.
    #[tokio::test]
    async fn is_synchronised_and_the_calculations_see_its_cash_account_only() {
        let db = Db::open_in_memory().unwrap();
        db.call(|conn| {
            conn.execute(
                "INSERT INTO connections(id, broker, label, environment)
                 VALUES(?1, ?2, 'Fictif', 'DEMO')",
                [CONNECTION, FICTIF],
            )?;
            Ok(())
        })
        .await
        .unwrap();

        let access = Access::Fictif(Fictif);
        assert_eq!(access.connector(), Connector::Fictif);
        let read = access.accounts().await.unwrap();
        let accounts = read.accounts.clone();
        db.call(move |conn| {
            for account in &accounts {
                repo::account_save(conn, CONNECTION, account)?;
            }
            Ok(())
        })
        .await
        .unwrap();

        let known: Vec<KnownAccount> = db
            .call(|conn| repo::accounts_of(conn, CONNECTION))
            .await
            .unwrap()
            .into_iter()
            .map(|(external_id, kind)| KnownAccount {
                external_id,
                kind: AccountKind::of(&kind).unwrap(),
            })
            .collect();
        assert_eq!(known.len(), 2);
        for account in &known {
            let holdings = access.positions(account).await.unwrap();
            store_holdings(&db, CONNECTION, holdings, NOW, &crate::sync::silent())
                .await
                .unwrap();
        }
        let day = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
        let operations = access
            .operations(&known, day, day)
            .await
            .unwrap()
            .operations;
        assert_eq!(operations.len(), 3);
        store_operations(
            &db,
            CONNECTION,
            FICTIF,
            operations,
            NOW,
            &crate::sync::silent(),
        )
        .await
        .unwrap();

        let cash = account_id(CONNECTION, CASH_ACCOUNT);
        let leveraged = account_id(CONNECTION, LEVERAGED_ACCOUNT);
        assert_eq!(cash, "fic:F-CASH");
        let (stored, held, movements, charges, tax, rows, connection_rows) = db
            .call(|conn| {
                let stored: Vec<(String, String, String)> = conn
                    .prepare("SELECT id, family, connection_id FROM accounts WHERE connection_id = 'fic' ORDER BY id")?
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                    .collect::<Result<_, _>>()?;
                let rows: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM transactions WHERE connection_id = 'fic'",
                    [],
                    |r| r.get(0),
                )?;
                Ok((
                    stored,
                    repo::held(conn, &repo::Whose::Every)?,
                    repo::movements(conn, &repo::Whose::Every)?,
                    repo::charges(conn, &repo::Whose::Every)?,
                    repo::tax_operations(conn, &repo::Whose::Every)?,
                    rows,
                    connections::list(conn)?,
                ))
            })
            .await
            .unwrap();
        // Both accounts and all three operations are in the base, under their connection...
        assert_eq!(
            stored,
            [
                (cash.clone(), "CASH".to_owned(), "fic".to_owned()),
                (leveraged.clone(), "LEVERAGED".to_owned(), "fic".to_owned()),
            ]
        );
        assert_eq!(rows, 3);
        // ... and the calculations read the cash account alone.
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].account_id, cash);
        assert_eq!(movements.len(), 1);
        assert_eq!(movements[0].0, cash);
        assert_eq!(charges.len(), 2);
        assert_eq!(tax.len(), 2);

        // The synchronisation stamped its own connection, not the one of Trade Republic.
        let stamp = |id: &str| {
            connection_rows
                .iter()
                .find(|row| row.id == id)
                .map(|row| row.last_sync_at)
        };
        assert_eq!(stamp(CONNECTION), Some(Some(NOW)));
        assert_eq!(stamp("tr"), Some(None));
    }
}
