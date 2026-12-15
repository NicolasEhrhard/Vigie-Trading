-- Version 8 (PLAN-6 § 3): target allocations and funds added by the user.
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
