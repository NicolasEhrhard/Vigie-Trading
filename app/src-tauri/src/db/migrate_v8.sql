-- Version 8 (PLAN-6 § 3): goals, target allocations and funds added by the user.
CREATE TABLE goals(
  id           INTEGER PRIMARY KEY,
  name         TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 80),
  scope        TEXT NOT NULL,               -- ALL, ou comptes séparés par des virgules : PEA,CTO
  target       REAL NOT NULL CHECK (target > 0),
  target_day   TEXT NOT NULL,               -- date civile ISO
  state        TEXT NOT NULL CHECK (state IN ('ACTIVE','ARCHIVED')),
  created_at   INTEGER NOT NULL,
  start_day    TEXT NOT NULL,               -- figés à la création
  start_value  REAL NOT NULL CHECK (start_value >= 0),
  start_invested REAL NOT NULL,
  revision     INTEGER NOT NULL CHECK (revision >= 1)
);

-- Une révision enregistrée ne change plus : la trajectoire prévue se recalcule à partir d'elles.
CREATE TABLE goal_revisions(
  goal_id      INTEGER NOT NULL REFERENCES goals(id) ON DELETE CASCADE,
  revision     INTEGER NOT NULL CHECK (revision >= 1),
  created_at   INTEGER NOT NULL,
  from_day     TEXT NOT NULL,               -- jour à partir duquel elle s'applique
  monthly      REAL NOT NULL CHECK (monthly >= 0),
  low_bp       INTEGER NOT NULL CHECK (low_bp BETWEEN -2000 AND 3000),
  mid_bp       INTEGER NOT NULL CHECK (mid_bp BETWEEN -2000 AND 3000),
  high_bp      INTEGER NOT NULL CHECK (high_bp BETWEEN -2000 AND 3000),
  inflation_bp INTEGER NOT NULL CHECK (inflation_bp BETWEEN 0 AND 2000),
  mid_origin   TEXT NOT NULL CHECK (mid_origin IN ('MANUAL','PORTFOLIO_IRR','PASSIVE_REF')),
  mid_period   TEXT,                        -- période du rendement repris, si repris
  CHECK (low_bp <= mid_bp AND mid_bp <= high_bp),
  PRIMARY KEY (goal_id, revision)
);

-- Une ligne par libellé ; la somme des poids d'une révision vaut 10 000, contrôlée à l'écriture.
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
