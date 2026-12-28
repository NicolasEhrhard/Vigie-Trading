-- Version 14 (PLAN-15 lot 147): every operation of a contract of life insurance since it was
-- opened, as its statement of situation lists them.
--
-- Only CREATE TABLE. A new statement replaces the operations of its contract (D4).

CREATE TABLE ins_operations(
  contract_id INTEGER NOT NULL REFERENCES ins_contracts(id),
  rank        INTEGER NOT NULL,           -- the oldest first
  day         TEXT NOT NULL,              -- 'YYYY-MM-DD'
  kind        TEXT NOT NULL CHECK (kind IN ('DEPOSIT','SWITCH','FEE')),
  label       TEXT NOT NULL,
  gross       REAL NOT NULL,              -- EUR
  PRIMARY KEY (contract_id, rank)
) WITHOUT ROWID;

-- What an operation moved, support by support.
CREATE TABLE ins_movements(
  contract_id    INTEGER NOT NULL,
  operation_rank INTEGER NOT NULL,
  rank           INTEGER NOT NULL,
  name           TEXT NOT NULL,
  isin           TEXT,
  amount         REAL NOT NULL,           -- EUR, negative when it leaves the support
  price          REAL,                    -- of one unit, EUR
  units          REAL,                    -- missing for a fund in euros
  day            TEXT NOT NULL,
  PRIMARY KEY (contract_id, operation_rank, rank),
  FOREIGN KEY (contract_id, operation_rank) REFERENCES ins_operations(contract_id, rank)
) WITHOUT ROWID;
