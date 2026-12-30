-- Version 15 (PLAN-17 lot 163): what the margin page keeps. The limits and the plan of defence
-- are the person's own; the rules of a market are what the broker asks, read once a day.
--
-- Only CREATE TABLE. No row of another table is read or changed.

-- One line per limit set; a limit that is not set has none.
CREATE TABLE lev_limits(
  account_id TEXT NOT NULL REFERENCES lev_accounts(id),
  kind       TEXT NOT NULL CHECK (kind IN ('MARGIN','ALL_STOPS','ONE_STOP','MOVEMENT')),
  value      REAL NOT NULL CHECK (value > 0 AND value <= 100),  -- percent
  PRIMARY KEY (account_id, kind)
) WITHOUT ROWID;

-- What the person decided to do when the margin reaches a part of the capital.
CREATE TABLE lev_defence(
  account_id TEXT NOT NULL REFERENCES lev_accounts(id),
  tier       INTEGER NOT NULL,            -- percent of the capital: 75, 90 or 100
  text       TEXT NOT NULL,
  PRIMARY KEY (account_id, tier)
) WITHOUT ROWID;

CREATE TABLE lev_market_rules(
  epic     TEXT PRIMARY KEY REFERENCES lev_instruments(epic),
  bands    TEXT NOT NULL,                 -- JSON: [[from, to or null, percent], ...]
  min_size REAL,
  read_at  INTEGER NOT NULL
);
