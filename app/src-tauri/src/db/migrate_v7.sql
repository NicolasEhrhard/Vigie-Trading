-- The two feeds of the Radar join the allowed sources of errors: without this, their failures
-- could not be written.
CREATE TABLE app_errors_v7(
  id      INTEGER PRIMARY KEY,
  ts      INTEGER NOT NULL,
  source  TEXT NOT NULL CHECK (source IN ('TRADE_REPUBLIC','YAHOO','BINANCE','OPENFIGI','APP','ANTHROPIC','GOOGLE_NEWS','TREASURY','ECB')),
  topic   TEXT NOT NULL,
  message TEXT NOT NULL
);
INSERT INTO app_errors_v7(id, ts, source, topic, message) SELECT id, ts, source, topic, message FROM app_errors;
DROP TABLE app_errors;
ALTER TABLE app_errors_v7 RENAME TO app_errors;
