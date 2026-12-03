-- Réponses brutes des services de marché autres que Trade Republic (Yahoo).
CREATE TABLE market_documents(
  source     TEXT NOT NULL,            -- 'YAHOO'
  symbol     TEXT NOT NULL,            -- symbole Yahoo
  topic      TEXT NOT NULL,            -- 'earnings', 'fund'
  json       TEXT NOT NULL,
  fetched_at INTEGER NOT NULL,         -- secondes Unix UTC
  PRIMARY KEY (source, symbol, topic)
) WITHOUT ROWID;

-- Alertes, toutes sortes confondues ; remplace `alerts`.
CREATE TABLE alerts_v4(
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
INSERT INTO alerts_v4(id, isin, kind, params, rearm, armed, created_at, last_triggered_at)
  SELECT id, isin,
         CASE direction WHEN 'ABOVE' THEN 'PRICE_ABOVE' ELSE 'PRICE_BELOW' END,
         json_object('price', price), 0,
         CASE WHEN triggered_at IS NULL THEN 1 ELSE 0 END,
         created_at, triggered_at
  FROM alerts;
DROP TABLE alerts;
ALTER TABLE alerts_v4 RENAME TO alerts;

-- Journal des alertes déclenchées, pour l'écran.
CREATE TABLE alert_log(
  id       INTEGER PRIMARY KEY,
  alert_id INTEGER NOT NULL,           -- pas de clé étrangère : l'alerte peut être supprimée
  ts       INTEGER NOT NULL,
  isin     TEXT,
  message  TEXT NOT NULL
);
CREATE INDEX ix_alert_log ON alert_log(ts);
