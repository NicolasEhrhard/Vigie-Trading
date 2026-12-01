CREATE TABLE settings(
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE accounts(
  id    TEXT PRIMARY KEY,          -- TR securities account number; 'CRYPTO' for the crypto bucket
  kind  TEXT NOT NULL CHECK (kind IN ('PEA','CTO','CRYPTO')),
  label TEXT NOT NULL
);

CREATE TABLE instruments(
  isin         TEXT PRIMARY KEY,
  name         TEXT NOT NULL,
  kind         TEXT NOT NULL CHECK (kind IN ('STOCK','ETF','CRYPTO','OTHER')),
  tr_exchange  TEXT,               -- exchange id used for the TR ticker, e.g. 'LSX'
  tr_symbol    TEXT,
  pea_eligible INTEGER,            -- 1, 0, or NULL when unknown
  updated_at   INTEGER NOT NULL    -- unix seconds UTC
);

CREATE TABLE chart_sources(
  isin      TEXT NOT NULL REFERENCES instruments(isin),
  source    TEXT NOT NULL CHECK (source IN ('YAHOO','BINANCE')),
  symbol    TEXT NOT NULL,
  exch_code TEXT,
  label     TEXT NOT NULL,
  currency  TEXT,
  rank      INTEGER NOT NULL,
  PRIMARY KEY (isin, source, symbol)
);

CREATE TABLE chart_choice(
  isin   TEXT PRIMARY KEY REFERENCES instruments(isin),
  source TEXT NOT NULL,
  symbol TEXT NOT NULL
);

CREATE TABLE candles(
  source   TEXT NOT NULL,
  symbol   TEXT NOT NULL,
  interval TEXT NOT NULL CHECK (interval IN ('1m','5m','15m','1h','1d')),
  ts       INTEGER NOT NULL,       -- candle open time, unix seconds UTC
  o REAL NOT NULL, h REAL NOT NULL, l REAL NOT NULL, c REAL NOT NULL, v REAL NOT NULL,
  PRIMARY KEY (source, symbol, interval, ts)
) WITHOUT ROWID;

CREATE TABLE candle_fetch(
  source     TEXT NOT NULL,
  symbol     TEXT NOT NULL,
  interval   TEXT NOT NULL,
  fetched_at INTEGER NOT NULL,
  PRIMARY KEY (source, symbol, interval)
);

CREATE TABLE watchlist(
  isin     TEXT PRIMARY KEY,
  position INTEGER NOT NULL
);

CREATE TABLE transactions(
  id         TEXT PRIMARY KEY,     -- TR transaction id
  account_id TEXT NOT NULL REFERENCES accounts(id),
  ts         INTEGER NOT NULL,     -- unix seconds UTC
  kind       TEXT NOT NULL CHECK (kind IN ('BUY','SELL','DIVIDEND','IGNORE')),
  tr_type    TEXT NOT NULL,        -- raw TR type, kept for audit
  isin       TEXT,
  shares     REAL,
  price      REAL,
  amount     REAL NOT NULL,        -- always positive, in EUR (see § 6.1)
  fee        REAL NOT NULL DEFAULT 0,
  tax        REAL NOT NULL DEFAULT 0,
  raw        TEXT NOT NULL         -- original row as JSON
);
CREATE INDEX ix_transactions_isin ON transactions(isin, ts);

CREATE TABLE tr_daily_close(
  isin  TEXT NOT NULL,
  day   TEXT NOT NULL,             -- 'YYYY-MM-DD', Paris calendar day
  close REAL NOT NULL,             -- EUR, TR price
  PRIMARY KEY (isin, day)
) WITHOUT ROWID;

CREATE TABLE tr_positions(
  account_id TEXT NOT NULL REFERENCES accounts(id),
  isin       TEXT NOT NULL,
  qty        REAL NOT NULL,
  synced_at  INTEGER NOT NULL,
  PRIMARY KEY (account_id, isin)
);

CREATE TABLE alerts(
  id           INTEGER PRIMARY KEY,
  isin         TEXT NOT NULL,
  direction    TEXT NOT NULL CHECK (direction IN ('ABOVE','BELOW')),
  price        REAL NOT NULL,
  created_at   INTEGER NOT NULL,
  triggered_at INTEGER
);

CREATE TABLE app_errors(
  id      INTEGER PRIMARY KEY,
  ts      INTEGER NOT NULL,
  source  TEXT NOT NULL CHECK (source IN ('TRADE_REPUBLIC','YAHOO','BINANCE','OPENFIGI','APP')),
  topic   TEXT NOT NULL,           -- e.g. 'ticker', 'aggregateHistoryLight', 'export'
  message TEXT NOT NULL
);
