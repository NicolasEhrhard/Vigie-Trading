-- Version 17 (PLAN-19 lot 179): the bank accounts, kept apart from the investments (D2).
--
-- Only CREATE TABLE. Neither a name nor an IBAN is kept (D11); `account_id` is what the site of
-- the bank calls the account in its addresses.

-- The balance read, one line per day: the last reading of the day.
CREATE TABLE bank_balances(
  account_id TEXT NOT NULL,
  day        TEXT NOT NULL,               -- 'YYYY-MM-DD', in Paris
  balance    REAL NOT NULL,               -- EUR
  read_at    INTEGER NOT NULL,            -- unix seconds
  PRIMARY KEY (account_id, day)
) WITHOUT ROWID;

CREATE TABLE bank_operations(
  account_id TEXT NOT NULL,
  id         TEXT NOT NULL,               -- of the bank
  day        TEXT NOT NULL,               -- 'YYYY-MM-DD'
  amount     REAL NOT NULL,               -- EUR, negative when it leaves the account
  label      TEXT NOT NULL,
  category   TEXT,                        -- the one of the bank
  pending    INTEGER NOT NULL CHECK (pending IN (0, 1)),  -- authorised, not booked yet (D8)
  PRIMARY KEY (account_id, id)
) WITHOUT ROWID;
CREATE INDEX bank_operations_day ON bank_operations(account_id, day);
