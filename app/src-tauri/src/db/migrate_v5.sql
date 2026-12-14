-- PLAN-5 § 3.1. Une donnée, une origine, deux dates : la période concernée et le moment
-- où Vigie l'a observée. Les instants sont en secondes UTC, les jours en 'YYYY-MM-DD'.

-- Ce qui était attendu, tel qu'observé. Une révision s'ajoute, rien n'est écrasé.
CREATE TABLE estimate_observations(
  id               INTEGER PRIMARY KEY,
  isin             TEXT NOT NULL,
  source           TEXT NOT NULL,
  symbol           TEXT NOT NULL DEFAULT '',
  period_end       TEXT NOT NULL,
  period_kind      TEXT NOT NULL DEFAULT 'QUARTER'
                   CHECK (period_kind IN ('QUARTER','HALF','YEAR')),
  event_day        TEXT,
  date_is_estimate INTEGER CHECK (date_is_estimate IN (0,1)),
  observed_at      INTEGER NOT NULL,   -- par Vigie ; pour un import, l'instant de l'import
  declared_at      INTEGER,            -- instant écrit dans un fichier importé
  declared_day     TEXT,               -- jour écrit sans heure
  published_at     INTEGER,
  currency         TEXT,
  basis            TEXT NOT NULL DEFAULT 'unknown'
                   CHECK (basis IN ('adjusted','gaap','unknown')),
  eps              REAL CHECK (eps IS NULL OR abs(eps) < 1e9),
  revenue          REAL CHECK (revenue IS NULL OR abs(revenue) < 1e16),
  origin           TEXT NOT NULL CHECK (origin IN ('FEED','MANUAL','IMPORT','PERSONAL')),
  hash             TEXT NOT NULL,
  CHECK (eps IS NOT NULL OR revenue IS NOT NULL),
  UNIQUE (isin, source, symbol, period_end, observed_at, hash)
);
CREATE INDEX ix_estimates ON estimate_observations(isin, period_end, observed_at DESC);

-- Ce qui a été publié, et ses retraitements ultérieurs.
CREATE TABLE reported_observations(
  id                       INTEGER PRIMARY KEY,
  isin                     TEXT NOT NULL,
  source                   TEXT NOT NULL,
  symbol                   TEXT NOT NULL DEFAULT '',
  period_end               TEXT NOT NULL,
  period_kind              TEXT NOT NULL DEFAULT 'QUARTER'
                           CHECK (period_kind IN ('QUARTER','HALF','YEAR')),
  effective_day            TEXT,       -- jour de l'annonce
  observed_at              INTEGER NOT NULL,
  declared_at              INTEGER,
  declared_day             TEXT,
  published_at             INTEGER,    -- instant de l'annonce s'il est connu
  currency                 TEXT,
  basis                    TEXT NOT NULL DEFAULT 'unknown'
                           CHECK (basis IN ('adjusted','gaap','unknown')),
  eps                      REAL CHECK (eps IS NULL OR abs(eps) < 1e9),
  revenue                  REAL CHECK (revenue IS NULL OR abs(revenue) < 1e16),
  -- Attendu rétrospectif fourni par la source, jamais mêlé aux observations.
  eps_estimate_history     REAL,
  revenue_estimate_history REAL,
  gross_margin             REAL CHECK (gross_margin IS NULL OR abs(gross_margin) <= 1000),
  operating_margin         REAL CHECK (operating_margin IS NULL OR abs(operating_margin) <= 1000),
  free_cash_flow           REAL,
  url                      TEXT,
  origin                   TEXT NOT NULL CHECK (origin IN ('FEED','MANUAL','IMPORT')),
  hash                     TEXT NOT NULL,
  UNIQUE (isin, source, symbol, period_end, observed_at, hash)
);
CREATE INDEX ix_reported ON reported_observations(isin, period_end, observed_at);

-- Perspectives de la direction pour une période à venir.
CREATE TABLE guidance_observations(
  id           INTEGER PRIMARY KEY,
  isin         TEXT NOT NULL,
  period_end   TEXT NOT NULL,          -- période visée
  period_kind  TEXT NOT NULL CHECK (period_kind IN ('QUARTER','HALF','YEAR')),
  metric       TEXT NOT NULL CHECK (metric IN ('eps','revenue','gross_margin','operating_margin')),
  low          REAL NOT NULL,
  high         REAL NOT NULL CHECK (high >= low),
  currency     TEXT,
  basis        TEXT NOT NULL DEFAULT 'unknown'
               CHECK (basis IN ('adjusted','gaap','unknown')),
  published_day TEXT NOT NULL,
  observed_at  INTEGER NOT NULL,
  url          TEXT,
  origin       TEXT NOT NULL CHECK (origin IN ('MANUAL','IMPORT'))
);
CREATE INDEX ix_guidance ON guidance_observations(isin, period_end);

CREATE TABLE scenario_sets(
  id            INTEGER PRIMARY KEY,
  isin          TEXT NOT NULL,
  revision      INTEGER NOT NULL CHECK (revision > 0),
  created_at    INTEGER NOT NULL,
  horizon       TEXT NOT NULL,         -- échéance
  currency      TEXT NOT NULL,
  exchange      TEXT NOT NULL,         -- place
  source        TEXT NOT NULL,
  symbol        TEXT NOT NULL,
  price         REAL NOT NULL CHECK (price > 0),
  price_ts      INTEGER NOT NULL,
  price_origin  TEXT NOT NULL CHECK (price_origin IN ('QUOTE','MANUAL')),
  note          TEXT,
  -- Le constat figé à l'échéance.
  outcome_day   TEXT,
  outcome_close REAL,
  UNIQUE (isin, revision)
);

CREATE TABLE scenario_cases(
  set_id         INTEGER NOT NULL REFERENCES scenario_sets(id) ON DELETE CASCADE,
  code           TEXT NOT NULL CHECK (code IN ('LOW','MID','HIGH')),
  price          REAL NOT NULL CHECK (price >= 0 AND price < 1e12),
  probability_bp INTEGER NOT NULL CHECK (probability_bp BETWEEN 0 AND 10000),
  reason         TEXT,
  eps            REAL CHECK (eps IS NULL OR eps > 0),
  multiple       REAL CHECK (multiple IS NULL OR multiple >= 0),
  PRIMARY KEY (set_id, code)
);

CREATE TABLE macro_observations(
  source       TEXT NOT NULL,
  series       TEXT NOT NULL,
  period       TEXT NOT NULL,          -- 'YYYY-MM-DD' ou 'YYYY-MM'
  observed_at  INTEGER NOT NULL,
  value        REAL NOT NULL,
  unit         TEXT NOT NULL,
  frequency    TEXT NOT NULL CHECK (frequency IN ('DAILY','MONTHLY')),
  status       TEXT,
  published_at INTEGER,
  PRIMARY KEY (source, series, period, observed_at)
) WITHOUT ROWID;
CREATE INDEX ix_macro ON macro_observations(series, period);

CREATE TABLE source_status(
  source       TEXT NOT NULL,
  dataset      TEXT NOT NULL,
  last_try     INTEGER NOT NULL,
  last_success INTEGER,
  next_try     INTEGER,
  code         TEXT NOT NULL,          -- 'OK', 'EMPTY', 'HTTP_403', 'INVALID'…
  etag         TEXT,
  PRIMARY KEY (source, dataset)
) WITHOUT ROWID;

CREATE TABLE macro_events(
  source      TEXT NOT NULL,
  uid         TEXT NOT NULL,
  kind        TEXT NOT NULL,
  zone        TEXT NOT NULL,
  title       TEXT NOT NULL,
  local_date  TEXT NOT NULL,
  timezone    TEXT,
  instant     INTEGER,
  precision   TEXT NOT NULL CHECK (precision IN ('DAY','TIME')),
  modified_at INTEGER NOT NULL,
  sequence    INTEGER NOT NULL DEFAULT 0,
  state       TEXT NOT NULL CHECK (state IN ('PLANNED','MOVED','CANCELLED')),
  url         TEXT,
  PRIMARY KEY (source, uid)
) WITHOUT ROWID;

CREATE TABLE fund_snapshots(
  id            INTEGER PRIMARY KEY,
  fund_isin     TEXT NOT NULL,
  source        TEXT NOT NULL,
  as_of         TEXT,                  -- NULL : date inconnue, aperçu indicatif seulement
  imported_at   INTEGER NOT NULL,
  hash          TEXT NOT NULL,
  exposure_kind TEXT NOT NULL CHECK (exposure_kind IN ('PHYSICAL','INDEX','COLLATERAL')),
  currency      TEXT,
  coverage      REAL NOT NULL CHECK (coverage BETWEEN 0 AND 1.001),
  UNIQUE (fund_isin, source, hash)
);

CREATE TABLE fund_components(
  snapshot_id INTEGER NOT NULL REFERENCES fund_snapshots(id) ON DELETE CASCADE,
  line        INTEGER NOT NULL,
  isin        TEXT,
  issuer_id   TEXT,
  name        TEXT NOT NULL,
  weight      REAL NOT NULL CHECK (weight BETWEEN 0 AND 1.001),
  nature      TEXT NOT NULL
              CHECK (nature IN ('EQUITY','BOND','CASH','DERIVATIVE','FUND','OTHER')),
  sector      TEXT,
  match_state TEXT NOT NULL CHECK (match_state IN ('ISIN','NONE','AMBIGUOUS')),
  PRIMARY KEY (snapshot_id, line)
) WITHOUT ROWID;
