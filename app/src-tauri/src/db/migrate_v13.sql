-- Version 13 (PLAN-14 § 6, D1): a place for the contracts of life insurance (Linxea).
--
-- Only CREATE TABLE. The export is a picture of the contract, not a list of operations: each file
-- is kept as a dated statement. No table that exists is changed, and the calculations of the
-- other brokers read none of these.

-- `number` only recognises the contract in the next file; the screens never show it whole.
CREATE TABLE ins_contracts(
  id            INTEGER PRIMARY KEY,
  connection_id TEXT NOT NULL,
  number        TEXT NOT NULL,
  product       TEXT NOT NULL,
  opened_on     TEXT,                     -- 'YYYY-MM-DD', typed by the person, may be missing
  UNIQUE (connection_id, number)
);

CREATE TABLE ins_statements(
  id          INTEGER PRIMARY KEY,
  contract_id INTEGER NOT NULL REFERENCES ins_contracts(id),
  day         TEXT NOT NULL,              -- 'YYYY-MM-DD', the latest quotation of the file
  imported_at INTEGER NOT NULL,
  UNIQUE (contract_id, day)
);

-- One row per line of the file, in its order: the same fund on two lines stays on two lines.
CREATE TABLE ins_lines(
  statement_id INTEGER NOT NULL REFERENCES ins_statements(id),
  rank         INTEGER NOT NULL,
  name         TEXT NOT NULL,
  isin         TEXT,                      -- missing when the file gives none that is valid
  kind         TEXT NOT NULL CHECK (kind IN ('FUND','REAL_ESTATE','EURO')),
  units        REAL,
  price        REAL,                      -- of one unit, EUR
  price_day    TEXT,
  amount       REAL NOT NULL,             -- EUR, as the file says it
  cost         REAL,                      -- average price paid for one unit, EUR
  PRIMARY KEY (statement_id, rank)
) WITHOUT ROWID;
