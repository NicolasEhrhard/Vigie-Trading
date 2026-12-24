-- Version 12 (PLAN-12 § 3): the levels a leveraged position is closed at, the move of the day
-- of a market, and the candles read at the broker.
--
-- Only columns added, empty by default, and one new table. No row of a cash account is read or
-- changed.

ALTER TABLE lev_positions ADD COLUMN stop_level REAL;
ALTER TABLE lev_positions ADD COLUMN limit_level REAL;
ALTER TABLE lev_prices ADD COLUMN day_change REAL;  -- percent, as the broker says it

-- The candles of a market in one unit of the chart, completed at each read, never read again
-- whole: the broker counts the points it gives in a quota of the week.
CREATE TABLE lev_candles(
  epic TEXT NOT NULL,
  unit TEXT NOT NULL,                       -- '1m' … '1mo'
  t    INTEGER NOT NULL,                    -- unix seconds UTC
  o    REAL NOT NULL,
  h    REAL NOT NULL,
  l    REAL NOT NULL,
  c    REAL NOT NULL,
  v    REAL NOT NULL,
  PRIMARY KEY (epic, unit, t)
) WITHOUT ROWID;
