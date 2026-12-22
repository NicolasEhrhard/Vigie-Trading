// Fabrique les échantillons de `docs/xtb-samples/` : la forme de l'export Excel de XTB (docs/xtb.md),
// avec un compte, des identifiants et des montants INVENTÉS. Lancer : node scripts/xtb-echantillons.mjs
import { mkdirSync, writeFileSync } from 'node:fs';
import { crc32 } from 'node:zlib';

const DOSSIER = new URL('../docs/xtb-samples/', import.meta.url);
const COMPTE = '10000001';
const jour = (texte) => Date.parse(`${texte.replace(' ', 'T')}Z`) / 86400000 + 25569;
const D = (texte) => ({ date: jour(texte) });

/** Un zip sans compression, aux dates fixes : le même script rend toujours les mêmes octets. */
function zip(fichiers) {
  const corps = [], index = [];
  let position = 0;
  for (const [nom, texte] of fichiers) {
    const n = Buffer.from(nom), d = Buffer.from(texte);
    const commun = Buffer.alloc(26);
    commun.writeUInt16LE(20, 0);
    commun.writeUInt16LE(0x21, 8);
    commun.writeUInt32LE(crc32(d), 10);
    commun.writeUInt32LE(d.length, 14);
    commun.writeUInt32LE(d.length, 18);
    commun.writeUInt16LE(n.length, 22);
    const tete = Buffer.concat([Buffer.from('PK\x03\x04', 'latin1'), commun, n, d]);
    const fin = Buffer.alloc(14);
    fin.writeUInt32LE(position, 10);
    index.push(Buffer.concat([Buffer.from('PK\x01\x02\x14\x00', 'latin1'), commun, fin]), n);
    corps.push(tete);
    position += tete.length;
  }
  const table = Buffer.concat(index), bout = Buffer.alloc(22);
  bout.write('PK\x05\x06', 'latin1');
  bout.writeUInt16LE(fichiers.length, 8);
  bout.writeUInt16LE(fichiers.length, 10);
  bout.writeUInt32LE(table.length, 12);
  bout.writeUInt32LE(position, 16);
  return Buffer.concat([...corps, table, bout]);
}

const X = (t) => t.replace(/[&<>]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c]);
const NS = 'http://schemas.openxmlformats.org/spreadsheetml/2006/main';
const REL = 'http://schemas.openxmlformats.org/officeDocument/2006/relationships';
const lettre = (i) => String.fromCharCode(65 + i);

function classeur(feuilles) {
  const textes = [];
  const rang = (t) => { const i = textes.indexOf(t); return i >= 0 ? i : textes.push(t) - 1; };
  const cellule = (v, ref) => {
    if (v === undefined) return '';
    if (typeof v === 'number') return `<c r="${ref}"><v>${v}</v></c>`;
    if (typeof v === 'object') return `<c r="${ref}" s="1"><v>${v.date}</v></c>`;
    return `<c r="${ref}" t="s"><v>${rang(v)}</v></c>`;
  };
  const pages = feuilles.map(([, lignes]) => `<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="${NS}"><sheetData>${lignes
    .map((l, i) => (l.length ? `<row r="${i + 1}">${l.map((v, c) => cellule(v, lettre(c) + (i + 1))).join('')}</row>` : '')).join('')}</sheetData></worksheet>`);
  const n = feuilles.map((_, i) => i + 1);
  const type = 'application/vnd.openxmlformats-officedocument.spreadsheetml.';
  return zip([
    ['[Content_Types].xml', `<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/xl/workbook.xml" ContentType="${type}sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="${type}styles+xml"/><Override PartName="/xl/sharedStrings.xml" ContentType="${type}sharedStrings+xml"/>${n.map((i) => `<Override PartName="/xl/worksheets/sheet${i}.xml" ContentType="${type}worksheet+xml"/>`).join('')}</Types>`],
    ['_rels/.rels', `<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${REL}/officeDocument" Target="xl/workbook.xml"/></Relationships>`],
    ['xl/workbook.xml', `<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="${NS}" xmlns:r="${REL}"><workbookPr date1904="false"/><sheets>${feuilles.map(([nom], i) => `<sheet name="${nom}" sheetId="${i + 1}" r:id="rId${i + 3}"/>`).join('')}</sheets></workbook>`],
    ['xl/_rels/workbook.xml.rels', `<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="${REL}/styles" Target="styles.xml"/><Relationship Id="rId2" Type="${REL}/sharedStrings" Target="sharedStrings.xml"/>${n.map((i) => `<Relationship Id="rId${i + 2}" Type="${REL}/worksheet" Target="worksheets/sheet${i}.xml"/>`).join('')}</Relationships>`],
    ['xl/styles.xml', `<?xml version="1.0" encoding="UTF-8"?><styleSheet xmlns="${NS}"><numFmts count="1"><numFmt numFmtId="165" formatCode="yyyy-mm-dd hh:mm:ss"/></numFmts><fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts><fills count="1"><fill><patternFill patternType="none"/></fill></fills><borders count="1"><border/></borders><cellStyleXfs count="1"><xf numFmtId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" xfId="0"/><xf numFmtId="165" xfId="0" applyNumberFormat="1"/></cellXfs></styleSheet>`],
    ...pages.map((p, i) => [`xl/worksheets/sheet${i + 1}.xml`, p]),
    ['xl/sharedStrings.xml', `<?xml version="1.0" encoding="UTF-8"?><sst xmlns="${NS}">${textes.map((t) => `<si><t xml:space="preserve">${X(t)}</t></si>`).join('')}</sst>`],
  ]);
}

const M = 'My Trades';
const op = (type, titre, quand, montant, id, commentaire, position = '') => [type, ...(titre ?? ['', '', '']), D(quand), montant, id, commentaire, M, position];
const MSFT = ['Microsoft', 'MSFT.US', 'STOCK'], AIR = ['Airbus', 'AIR.FR', 'STOCK'], EUNL = ['Core MSCI World', 'EUNL.DE', 'ETF'];
const EUNL_CFD = ['Core MSCI World', 'EUNL.DE', 'CFD'], DE40 = ['DE40', 'DE40', 'CFD'];

// Du plus récent au plus ancien, comme XTB. La somme fait 2508.61.
const OPERATIONS = [
  op('Free funds interest', null, '2025-07-01 08:00:00', 0.42, '900000016', 'Free-funds Interest 2025-06'),
  op('SEC fee', MSFT, '2025-06-11 13:20:00', -0.01, '900000015', 'Sec Fee adj MSFT.US 20250610', '800000001'),
  op('Withholding tax', MSFT, '2025-06-12 10:00:00', -1.14, '900000014', 'MSFT.US USD WHT 15%'),
  op('Dividend', MSFT, '2025-06-12 10:00:00', 7.6, '900000013', 'MSFT.US USD 0.8300/ SHR'),
  op('Stocks/ETF sale', MSFT, '2025-06-10 14:30:00', 1520, '900000012', 'CLOSE BUY 4/10 @ 422.2222', '800000001'),
  op('Swap', EUNL_CFD, '2025-05-20 21:00:00', -0.75, '900000011', 'Swap of position #800000005', '800000005'),
  op('Close trade', EUNL_CFD, '2025-05-20 09:00:00', 3.7, '900000010', 'Profit of position #800000005', '800000005'),
  op('Close trade', DE40, '2025-05-12 09:30:00', -12.5, '900000009', 'Profit of position #800000004', '800000004'),
  op('PEA return full', null, '2025-05-02 09:00:00', 50, '900000008', `Transfer operation on account with id ${COMPTE}`),
  op('PEA deposit', null, '2025-04-15 09:00:00', -50, '900000007', `Transfer out operation on account with id ${COMPTE}`),
  op('Stocks/ETF sale', EUNL, '2025-04-10 10:00:00', 561, '900000006', 'CLOSE BUY EUNL.DE 5.5 @ 102', '800000003'),
  op('Tax IFTT', AIR, '2025-03-05 18:00:00', -1.2, '900000005', 'FTT France adj AIR.FR 20250304', '800000002'),
  op('Stock purchase', AIR, '2025-03-04 09:15:00', -300, '900000004', 'OPEN BUY AIR.FR 2 @ 150', '800000002'),
  op('Stock purchase', EUNL, '2025-02-10 09:00:00', -550, '900000003', 'OPEN BUY 5.5 @ 100', '800000003'),
  op('Stock purchase', MSFT, '2025-01-20 15:00:00', -3600, '900000002', 'OPEN BUY 10 @ 400', '800000001'),
  op('Withdrawal', null, '2025-07-03 09:00:00', -118.51, '900000017', `Withdrawal from ${COMPTE}`),
  op('Deposit', null, '2025-01-15 10:00:00', 5000, '900000001', 'BANQUE deposit, BANQUE provider transaction id=INVENTE-1, id=1'),
].sort((a, b) => b[4].date - a[4].date);
const E_FERMEES = ['Instrument', 'Ticker', 'Category', 'Type', 'Volume', 'Open Price', 'Open Time (UTC)', 'Close Price', 'Close Time (UTC)', 'Product', 'Profit/Loss', 'Gross Profit', 'Purchase Value', 'Sale Value', 'Stop Loss', 'Take Profit', 'Commission', 'Margin', 'Swap', 'Rollover', 'Open Conversion Rate', 'Close Conversion Rate', 'Close Origin', 'Position ID', 'Comment'];
const E_ESPECES = ['Type', 'Instrument', 'Ticker', 'Category', 'Time', 'Amount', 'ID', 'Comment', 'Product', 'Position ID'];
const E_OUVERTES = ['Product', 'Instrument/Position', 'Ticker', 'Category', 'Type', 'Volume', 'Value', 'Current price', 'Open price', 'Open time (UTC)', 'Stop Loss', 'Take Profit', 'Net Profit %', 'Net Profit', 'Gross Profit', 'Margin', 'Open Commission', 'Swap', 'Rollover'];
const FERMEES = [
  [...MSFT, 'BUY', 4, 400, D('2025-01-20 15:00:00'), 422.2222, D('2025-06-10 14:30:00'), M, 80, 80, 1440, 1520, '', '', 0, '', '', '', 0.9, 0.9, 'xStation5', 800000001, ''],
  [...EUNL_CFD, 'BUY', 10, 100, D('2025-05-19 09:00:00'), 100.37, D('2025-05-20 09:00:00'), M, 2.95, 3.7, '', '', '', '', 0, 200, -0.75, 0, '', '', 'iOS', 800000005, ''],
  [...DE40, 'SELL', 0.01, 23000, D('2025-05-11 09:30:00'), 23050, D('2025-05-12 09:30:00'), M, -12.5, -12.5, '', '', '', '', 0, 100, 0, 0, '', '', 'Stop Out', 800000004, ''],
  [...EUNL, 'BUY', 5.5, 100, D('2025-02-10 09:00:00'), 102, D('2025-04-10 10:00:00'), M, 11, 11, 550, 561, '', '', 0, '', '', '', 1, 1, 'iOS', 800000003, ''],
];
const ligneOuverte = (titre, position, v, valeur, cours, pru, quand, gain, pct) => [
  [M, ...titre, '', v, valeur, '', pru, '', '', '', pct, gain, gain, '', '', '', ''],
  [M, position, titre[1], '', 'BUY', v, valeur, cours, pru, D(quand), '', '', pct, gain, gain, '', '', '', ''],
];
const OUVERTES = [
  ...ligneOuverte(MSFT, '800000001', 6, 2430, 450, 400, '2025-01-20 15:00:00', 270, 12.5),
  ...ligneOuverte(AIR, '800000002', 2, 320, 160, 150, '2025-03-04 09:15:00', 20, 6.67),
];

const somme = (l, c) => Math.round(l.reduce((s, x) => s + x[c], 0) * 100) / 100;
function export_({ ops = OPERATIONS, entete = E_ESPECES, fin = '2025-07-10', devise = 'EUR', fermees = FERMEES, ouvertes = OUVERTES, total = 0, au = fin } = {}) {
  const tete = (nom) => [['Account number', COMPTE], [nom, ''], ['Date from (UTC)', D('2006-01-01 00:00:00')], ['Date to (UTC)', D(`${fin} 20:00:00`)]];
  return classeur([
    ['Closed Positions', [...tete('Closed Positions'), E_FERMEES, ...fermees, ['Profit/loss', ...Array(9), somme(fermees, 10), somme(fermees, 11)]]],
    ['Cash Operations', [...tete('Cash Operations'), entete, ...ops, ['Total', ...Array(4), somme(ops, 5) + total]]],
    ['Open Positions', [['Account number', COMPTE], ['Open Positions', ''], ['Data as of report generated', D(`${au} 20:00:01`)], ['Product', 'Metric', 'Amount', 'Currency'],
      [M, 'Open position value', somme(ouvertes.filter((l) => l[4] === ''), 6), devise], [M, 'Open position profit', somme(ouvertes.filter((l) => l[4] === ''), 13), devise], [],
      ['Note', 'Summary values and open positions are shown as of the report generation time'], E_OUVERTES, ...ouvertes]],
  ]);
}

// `--gros <dossier>` : seulement un grand fichier pour les mesures, écrit hors du dépôt.
const gros = process.argv.indexOf('--gros');
if (gros > 0) {
  const moment = (i) => new Date(Date.UTC(2025, 0, 1) + i * 3600000).toISOString().slice(0, 19).replace('T', ' ');
  const titres = [MSFT, AIR, EUNL];
  const ops = Array.from({ length: 5000 }, (_, i) => {
    const titre = titres[i % 3], id = String(910000000 + i), position = String(810000000 + i);
    return i % 5 === 4
      ? op('Stocks/ETF sale', titre, moment(i), 105, id, 'CLOSE BUY 1 @ 105', position)
      : op('Stock purchase', titre, moment(i), -100, id, 'OPEN BUY 1 @ 100', position);
  }).reverse();
  writeFileSync(`${process.argv[gros + 1]}/gros.xlsx`, export_({ ops, fin: '2025-09-01', fermees: [], ouvertes: [] }));
  process.exit(0);
}

mkdirSync(DOSSIER, { recursive: true });
const ecrire = (nom, octets) => writeFileSync(new URL(nom, DOSSIER), octets);
const remplace = (id, colonne, valeur) => OPERATIONS.map((l) => (l[6] === id ? l.map((v, c) => (c === colonne ? valeur : v)) : l));
const avant = OPERATIONS.filter((l) => l[4].date < jour('2025-03-01 00:00:00'));

ecrire('complet.xlsx', export_());
ecrire('debut.xlsx', export_({ ops: avant, fin: '2025-03-01', fermees: [], ouvertes: [
  ...ligneOuverte(MSFT, '800000001', 10, 3600, 400, 400, '2025-01-20 15:00:00', 0, 0), ...ligneOuverte(EUNL, '800000003', 5.5, 550, 100, 100, '2025-02-10 09:00:00', 0, 0)] }));
ecrire('type-inconnu.xlsx', export_({ ops: remplace('900000016', 0, 'Mystery bonus') }));
ecrire('ligne-illisible.xlsx', export_({ ops: remplace('900000004', 7, 'OPEN BUY deux titres') }));
ecrire('colonne-absente.xlsx', export_({ entete: E_ESPECES.map((t) => (t === 'ID' ? 'Reference' : t)) }));
ecrire('montant-change.xlsx', export_({ ops: remplace('900000003', 5, -551) }));
ecrire('ecart-positions.xlsx', export_({ ouvertes: OUVERTES.slice(0, 2) }));
ecrire('total-faux.xlsx', export_({ total: 0.1 }));
ecrire('periode-courte.xlsx', export_({ au: '2025-09-01' }));
ecrire('en-dollars.xlsx', export_({ devise: 'USD' }));
ecrire('vide.xlsx', export_({ ops: [], fermees: [], ouvertes: [] }));
ecrire('etranger.xlsx', classeur([['Feuil1', [['Date', 'Libellé'], [D('2025-01-01 00:00:00'), 'Un autre tableau']]]]));
