-- Version 11 (PLAN-11 § 3): several brokers of cash accounts, one of them read from a file (XTB).
--
-- Three tables are added. `allocation_targets` is rebuilt to say whose accounts a target is for:
-- its key has to change, and no table points to it. `ai_analyses` says whose position
-- was told to Claude. No other table is touched: `accounts`,
-- `transactions` and `broker_positions` have had `connection_id` since version 9.

-- The daily closes, in euros, of what is held at a broker that gives no price. The closes of
-- Trade Republic stay alone in `tr_daily_close`.
CREATE TABLE market_daily_close(
  isin   TEXT NOT NULL,
  day    TEXT NOT NULL,                 -- 'YYYY-MM-DD', Paris calendar day
  close  REAL NOT NULL,                 -- EUR
  source TEXT NOT NULL,
  PRIMARY KEY (isin, day)
) WITHOUT ROWID;

-- The files read for a connection. Neither the file nor its name is kept.
CREATE TABLE file_imports(
  id            INTEGER PRIMARY KEY,
  connection_id TEXT NOT NULL,
  account_id    TEXT NOT NULL REFERENCES accounts(id),
  period_from   TEXT NOT NULL,          -- 'YYYY-MM-DD'
  period_to     TEXT NOT NULL,
  positions_at  INTEGER NOT NULL,       -- when its positions were true, unix seconds UTC
  imported_at   INTEGER NOT NULL,
  fingerprint   TEXT NOT NULL,          -- SHA-256 of the file
  added         INTEGER NOT NULL CHECK (added >= 0)
);
CREATE INDEX file_imports_by_account ON file_imports(account_id, period_to);

-- What is watched in the space of a broker whose own list Vigie cannot read.
CREATE TABLE local_watchlist(
  connection_id TEXT NOT NULL,
  isin          TEXT NOT NULL,
  position      INTEGER NOT NULL,
  PRIMARY KEY (connection_id, isin)
) WITHOUT ROWID;

CREATE TABLE allocation_targets_v11(
  connection_id TEXT NOT NULL,
  scope      TEXT NOT NULL CHECK (scope IN ('ALL','PEA','CTO','CRYPTO')),
  axis       TEXT NOT NULL CHECK (axis IN ('account','kind','sector','country')),
  revision   INTEGER NOT NULL CHECK (revision >= 1),
  label      TEXT NOT NULL CHECK (length(label) BETWEEN 1 AND 80),
  weight_bp  INTEGER NOT NULL CHECK (weight_bp BETWEEN 0 AND 10000),
  created_at INTEGER NOT NULL,
  PRIMARY KEY (connection_id, scope, axis, revision, label)
);
INSERT INTO allocation_targets_v11(connection_id, scope, axis, revision, label, weight_bp, created_at)
SELECT 'tr', scope, axis, revision, label, weight_bp, created_at FROM allocation_targets;
DROP TABLE allocation_targets;
ALTER TABLE allocation_targets_v11 RENAME TO allocation_targets;

-- The analyses and the briefs written so far are about Trade Republic.
ALTER TABLE ai_analyses ADD COLUMN connection_id TEXT NOT NULL DEFAULT 'tr';
