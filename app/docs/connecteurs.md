# Connecteurs de courtiers

Document de l'étape 7 (PLAN-7). Il grandit avec les lots : le lot 82 fixe les valeurs de `flow`, le lot 83 le contrat et le catalogue, le lot 87 la liste autorisée des appels et les étapes pour ajouter un courtier.

## Le sens comptable d'une opération : `transactions.flow`

Le type brut du courtier est gardé pour l'audit (`transactions.broker_type`, ancien `tr_type`). `flow` dit ce que l'opération est pour Vigie, quel que soit le vocabulaire du courtier. Les calculs lisent `kind` (ce qui s'échange : achat, vente, dividende) et `flow` (le reste), jamais le type brut.

Règle : **deux types traités différemment par un calcul ne partagent jamais une valeur.** `TRANSFER_IN` compte comme un versement du PEA ; `TRANSFER_INBOUND` ne compte pas : ils ont deux valeurs.

| `flow` | Sens | Types Trade Republic | Lu par |
|---|---|---|---|
| `NONE` | Achat, vente ou dividende : déjà dit par `kind` | `BUY`, `SELL`, `DIVIDEND` | — |
| `PEA_DEPOSIT` | Espèces qui arrivent sur le PEA et comptent dans ses versements | `TRANSFER_IN` | plafond et versements du PEA (`tax`) |
| `DEPOSIT` | Espèces reçues d'une banque | `TRANSFER_INBOUND`, `TRANSFER_INSTANT_INBOUND` | rien aujourd'hui |
| `WITHDRAWAL` | Espèces qui sortent | `TRANSFER_OUT` | rien aujourd'hui |
| `INTEREST` | Intérêts des espèces | `INTEREST_PAYMENT` | fiscalité (« Intérêts des espèces »), frais, outil `INTEREST` de Claude |
| `SHARES_IN` | Titres reçus sans paiement, comptés à la clôture du jour | `FREE_RECEIPT` | prix de revient, historique, fiscalité |
| `CARD` | Paiement par carte | `CARD_TRANSACTION` | rien aujourd'hui |
| `BONUS` | Cadeau ou parrainage | `GIFT`, `REFERRAL` | rien aujourd'hui |
| `OTHER` | Type jamais vu : traité comme `Ignore` et signalé | tout autre type | — |

Les valeurs sont fixées par `db/migrate_v9.sql` pour les lignes déjà en base, et par `domain/classify.rs` (`flow_of`) pour les lignes écrites ensuite. Un test (`every_type_seen_gets_the_flow_the_code_gives_it`) compare les deux sur chaque type des échantillons du dépôt et de `tr-correspondances.md`.

`kind` garde son `CHECK` (`BUY`, `SELL`, `DIVIDEND`, `IGNORE`) ; `flow` aussi. Le code du courtier et la source d'une erreur sont du texte, validé en Rust : un nouveau courtier ne demande aucune migration.
