-- Version 10 (PLAN-9 § 3): a place for the accounts of a leveraged broker (IG).
--
-- Only CREATE TABLE. No table that exists is changed, rebuilt or renamed, and no row of one is
-- touched: `accounts.kind` only accepts PEA, CTO and CRYPTO, `broker_positions` only keeps a
-- quantity and `instruments` is keyed by ISIN, so a leveraged account has tables of its own.
-- The calculations of the cash accounts read none of them.
--
-- `connection_id` is the identifier of a row of `connections`, checked by the code (see the
-- same choice in version 9).

CREATE TABLE lev_accounts(
  id            TEXT PRIMARY KEY,         -- '<connection>:<id at the broker>'
  connection_id TEXT NOT NULL,
  external_id   TEXT NOT NULL,
  kind          TEXT NOT NULL CHECK (kind IN ('CFD','SPREADBET')),
  label         TEXT NOT NULL,
  currency      TEXT NOT NULL,
  UNIQUE (connection_id, external_id)
);

-- The figures of an account at one moment. One row per read, for the curve of the day.
CREATE TABLE lev_balances(
  account_id  TEXT NOT NULL REFERENCES lev_accounts(id),
  as_of       INTEGER NOT NULL,           -- unix seconds UTC
  balance     REAL NOT NULL,
  deposit     REAL NOT NULL,              -- the margin held by the open positions
  profit_loss REAL NOT NULL,              -- the running gain or loss, as the broker says it
  available   REAL NOT NULL,
  PRIMARY KEY (account_id, as_of)
) WITHOUT ROWID;

-- A market, named by the code the broker gives it. It never enters `instruments`.
CREATE TABLE lev_instruments(
  epic       TEXT PRIMARY KEY,
  name       TEXT NOT NULL,
  kind       TEXT,                        -- the type the broker gives (INDICES, SHARES...)
  currency   TEXT,
  updated_at INTEGER NOT NULL
);

-- The open positions: replaced whole at each read of the account.
CREATE TABLE lev_positions(
  account_id    TEXT NOT NULL REFERENCES lev_accounts(id),
  deal_id       TEXT NOT NULL,
  epic          TEXT NOT NULL REFERENCES lev_instruments(epic),
  direction     TEXT NOT NULL CHECK (direction IN ('BUY','SELL')),
  size          REAL NOT NULL,
  open_level    REAL NOT NULL,
  currency      TEXT NOT NULL,
  contract_size REAL NOT NULL DEFAULT 1,
  opened_at     INTEGER,
  PRIMARY KEY (account_id, deal_id)
) WITHOUT ROWID;

-- The last price read of a market.
CREATE TABLE lev_prices(
  epic   TEXT PRIMARY KEY REFERENCES lev_instruments(epic),
  bid    REAL,
  offer  REAL,
  status TEXT,
  as_of  INTEGER NOT NULL
);

-- The history of an account: closed positions, deposits, withdrawals, and what else the broker
-- lists. `flow` takes the values of `transactions.flow`; `epic` may be missing (the history
-- names the market, not its code).
CREATE TABLE lev_operations(
  id              TEXT PRIMARY KEY,       -- '<account>:<reference at the broker>'
  account_id      TEXT NOT NULL REFERENCES lev_accounts(id),
  ts              INTEGER NOT NULL,
  broker_type     TEXT NOT NULL,
  flow            TEXT NOT NULL CHECK (flow IN (
    'NONE','PEA_DEPOSIT','DEPOSIT','WITHDRAWAL','INTEREST','SHARES_IN','CARD','BONUS','OTHER')),
  instrument_name TEXT,
  epic            TEXT REFERENCES lev_instruments(epic),
  size            REAL,
  open_level      REAL,
  close_level     REAL,
  amount          REAL NOT NULL,          -- signed: a gain is positive, a loss negative
  currency        TEXT,
  raw             TEXT NOT NULL
);

CREATE INDEX lev_operations_by_account ON lev_operations(account_id, ts);
