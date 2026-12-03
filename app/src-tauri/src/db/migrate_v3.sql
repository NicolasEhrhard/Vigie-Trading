-- Press headlines kept for each instrument (key: ISIN) and each market theme (key: 'market:…').
CREATE TABLE news_feeds(
  key        TEXT PRIMARY KEY,
  json       TEXT NOT NULL,        -- JSON array of {ts, title, source, url}
  fetched_at INTEGER NOT NULL      -- unix seconds UTC
) WITHOUT ROWID;

-- 'GOOGLE_NEWS' joins the allowed sources.
CREATE TABLE app_errors_v3(
  id      INTEGER PRIMARY KEY,
  ts      INTEGER NOT NULL,
  source  TEXT NOT NULL CHECK (source IN ('TRADE_REPUBLIC','YAHOO','BINANCE','OPENFIGI','APP','ANTHROPIC','GOOGLE_NEWS')),
  topic   TEXT NOT NULL,
  message TEXT NOT NULL
);
INSERT INTO app_errors_v3(id, ts, source, topic, message) SELECT id, ts, source, topic, message FROM app_errors;
DROP TABLE app_errors;
ALTER TABLE app_errors_v3 RENAME TO app_errors;
