-- Version 9 (PLAN-7 § 3): foundations for several brokers. Nothing visible changes.
--
-- Only ADD COLUMN, RENAME COLUMN and RENAME TO touch the tables other tables point to (D9):
-- rebuilding `accounts` would break `transactions` and `broker_positions` inside the
-- transaction, with foreign keys on. `app_errors` points to nothing and is rebuilt.
--
-- SQLite refuses a column added with REFERENCES and a default other than NULL while foreign
-- keys are on. `connection_id` is therefore a plain column here; the link to `connections` is
-- checked by a test and written by the code (see docs/blocages.md).

-- A connection is one instance of a broker. The one that exists since the first version is
-- Trade Republic, under the identifier `tr` (secrets `tr.phone`, `tr.pin`, `tr.cookies.*`).
CREATE TABLE connections(
  id           TEXT PRIMARY KEY,
  broker       TEXT NOT NULL,            -- code of the catalogue, checked in Rust (D4)
  label        TEXT NOT NULL,
  environment  TEXT NOT NULL CHECK (environment IN ('LIVE','DEMO')),
  colour       TEXT,
  created_at   INTEGER,                  -- unix seconds UTC
  last_sync_at INTEGER,
  data_as_of   INTEGER
);

INSERT INTO connections(id, broker, label, environment, colour, created_at, last_sync_at, data_as_of)
VALUES('tr', 'TRADE_REPUBLIC', 'Trade Republic', 'LIVE', NULL, CAST(strftime('%s', 'now') AS INTEGER),
       (SELECT MAX(synced_at) FROM tr_positions), (SELECT MAX(synced_at) FROM tr_positions));

ALTER TABLE accounts ADD COLUMN connection_id TEXT NOT NULL DEFAULT 'tr';
ALTER TABLE accounts ADD COLUMN external_id TEXT;
ALTER TABLE accounts ADD COLUMN family TEXT NOT NULL DEFAULT 'CASH' CHECK (family IN ('CASH','LEVERAGED'));
ALTER TABLE accounts ADD COLUMN currency TEXT NOT NULL DEFAULT 'EUR';
UPDATE accounts SET external_id = id;

-- What an operation is for Vigie, whatever the broker calls it (D6). The raw type is kept.
ALTER TABLE transactions RENAME COLUMN tr_type TO broker_type;
ALTER TABLE transactions ADD COLUMN flow TEXT NOT NULL DEFAULT 'NONE' CHECK (flow IN (
  'NONE','PEA_DEPOSIT','DEPOSIT','WITHDRAWAL','INTEREST','SHARES_IN','CARD','BONUS','OTHER'));
ALTER TABLE transactions ADD COLUMN connection_id TEXT NOT NULL DEFAULT 'tr';
-- Exactly what each type did before: `TRANSFER_IN` counts as a payment into the PEA,
-- `TRANSFER_INBOUND` does not, so they cannot share a value.
UPDATE transactions SET flow = CASE broker_type
  WHEN 'BUY' THEN 'NONE'
  WHEN 'SELL' THEN 'NONE'
  WHEN 'DIVIDEND' THEN 'NONE'
  WHEN 'FREE_RECEIPT' THEN 'SHARES_IN'
  WHEN 'TRANSFER_IN' THEN 'PEA_DEPOSIT'
  WHEN 'TRANSFER_INBOUND' THEN 'DEPOSIT'
  WHEN 'TRANSFER_INSTANT_INBOUND' THEN 'DEPOSIT'
  WHEN 'TRANSFER_OUT' THEN 'WITHDRAWAL'
  WHEN 'INTEREST_PAYMENT' THEN 'INTEREST'
  WHEN 'CARD_TRANSACTION' THEN 'CARD'
  WHEN 'GIFT' THEN 'BONUS'
  WHEN 'REFERRAL' THEN 'BONUS'
  ELSE 'OTHER' END;

ALTER TABLE tr_positions RENAME TO broker_positions;
ALTER TABLE broker_positions ADD COLUMN connection_id TEXT NOT NULL DEFAULT 'tr';

-- The code a broker uses for an instrument, tied to its sheet (D8). Trade Republic names the
-- crypto-currencies by symbol.
CREATE TABLE instrument_aliases(
  broker TEXT NOT NULL,
  code   TEXT NOT NULL,
  isin   TEXT NOT NULL,
  PRIMARY KEY (broker, code)
) WITHOUT ROWID;

INSERT OR IGNORE INTO instrument_aliases(broker, code, isin)
SELECT 'TRADE_REPUBLIC', tr_symbol, isin FROM instruments
WHERE kind = 'CRYPTO' AND tr_symbol IS NOT NULL AND tr_symbol <> ''
ORDER BY isin;

-- The source of an error is validated in Rust: a new broker needs no migration (D4).
CREATE TABLE app_errors_v9(
  id      INTEGER PRIMARY KEY,
  ts      INTEGER NOT NULL,
  source  TEXT NOT NULL,
  topic   TEXT NOT NULL,
  message TEXT NOT NULL
);
INSERT INTO app_errors_v9(id, ts, source, topic, message) SELECT id, ts, source, topic, message FROM app_errors;
DROP TABLE app_errors;
ALTER TABLE app_errors_v9 RENAME TO app_errors;
