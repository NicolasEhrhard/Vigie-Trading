-- Version 6 (PLAN-5 § 3.2): the user's convictions, their checks and their reviews.
CREATE TABLE conviction_versions(
  id            INTEGER PRIMARY KEY,
  isin          TEXT NOT NULL,
  revision      INTEGER NOT NULL,
  created_at    INTEGER NOT NULL,
  validated_at  INTEGER,               -- NULL : brouillon ; renseigné : version immuable
  horizon       TEXT NOT NULL,
  thesis        TEXT NOT NULL,
  counter       TEXT NOT NULL,
  falsifier     TEXT NOT NULL,
  notes         TEXT,
  change_reason TEXT,
  next_review   TEXT,
  scenario_id   INTEGER REFERENCES scenario_sets(id) ON DELETE SET NULL,
  UNIQUE (isin, revision)
);

CREATE TABLE conviction_checks(
  id         INTEGER PRIMARY KEY,
  version_id INTEGER NOT NULL REFERENCES conviction_versions(id) ON DELETE CASCADE,
  key        TEXT NOT NULL,            -- stable d'une version à l'autre
  position   INTEGER NOT NULL,
  text       TEXT NOT NULL,
  metric     TEXT CHECK (metric IN ('EPS','REVENUE','GROSS_MARGIN','OPERATING_MARGIN')),
  unit       TEXT,
  threshold  REAL,
  direction  TEXT CHECK (direction IN ('BELOW','ABOVE')),  -- ce qui contredit
  periods    INTEGER CHECK (periods BETWEEN 1 AND 8),
  source     TEXT,
  UNIQUE (version_id, key)
);

CREATE TABLE conviction_reviews(
  id           INTEGER PRIMARY KEY,
  check_id     INTEGER NOT NULL REFERENCES conviction_checks(id) ON DELETE CASCADE,
  created_at   INTEGER NOT NULL,
  state        TEXT NOT NULL
               CHECK (state IN ('CONFIRMED','WATCH','CONTRADICTED','INSUFFICIENT')),
  observed_day TEXT,
  observation  TEXT NOT NULL,          -- les faits, copiés : le cache peut tourner
  reason       TEXT
);
CREATE INDEX ix_reviews ON conviction_reviews(check_id, created_at);
