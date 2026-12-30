-- Version 16 (PLAN-17 lots 163 bis and 164): what the trial of a position needs of a market that
-- is not held, and the days of crisis the person changed.
--
-- Two columns added, empty until the next reading, and one new table. No row is changed.

ALTER TABLE lev_market_rules ADD COLUMN contract_size REAL;
ALTER TABLE lev_market_rules ADD COLUMN currency TEXT;

-- One line per move changed; the others keep the one Vigie starts from.
CREATE TABLE lev_crises(
  crisis TEXT NOT NULL,                   -- CRASH, OIL, CURRENCY or REBOUND
  family TEXT NOT NULL,                   -- INDEX, SHARE, COMMODITY, CURRENCY or OTHER
  move   REAL NOT NULL CHECK (move > -100 AND move <= 100),  -- percent
  PRIMARY KEY (crisis, family)
) WITHOUT ROWID;
