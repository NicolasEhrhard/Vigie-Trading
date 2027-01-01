-- Version 18 (PLAN-19 lot 181): the categories the person chose for what leaves the bank.
--
-- Only CREATE TABLE. A choice is for every operation of the same merchant, those to come included.
CREATE TABLE bank_categories(
  merchant TEXT PRIMARY KEY,              -- the label without its figures, in capitals
  category TEXT                           -- NULL: not a spending
) WITHOUT ROWID;
