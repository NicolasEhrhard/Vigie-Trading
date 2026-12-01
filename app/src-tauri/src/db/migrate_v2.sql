-- Raw Trade Republic answers kept for the instrument sheet.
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

-- 'ANTHROPIC' joins the allowed sources; SQLite cannot change a CHECK in place.
CREATE TABLE app_errors_v2(
  id      INTEGER PRIMARY KEY,
  ts      INTEGER NOT NULL,
  source  TEXT NOT NULL CHECK (source IN ('TRADE_REPUBLIC','YAHOO','BINANCE','OPENFIGI','APP','ANTHROPIC')),
  topic   TEXT NOT NULL,
  message TEXT NOT NULL
);
INSERT INTO app_errors_v2(id, ts, source, topic, message) SELECT id, ts, source, topic, message FROM app_errors;
DROP TABLE app_errors;
ALTER TABLE app_errors_v2 RENAME TO app_errors;

-- Every sheet is read again at the next synchronisation, to fill the tags.
UPDATE instruments SET updated_at = 1;
