-- Base v8 figée de la photographie (PLAN-7 § 7.1 a). Schéma relevé le 2026-12-18 sur une base
-- vierge ouverte avec Vigie 0.10.0 (sqlite_master), puis données fictives écrites à la main.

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

CREATE TABLE tr_documents(
  isin       TEXT NOT NULL,
  topic      TEXT NOT NULL CHECK (topic IN ('instrument','stockDetails','neonNews')),
  json       TEXT NOT NULL,
  fetched_at INTEGER NOT NULL,     -- unix seconds UTC
  PRIMARY KEY (isin, topic)
) WITHOUT ROWID;

CREATE TABLE instrument_tags(
  isin   TEXT NOT NULL,
  type   TEXT NOT NULL,            -- TR tag type: 'sector', 'country', 'index', ...
  tag_id TEXT NOT NULL,
  name   TEXT NOT NULL,
  PRIMARY KEY (isin, type, tag_id)
) WITHOUT ROWID;

CREATE TABLE ai_analyses(
  id         INTEGER PRIMARY KEY,
  kind       TEXT NOT NULL CHECK (kind IN ('INSTRUMENT','BRIEF')),
  isin       TEXT,                 -- NULL for a brief
  day        TEXT NOT NULL,        -- 'YYYY-MM-DD', Paris day
  created_at INTEGER NOT NULL,
  model      TEXT NOT NULL,        -- model that answered
  text       TEXT NOT NULL,        -- BRIEF: Markdown subset with [n] marks; INSTRUMENT: JSON of the published analysis (§ 7.8)
  sources    TEXT NOT NULL,        -- JSON array of {title, url}
  truncated  INTEGER NOT NULL
);

CREATE INDEX ix_ai_analyses ON ai_analyses(kind, isin, created_at);

CREATE TABLE ai_usage(
  id            INTEGER PRIMARY KEY,
  ts            INTEGER NOT NULL,
  feature       TEXT NOT NULL CHECK (feature IN ('INSTRUMENT','BRIEF','ASSISTANT','TEST')),
  model         TEXT NOT NULL,
  input_tokens  INTEGER NOT NULL,  -- input + cache creation + cache read
  output_tokens INTEGER NOT NULL,
  web_searches  INTEGER NOT NULL,
  cost_usd      REAL               -- NULL when unknown
);

CREATE TABLE news_feeds(
  key        TEXT PRIMARY KEY,
  json       TEXT NOT NULL,        -- JSON array of {ts, title, source, url}
  fetched_at INTEGER NOT NULL      -- unix seconds UTC
) WITHOUT ROWID;

CREATE TABLE market_documents(
  source     TEXT NOT NULL,            -- 'YAHOO'
  symbol     TEXT NOT NULL,            -- symbole Yahoo
  topic      TEXT NOT NULL,            -- 'earnings', 'fund'
  json       TEXT NOT NULL,
  fetched_at INTEGER NOT NULL,         -- secondes Unix UTC
  PRIMARY KEY (source, symbol, topic)
) WITHOUT ROWID;

CREATE TABLE "alerts"(
  id                INTEGER PRIMARY KEY,
  isin              TEXT,              -- NULL : alerte sur tout le portefeuille
  kind              TEXT NOT NULL CHECK (kind IN (
                      'PRICE_ABOVE','PRICE_BELOW','DAY_MOVE','VS_PRU','DRAWDOWN',
                      'RSI','MA_CROSS','HIGH_52W','LOW_52W','VOLUME',
                      'PORTFOLIO_DAY','EARNINGS_SOON')),
  params            TEXT NOT NULL,     -- JSON, voir § 5.4
  rearm             INTEGER NOT NULL,  -- 1 : se réarme ; 0 : une seule fois
  armed             INTEGER NOT NULL,  -- 1 : peut se déclencher
  created_at        INTEGER NOT NULL,
  last_triggered_at INTEGER
);

CREATE TABLE alert_log(
  id       INTEGER PRIMARY KEY,
  alert_id INTEGER NOT NULL,           -- pas de clé étrangère : l'alerte peut être supprimée
  ts       INTEGER NOT NULL,
  isin     TEXT,
  message  TEXT NOT NULL
);

CREATE INDEX ix_alert_log ON alert_log(ts);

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

CREATE TABLE "app_errors"(
  id      INTEGER PRIMARY KEY,
  ts      INTEGER NOT NULL,
  source  TEXT NOT NULL CHECK (source IN ('TRADE_REPUBLIC','YAHOO','BINANCE','OPENFIGI','APP','ANTHROPIC','GOOGLE_NEWS','TREASURY','ECB')),
  topic   TEXT NOT NULL,
  message TEXT NOT NULL
);

CREATE TABLE allocation_targets(
  scope      TEXT NOT NULL CHECK (scope IN ('ALL','PEA','CTO','CRYPTO')),
  axis       TEXT NOT NULL CHECK (axis IN ('account','kind','sector','country')),
  revision   INTEGER NOT NULL CHECK (revision >= 1),
  label      TEXT NOT NULL CHECK (length(label) BETWEEN 1 AND 80),
  weight_bp  INTEGER NOT NULL CHECK (weight_bp BETWEEN 0 AND 10000),
  created_at INTEGER NOT NULL,
  PRIMARY KEY (scope, axis, revision, label)
);

CREATE TABLE fund_equivalents_user(
  id         INTEGER PRIMARY KEY,
  isin       TEXT NOT NULL,                 -- fonds détenu
  other_isin TEXT NOT NULL,
  name       TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 120),
  ter        REAL NOT NULL CHECK (ter >= 0 AND ter <= 5),
  as_of      TEXT,                          -- date de la donnée, si connue
  note       TEXT,
  created_at INTEGER NOT NULL,
  UNIQUE (isin, other_isin)
);


-- ====================================================================================
-- Données fictives de la photographie (PLAN-7 § 7.1). Aucune donnée personnelle :
-- ISIN inventés, numéros de compte inventés, montants inventés. « Aujourd'hui » est le
-- 15 décembre 2026. Rien n'est écrit par `repo` : tout est en INSERT, à la main.
-- ====================================================================================

INSERT INTO accounts(id, kind, label) VALUES
  ('FAKEPEA00001', 'PEA', 'PEA fictif'),
  ('FAKECTO00001', 'CTO', 'CTO fictif'),
  ('CRYPTO', 'CRYPTO', 'Crypto fictif');

INSERT INTO instruments(isin, name, kind, tr_exchange, tr_symbol, pea_eligible, updated_at) VALUES
  ('XX0000000001', 'Alpha SA', 'STOCK', 'LSX', NULL, 1, 1796000000),
  ('US0000000002', 'Beta Corp', 'STOCK', 'LSX', NULL, 0, 1796000000),
  ('XX0000000003', 'Gamma World ETF', 'ETF', 'LSX', NULL, 1, 1796000000),
  ('XX0000000004', 'Delta SA', 'STOCK', 'LSX', NULL, 1, 1796000000),
  ('XX0000000005', 'Epsilon SA', 'STOCK', 'LSX', NULL, 1, 1796000000),
  ('XX0000000006', 'Coin One', 'CRYPTO', 'BHS', 'CNA', NULL, 1796000000),
  ('XX0000000007', 'Coin Two', 'CRYPTO', 'BHS', 'CNB', NULL, 1796000000),
  ('XX0000000009', 'Zeta SA', 'STOCK', 'LSX', NULL, 1, 1796000000);

INSERT INTO instrument_tags(isin, type, tag_id, name) VALUES
  ('XX0000000001', 'sector', 'software', 'Logiciels'),
  ('XX0000000001', 'country', 'FR', 'France'),
  ('US0000000002', 'sector', 'banking', 'Banques'),
  ('US0000000002', 'country', 'US', 'États-Unis'),
  ('XX0000000004', 'sector', 'oil', 'Pétrole'),
  ('XX0000000004', 'country', 'FR', 'France'),
  ('XX0000000005', 'sector', 'pharma', 'Pharmacie'),
  ('XX0000000005', 'country', 'DE', 'Allemagne'),
  ('XX0000000009', 'sector', 'food', 'Alimentation'),
  ('XX0000000009', 'country', 'FR', 'France');

INSERT INTO chart_sources(isin, source, symbol, exch_code, label, currency, rank) VALUES
  ('XX0000000001', 'YAHOO', 'ALPH.PA', 'PAR', 'Paris', 'EUR', 0),
  ('US0000000002', 'YAHOO', 'BETA', 'NMS', 'Nasdaq', 'USD', 0),
  ('XX0000000003', 'YAHOO', 'GAMM.DE', 'GER', 'Xetra', 'EUR', 0),
  ('XX0000000004', 'YAHOO', 'DELT.PA', 'PAR', 'Paris', 'EUR', 0),
  ('XX0000000005', 'YAHOO', 'EPSI.PA', 'PAR', 'Paris', 'EUR', 0),
  ('XX0000000006', 'BINANCE', 'CNAEUR', NULL, 'Binance', 'EUR', 0),
  ('XX0000000007', 'BINANCE', 'CNBEUR', NULL, 'Binance', 'EUR', 0),
  ('XX0000000009', 'YAHOO', 'ZETA.PA', 'PAR', 'Paris', 'EUR', 0);

INSERT INTO watchlist(isin, position) VALUES
  ('XX0000000009', 1),
  ('XX0000000003', 2);

INSERT INTO settings(key, value) VALUES
  ('tax.pea_open_date', '2022-03-10'),
  ('tax.pea_prior_deposits', '0'),
  ('tax.tmi', '30');

-- ---- Opérations : PEA ----------------------------------------------------------------
-- (id, compte, instant, kind, type brut, isin, quantité, prix, montant, frais, impôt, ligne)

INSERT INTO transactions(id, account_id, ts, kind, tr_type, isin, shares, price, amount, fee, tax, raw) VALUES
  ('pea-in-1', 'FAKEPEA00001', strftime('%s', '2024-01-08 09:00:00'), 'IGNORE', 'TRANSFER_IN', NULL, NULL, NULL, 5000, 0, 0, '{}'),
  ('pea-in-2', 'FAKEPEA00001', strftime('%s', '2024-06-03 09:00:00'), 'IGNORE', 'TRANSFER_IN', NULL, NULL, NULL, 3000, 0, 0, '{}'),
  ('pea-in-3', 'FAKEPEA00001', strftime('%s', '2025-02-03 09:00:00'), 'IGNORE', 'TRANSFER_IN', NULL, NULL, NULL, 2000, 0, 0, '{}'),
  ('pea-in-4', 'FAKEPEA00001', strftime('%s', '2026-03-02 09:00:00'), 'IGNORE', 'TRANSFER_IN', NULL, NULL, NULL, 1500, 0, 0, '{}'),
  -- Les deux virements reçus du CTO ne sont pas des versements du PEA (D6) : ils doivent le rester.
  ('pea-inbound', 'FAKEPEA00001', strftime('%s', '2025-06-10 09:00:00'), 'IGNORE', 'TRANSFER_INBOUND', NULL, NULL, NULL, 700, 0, 0, '{}'),
  ('pea-instant', 'FAKEPEA00001', strftime('%s', '2026-01-12 09:00:00'), 'IGNORE', 'TRANSFER_INSTANT_INBOUND', NULL, NULL, NULL, 400, 0, 0, '{}'),
  ('pea-buy-alpha-1', 'FAKEPEA00001', strftime('%s', '2024-01-10 09:30:00'), 'BUY', 'BUY', 'XX0000000001', 20, 50, 1001, 1, 0, '{}'),
  ('pea-buy-alpha-2', 'FAKEPEA00001', strftime('%s', '2024-07-02 09:30:00'), 'BUY', 'BUY', 'XX0000000001', 10, 55, 551, 1, 0, '{}'),
  ('pea-free-alpha', 'FAKEPEA00001', strftime('%s', '2025-09-01 08:00:00'), 'BUY', 'FREE_RECEIPT', 'XX0000000001', 2, NULL, 0, 0, 0, '{}'),
  ('pea-sell-alpha', 'FAKEPEA00001', strftime('%s', '2025-11-12 10:00:00'), 'SELL', 'SELL', 'XX0000000001', 8, 70, 559, 1, 0, '{}'),
  ('pea-div-alpha-1', 'FAKEPEA00001', strftime('%s', '2025-05-20 07:00:00'), 'DIVIDEND', 'DIVIDEND', 'XX0000000001', NULL, NULL, 14.2, 0, 6.1, '{}'),
  ('pea-div-alpha-2', 'FAKEPEA00001', strftime('%s', '2026-05-19 07:00:00'), 'DIVIDEND', 'DIVIDEND', 'XX0000000001', NULL, NULL, 18.4, 0, 7.9, '{}'),
  ('pea-buy-gamma', 'FAKEPEA00001', strftime('%s', '2025-03-04 09:30:00'), 'BUY', 'BUY', 'XX0000000003', 30, 80, 2401, 1, 0, '{}'),
  ('pea-buy-epsilon', 'FAKEPEA00001', strftime('%s', '2024-02-05 09:30:00'), 'BUY', 'BUY', 'XX0000000005', 15, 40, 601, 1, 0, '{}'),
  ('pea-sell-epsilon', 'FAKEPEA00001', strftime('%s', '2025-05-06 10:00:00'), 'SELL', 'SELL', 'XX0000000005', 15, 52, 779, 1, 0, '{}');

-- ---- Opérations : CTO ----------------------------------------------------------------

INSERT INTO transactions(id, account_id, ts, kind, tr_type, isin, shares, price, amount, fee, tax, raw) VALUES
  ('cto-inbound-1', 'FAKECTO00001', strftime('%s', '2024-01-05 09:00:00'), 'IGNORE', 'TRANSFER_INBOUND', NULL, NULL, NULL, 6000, 0, 0, '{}'),
  ('cto-instant-1', 'FAKECTO00001', strftime('%s', '2024-05-30 09:00:00'), 'IGNORE', 'TRANSFER_INSTANT_INBOUND', NULL, NULL, NULL, 4000, 0, 0, '{}'),
  ('cto-instant-2', 'FAKECTO00001', strftime('%s', '2025-01-30 09:00:00'), 'IGNORE', 'TRANSFER_INSTANT_INBOUND', NULL, NULL, NULL, 3000, 0, 0, '{}'),
  ('cto-instant-3', 'FAKECTO00001', strftime('%s', '2026-02-27 09:00:00'), 'IGNORE', 'TRANSFER_INSTANT_INBOUND', NULL, NULL, NULL, 2000, 0, 0, '{}'),
  ('cto-out-1', 'FAKECTO00001', strftime('%s', '2024-01-08 08:59:00'), 'IGNORE', 'TRANSFER_OUT', NULL, NULL, NULL, 5000, 0, 0, '{}'),
  ('cto-out-2', 'FAKECTO00001', strftime('%s', '2024-06-03 08:59:00'), 'IGNORE', 'TRANSFER_OUT', NULL, NULL, NULL, 3000, 0, 0, '{}'),
  ('cto-out-3', 'FAKECTO00001', strftime('%s', '2025-02-03 08:59:00'), 'IGNORE', 'TRANSFER_OUT', NULL, NULL, NULL, 2000, 0, 0, '{}'),
  ('cto-out-4', 'FAKECTO00001', strftime('%s', '2026-03-02 08:59:00'), 'IGNORE', 'TRANSFER_OUT', NULL, NULL, NULL, 1500, 0, 0, '{}'),
  ('cto-buy-beta-1', 'FAKECTO00001', strftime('%s', '2024-03-11 14:30:00'), 'BUY', 'BUY', 'US0000000002', 10, 100, 1001, 1, 0, '{}'),
  ('cto-buy-beta-2', 'FAKECTO00001', strftime('%s', '2024-09-10 14:30:00'), 'BUY', 'BUY', 'US0000000002', 5, 120, 601, 1, 0, '{}'),
  ('cto-sell-beta-1', 'FAKECTO00001', strftime('%s', '2025-04-08 14:30:00'), 'SELL', 'SELL', 'US0000000002', 6, 150, 899, 1, 0, '{}'),
  ('cto-sell-beta-2', 'FAKECTO00001', strftime('%s', '2026-06-09 14:30:00'), 'SELL', 'SELL', 'US0000000002', 4, 90, 359, 1, 0, '{}'),
  ('cto-div-beta-1', 'FAKECTO00001', strftime('%s', '2025-06-20 07:00:00'), 'DIVIDEND', 'DIVIDEND', 'US0000000002', NULL, NULL, 7.5, 0, 3.2, '{}'),
  ('cto-div-beta-2', 'FAKECTO00001', strftime('%s', '2026-06-19 07:00:00'), 'DIVIDEND', 'DIVIDEND', 'US0000000002', NULL, NULL, 8.8, 0, 3.8, '{}'),
  ('cto-buy-delta', 'FAKECTO00001', strftime('%s', '2024-04-02 09:30:00'), 'BUY', 'BUY', 'XX0000000004', 20, 50, 1001, 1, 0, '{}'),
  ('cto-sell-delta', 'FAKECTO00001', strftime('%s', '2024-11-05 10:00:00'), 'SELL', 'SELL', 'XX0000000004', 20, 35, 699, 1, 0, '{}'),
  ('cto-buy-gamma', 'FAKECTO00001', strftime('%s', '2024-08-01 09:30:00'), 'BUY', 'BUY', 'XX0000000003', 10, 70, 701, 1, 0, '{}'),
  ('cto-interest-1', 'FAKECTO00001', strftime('%s', '2024-12-31 06:00:00'), 'IGNORE', 'INTEREST_PAYMENT', NULL, NULL, NULL, 12.34, 0, 3.8, '{}'),
  ('cto-interest-2', 'FAKECTO00001', strftime('%s', '2025-12-31 06:00:00'), 'IGNORE', 'INTEREST_PAYMENT', NULL, NULL, NULL, 18.9, 0, 5.8, '{}'),
  ('cto-interest-3', 'FAKECTO00001', strftime('%s', '2026-09-30 06:00:00'), 'IGNORE', 'INTEREST_PAYMENT', NULL, NULL, NULL, 9.1, 0, 2.8, '{}'),
  ('cto-card', 'FAKECTO00001', strftime('%s', '2025-08-14 12:00:00'), 'IGNORE', 'CARD_TRANSACTION', NULL, NULL, NULL, 45.6, 0, 0, '{}'),
  ('cto-gift', 'FAKECTO00001', strftime('%s', '2024-03-20 12:00:00'), 'IGNORE', 'GIFT', NULL, NULL, NULL, 10, 0, 0, '{}'),
  ('cto-referral', 'FAKECTO00001', strftime('%s', '2024-04-01 12:00:00'), 'IGNORE', 'REFERRAL', NULL, NULL, NULL, 25, 0, 0, '{}'),
  ('cto-unknown', 'FAKECTO00001', strftime('%s', '2026-07-01 12:00:00'), 'IGNORE', 'NEW_TYPE_TEST', NULL, NULL, NULL, 1, 0, 0, '{}');

-- ---- Opérations : crypto -------------------------------------------------------------
-- Cessions de 2025 : 160 € au total, sous le seuil de 305 €. Cessions de 2026 : 849 €, au-dessus.

INSERT INTO transactions(id, account_id, ts, kind, tr_type, isin, shares, price, amount, fee, tax, raw) VALUES
  ('cry-buy-one-1', 'CRYPTO', strftime('%s', '2024-03-15 10:00:00'), 'BUY', 'BUY', 'XX0000000006', 0.5, 400, 201, 1, 0, '{}'),
  ('cry-buy-one-2', 'CRYPTO', strftime('%s', '2025-01-15 10:00:00'), 'BUY', 'BUY', 'XX0000000006', 0.5, 600, 301, 1, 0, '{}'),
  ('cry-sell-one-1', 'CRYPTO', strftime('%s', '2025-07-10 10:00:00'), 'SELL', 'SELL', 'XX0000000006', 0.2, 800, 160, 0, 0, '{}'),
  ('cry-sell-one-2', 'CRYPTO', strftime('%s', '2026-08-12 10:00:00'), 'SELL', 'SELL', 'XX0000000006', 0.5, 1200, 600, 0, 0, '{}'),
  ('cry-buy-two', 'CRYPTO', strftime('%s', '2024-05-05 10:00:00'), 'BUY', 'BUY', 'XX0000000007', 2, 100, 201, 1, 0, '{}'),
  ('cry-sell-two', 'CRYPTO', strftime('%s', '2026-09-09 10:00:00'), 'SELL', 'SELL', 'XX0000000007', 1, 250, 249, 1, 0, '{}');

-- ---- Quantités annoncées par le courtier ---------------------------------------------
-- Une ligne en écart : 25 Alpha annoncées sur le PEA, 24 calculées.

INSERT INTO tr_positions(account_id, isin, qty, synced_at) VALUES
  ('FAKEPEA00001', 'XX0000000001', 25, 1797339000),
  ('FAKEPEA00001', 'XX0000000003', 30, 1797339000),
  ('FAKECTO00001', 'US0000000002', 5, 1797339000),
  ('FAKECTO00001', 'XX0000000003', 10, 1797339000),
  ('CRYPTO', 'XX0000000006', 0.3, 1797339000),
  ('CRYPTO', 'XX0000000007', 1, 1797339000);

-- ---- Cours de clôture du courtier, jours ouvrés du 2024-01-01 au 2026-12-15 -------------
-- Formule fixe : base + pente × n + ((n × 37 + graine) mod 41) × amplitude.

WITH RECURSIVE d(n, day) AS (
  SELECT 0, '2024-01-01'
  UNION ALL
  SELECT n + 1, date('2024-01-01', '+' || (n + 1) || ' day') FROM d WHERE n < 1079
), p(isin, base, slope, amp, seed) AS (
  VALUES ('XX0000000001', 48.0, 0.022, 0.15, 3),
         ('US0000000002', 95.0, 0.020, 0.30, 7),
         ('XX0000000003', 70.0, 0.025, 0.10, 11),
         ('XX0000000004', 48.0, -0.012, 0.20, 5),
         ('XX0000000005', 38.0, 0.015, 0.20, 2),
         ('XX0000000006', 380.0, 0.55, 3.0, 13),
         ('XX0000000007', 95.0, 0.15, 1.5, 17),
         ('XX0000000009', 30.0, 0.003, 0.10, 1)
)
INSERT INTO tr_daily_close(isin, day, close)
SELECT p.isin, d.day, round(p.base + p.slope * d.n + ((d.n * 37 + p.seed) % 41) * p.amp, 2)
FROM d, p
WHERE strftime('%w', d.day) NOT IN ('0', '6');

-- ---- Bougies quotidiennes : places des titres, indices de comparaison, dollar -----------

WITH RECURSIVE d(n, day) AS (
  SELECT 0, '2024-01-01'
  UNION ALL
  SELECT n + 1, date('2024-01-01', '+' || (n + 1) || ' day') FROM d WHERE n < 1079
), p(source, symbol, base, slope, amp, seed) AS (
  VALUES ('YAHOO', 'ALPH.PA', 48.0, 0.022, 0.15, 3),
         ('YAHOO', 'BETA', 100.0, 0.021, 0.32, 7),
         ('YAHOO', 'GAMM.DE', 70.0, 0.025, 0.10, 11),
         ('YAHOO', 'DELT.PA', 48.0, -0.012, 0.20, 5),
         ('YAHOO', 'EPSI.PA', 38.0, 0.015, 0.20, 2),
         ('YAHOO', 'ZETA.PA', 30.0, 0.003, 0.10, 1),
         ('BINANCE', 'CNAEUR', 380.0, 0.55, 3.0, 13),
         ('BINANCE', 'CNBEUR', 95.0, 0.15, 1.5, 17),
         ('YAHOO', 'EUNL.DE', 70.0, 0.030, 0.12, 19),
         ('YAHOO', 'SXR8.DE', 400.0, 0.22, 0.60, 23),
         ('YAHOO', '^FCHI', 7400.0, 1.6, 4.0, 29),
         ('YAHOO', 'EURUSD=X', 1.10, 0.00002, 0.0005, 31)
)
INSERT INTO candles(source, symbol, interval, ts, o, h, l, c, v)
SELECT source, symbol, '1d', ts, round(c - amp, 4), round(c + amp * 2, 4),
       round(c - amp * 2, 4), round(c, 4), v
FROM (
  SELECT p.source, p.symbol, p.amp, CAST(strftime('%s', d.day) AS INTEGER) AS ts,
         p.base + p.slope * d.n + ((d.n * 37 + p.seed) % 41) * p.amp AS c,
         1000.0 + d.n AS v
  FROM d, p
  WHERE strftime('%w', d.day) NOT IN ('0', '6')
);

-- ---- Un ETF avec ses frais, sa composition et ses pays ---------------------------------

INSERT INTO tr_documents(isin, topic, json, fetched_at) VALUES
  ('XX0000000003', 'instrument',
   '{"isin":"XX0000000003","shortName":"Gamma World ETF","typeId":"fund","exchangeIds":["LSX"],"fundInfo":{"ter":"0.20","method":"physical","useOfProfits":"accumulating","launchDate":"2015-01-01","currency":"EUR"}}',
   1796000000);

INSERT INTO market_documents(source, symbol, topic, json, fetched_at) VALUES
  ('TR', 'XX0000000003', 'etfDetails',
   '{"underlyingIndex":"Indice Monde Fictif","exposure":{"countryExposure":[{"name":"États-Unis","weightage":0.6},{"name":"France","weightage":0.2},{"name":"Japon","weightage":0.2}]}}',
   1796000000),
  ('YAHOO', 'GAMM.DE', 'fund',
   '{"quoteSummary":{"result":[{"topHoldings":{"holdings":[{"symbol":"ALPH.PA","holdingName":"Alpha SA","holdingPercent":{"raw":0.05}},{"symbol":"FICT","holdingName":"Fictive Inc","holdingPercent":{"raw":0.04}}],"sectorWeightings":[{"technology":{"raw":0.3}},{"financial_services":{"raw":0.2}},{"healthcare":{"raw":0.2}},{"industrials":{"raw":0.3}}]}}]}}',
   1796000000);

INSERT INTO fund_snapshots(id, fund_isin, source, as_of, imported_at, hash, exposure_kind, currency, coverage) VALUES
  (1, 'XX0000000003', 'FICTIF', '2026-11-30', 1796000000, 'hash-1', 'PHYSICAL', 'EUR', 0.9);

INSERT INTO fund_components(snapshot_id, line, isin, issuer_id, name, weight, nature, sector, match_state) VALUES
  (1, 1, 'XX0000000001', 'ALPHA', 'Alpha SA', 0.05, 'EQUITY', 'technology', 'ISIN'),
  (1, 2, NULL, 'FICTIVE', 'Fictive Inc', 0.04, 'EQUITY', 'financial_services', 'NONE'),
  (1, 3, NULL, 'ORIGINE', 'Origine Corp', 0.03, 'EQUITY', 'healthcare', 'NONE'),
  (1, 4, NULL, NULL, 'Liquidités', 0.02, 'CASH', NULL, 'NONE');

-- ---- Une cible de répartition ---------------------------------------------------------

INSERT INTO allocation_targets(scope, axis, revision, label, weight_bp, created_at) VALUES
  ('ALL', 'kind', 1, 'Actions', 5000, 1796000000),
  ('ALL', 'kind', 1, 'ETF et fonds', 4000, 1796000000),
  ('ALL', 'kind', 1, 'Crypto-monnaies', 1000, 1796000000);

PRAGMA user_version = 8;
